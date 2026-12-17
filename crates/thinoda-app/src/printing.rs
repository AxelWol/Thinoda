//! Full-map preview and printer UI. Rendering/encoding run on workers;
//! OS dialogs and submission run synchronously on the window event-loop thread.
//! The browser build has no printer API: it prints the same rendered page through
//! the browser's print dialog (hidden iframe) and offers the exact print PDF as a
//! download.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
};

use egui::{Context, RichText};
#[cfg(not(target_arch = "wasm32"))]
use raw_window_handle::HasWindowHandle;
use thinoda_core::Workbook;
#[cfg(test)]
use thinoda_io::print::render_print;
use thinoda_io::{
    VisualExportContext,
    print::{Paper, PrintDocument, PrintSettings, render_print_with_visual_context},
};
#[cfg(not(target_arch = "wasm32"))]
use thinoda_platform::printing::{PrintOutcome, PrintPage};
use thinoda_platform::system::run_background;
use thinoda_ui::{Palette, widgets};

use crate::{
    app::{Cmd, ThinodaApp},
    files,
    i18n::t,
};

type RenderResult = Result<PrintDocument, String>;
type OutputResult = Result<PreparedOutput, String>;

enum PreparedOutput {
    #[cfg(not(target_arch = "wasm32"))]
    Native(PrintPage, String),
    /// Self-contained HTML page printed through the browser's print dialog.
    #[cfg(target_arch = "wasm32")]
    Browser(String),
    PdfSaved(PathBuf),
}

#[derive(Default)]
pub(crate) struct PrintState {
    editor: Option<PrintEditor>,
    output: Option<mpsc::Receiver<OutputResult>>,
    #[cfg(not(target_arch = "wasm32"))]
    native: Option<(PrintPage, String)>,
    native_open: bool,
    message: Option<Result<&'static str, String>>,
}

impl PrintState {
    pub(crate) fn active(&self) -> bool {
        self.editor.is_some() || self.busy()
    }

    fn busy(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let native = self.native.is_some();
        #[cfg(target_arch = "wasm32")]
        let native = false;
        self.output.is_some() || native || self.native_open
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn native_result(&mut self, result: Result<PrintOutcome, String>) {
        self.message = Some(result.map(|outcome| match outcome {
            PrintOutcome::Cancelled => "Printing cancelled",
            PrintOutcome::Submitted => {
                "Print job submitted to the OS. Physical output is not confirmed."
            }
        }));
    }
}

struct PrintEditor {
    viewport: egui::ViewportId,
    gantt: bool,
    workbook: Arc<Workbook>,
    sheet: usize,
    visual: VisualExportContext,
    title: String,
    settings: PrintSettings,
    pending: Option<(PrintSettings, mpsc::Receiver<RenderResult>)>,
    rendered: Option<Arc<PrintDocument>>,
    preview: Option<egui::TextureHandle>,
    failed: Option<(PrintSettings, String)>,
    gesture: Option<PrintGesture>,
}

struct PrintGesture {
    settings: PrintSettings,
    frame: u64,
    canceled: bool,
}

impl PrintEditor {
    fn ready(&self) -> bool {
        self.rendered
            .as_ref()
            .is_some_and(|d| d.settings == self.settings)
            && self.pending.is_none()
    }

    fn poll(&mut self, ctx: &Context) {
        if let Some((settings, receiver)) = &self.pending {
            match receiver.try_recv() {
                Ok(result) => {
                    let requested = *settings;
                    self.pending = None;
                    // Do not show or print a stale preview after a settings change.
                    if requested == self.settings {
                        match result {
                            Ok(document) => {
                                let thumb = preview_thumbnail(&document.image);
                                let image = egui::ColorImage::from_rgb(
                                    [thumb.width() as usize, thumb.height() as usize],
                                    thumb.as_raw(),
                                );
                                self.preview = Some(ctx.load_texture(
                                    "print-preview",
                                    image,
                                    egui::TextureOptions::LINEAR,
                                ));
                                self.rendered = Some(Arc::new(document));
                                self.failed = None;
                            }
                            Err(error) => self.failed = Some((requested, error)),
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed = Some((*settings, t("Print worker stopped unexpectedly").into()));
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.pending.is_none()
            && !self.ready()
            && self
                .failed
                .as_ref()
                .is_none_or(|(s, _)| *s != self.settings)
        {
            let workbook = Arc::clone(&self.workbook);
            let sheet = self.sheet;
            let settings = self.settings;
            let gantt = self.gantt;
            let visual = self.visual;
            let repaint = ctx.clone();
            let (sender, receiver) = mpsc::channel();
            self.pending = Some((settings, receiver));
            // Runs inline in the browser, which has no threads.
            let _ = run_background("thinoda-print-preview", move || {
                let result = if gantt {
                    thinoda_io::render_gantt_print(&workbook.sheets[sheet], settings)
                } else {
                    render_print_with_visual_context(&workbook, sheet, settings, visual)
                }
                .map_err(crate::doc::export_error);
                let _ = sender.send(result);
                repaint.request_repaint();
            });
        }
        if self.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.strong(t("Page setup"));
        ui.add_space(8.0);
        egui::Grid::new("print-settings")
            .spacing([12.0, 12.0])
            .show(ui, |ui| {
                ui.label(t("Paper size"));
                egui::ComboBox::from_id_salt("print-paper")
                    .selected_text(t(self.settings.paper.label()))
                    .show_ui(ui, |ui| {
                        for paper in Paper::ALL {
                            ui.selectable_value(&mut self.settings.paper, paper, t(paper.label()));
                        }
                    })
                    .response
                    .accessible_name(t("Paper size"));
                ui.end_row();
                ui.label(t("Orientation"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings.landscape, false, t("Portrait"));
                    ui.selectable_value(&mut self.settings.landscape, true, t("Landscape"));
                });
                ui.end_row();
                let label = ui.label(t("Margins"));
                ui.add(
                    egui::DragValue::new(&mut self.settings.margin_mm)
                        .range(0.0..=40.0)
                        .speed(0.5)
                        .suffix(" mm"),
                )
                .labelled_by(label.id);
                ui.end_row();
                ui.label(t("Resolution"));
                egui::ComboBox::from_id_salt("print-resolution")
                    .selected_text(format!("{} dpi", self.settings.dpi))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.settings.dpi, 150, "150 dpi");
                        ui.selectable_value(&mut self.settings.dpi, 300, "300 dpi");
                    })
                    .response
                    .accessible_name(t("Resolution"));
                ui.end_row();
            });
        ui.add_space(16.0);
        if !self.gantt {
            ui.strong(t("Map appearance"));
            if ui
                .checkbox(&mut self.settings.dark, t("Dark map"))
                .changed()
                && self.settings.dark
            {
                self.settings.background = true;
            }
            ui.add_enabled_ui(!self.settings.dark, |ui| {
                ui.checkbox(&mut self.settings.background, t("Map background"));
            });
            ui.checkbox(&mut self.settings.grayscale, t("Grayscale"));
            ui.add_space(8.0);
            ui.label(RichText::new(t("Fit the current sheet on one page. Offscreen topics are included; collapsed branches stay collapsed.")).small().weak());
        } else {
            ui.checkbox(&mut self.settings.grayscale, t("Grayscale"));
            ui.label(t("Fit the complete Gantt chart on one page."));
        }
    }

    fn preview_ui(&self, ui: &mut egui::Ui) {
        let palette = Palette::of(ui.ctx());
        egui::Frame::new()
            .fill(palette.surface_alt)
            .corner_radius(10)
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.strong(t("Print preview"));
                ui.add_space(8.0);
                let max_height = (ui.ctx().content_rect().height() * 0.43).clamp(120.0, 380.0);
                let [w, h] = self.settings.size_mm();
                let page = egui::vec2(w, h);
                let scale = (ui.available_width() / page.x).min(max_height / page.y);
                let size = page * scale;
                if self.ready()
                    && let Some(texture) = &self.preview
                {
                    ui.add(
                        egui::Image::new(texture)
                            .fit_to_exact_size(size)
                            .alt_text(t("Print preview")),
                    );
                } else {
                    // Keep the paper footprint stable while rendering, but never
                    // mislabel a stale page as the newly selected settings.
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0, egui::Color32::WHITE);
                }
                if !self.ready() {
                    if let Some((settings, error)) = &self.failed
                        && *settings == self.settings
                    {
                        ui.colored_label(
                            palette.danger,
                            format!("{}: {error}", t("Could not prepare print preview")),
                        );
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(t("Preparing print preview…"));
                        });
                    }
                }
                ui.label(
                    RichText::new(format!(
                        "{} · {w:.1} × {h:.1} mm · {} dpi",
                        t("1 page"),
                        self.settings.dpi
                    ))
                    .small()
                    .weak(),
                );
            });
    }
}

fn preview_thumbnail(image: &image::RgbImage) -> image::RgbImage {
    // imageops::thumbnail takes exact dimensions, unlike DynamicImage::thumbnail.
    // Preserve paper aspect ratio rather than squashing every preview to a square.
    let scale = (900.0 / image.width() as f32)
        .min(900.0 / image.height() as f32)
        .min(1.0);
    image::imageops::thumbnail(
        image,
        (image.width() as f32 * scale).round().max(1.0) as u32,
        (image.height() as f32 * scale).round().max(1.0) as u32,
    )
}

impl ThinodaApp {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn run_native_print(&mut self, _frame: &eframe::Frame, _ctx: &Context) {}

    /// Only the real eframe adapter calls this, after drawing the modal preview.
    /// Headless UI tests never invoke native UI or send jobs. Frame lends its live
    /// native window; no raw handle is cached or sent to a worker.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run_native_print(&mut self, frame: &eframe::Frame, ctx: &Context) {
        let Some((page, title)) = self.printing.native.take() else {
            return;
        };
        self.printing.native_open = true;
        let result = frame
            .window_handle()
            .map_err(|e| format!("Cannot access the application print window: {e}"))
            .and_then(|owner| thinoda_platform::printing::print(owner, &page, &title));
        self.printing.native_open = false;
        match &result {
            Ok(PrintOutcome::Cancelled) => self.toasts.info(t("Printing cancelled")),
            Ok(PrintOutcome::Submitted) => self.toasts.info(t(
                "Print job submitted to the OS. Physical output is not confirmed.",
            )),
            Err(error) => self
                .toasts
                .error(format!("{}: {error}", t("Printing failed"))),
        };
        self.printing.native_result(result);
        ctx.request_repaint();
        // Keep the preview open on cancellation/error so settings can be changed
        // or printing retried. Status toasts remain visible on small windows
        // even when the inline result is below the preview's scroll position.
    }

    pub(crate) fn begin_print(&mut self, ctx: &Context) {
        self.begin_print_source(ctx, self.is_gantt_viewport());
    }

    pub(crate) fn begin_gantt_print(&mut self, ctx: &Context) {
        self.begin_print_source(ctx, true);
    }

    pub(crate) fn return_print_viewport(&mut self, viewport: egui::ViewportId) {
        if let Some(editor) = &mut self.printing.editor
            && editor.viewport == viewport
        {
            editor.viewport = egui::ViewportId::ROOT;
        }
    }

    fn begin_print_source(&mut self, ctx: &Context, gantt: bool) {
        if !self.command_available(&Cmd::Print) {
            self.toasts.warning(t("Not possible here"));
            return;
        }
        let Some(doc) = self.doc_mut() else { return };
        if let Err(error) = doc.commit_canvas_drafts() {
            self.toasts.error(error);
            return;
        }
        let sheet = doc.doc.active_index();
        let title = doc.doc.sheet().title.clone();
        let workbook = Arc::new(doc.doc.workbook().clone());
        let visual = crate::visual_export::for_view(doc.view.accent, doc.view.dark);
        self.printing.message = None;
        self.printing.editor = Some(PrintEditor {
            viewport: ctx.viewport_id(),
            gantt,
            workbook,
            sheet,
            visual,
            title,
            settings: PrintSettings::default(),
            pending: None,
            rendered: None,
            preview: None,
            failed: None,
            gesture: None,
        });
        ctx.request_repaint();
    }

    pub(crate) fn print_dialog(&mut self, ctx: &Context) {
        if let Some(receiver) = &self.printing.output {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(t("Print worker stopped unexpectedly").into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                match result {
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(PreparedOutput::Native(page, title)) => {
                        self.printing.native = Some((page, title));
                    }
                    #[cfg(target_arch = "wasm32")]
                    Ok(PreparedOutput::Browser(html)) => {
                        match thinoda_platform::web::print_html(&html) {
                            Ok(()) => {
                                self.toasts.info(t("Browser print dialog opened"));
                                self.printing.message = Some(Ok("Browser print dialog opened"));
                            }
                            Err(error) => {
                                self.toasts
                                    .error(format!("{}: {error}", t("Printing failed")));
                                self.printing.message = Some(Err(error));
                            }
                        }
                    }
                    Ok(PreparedOutput::PdfSaved(path)) => match files::deliver(&path) {
                        Ok(()) => {
                            self.toasts.info(t("Print PDF saved"));
                            self.printing.message = Some(Ok("Print PDF saved"));
                        }
                        Err(error) => {
                            self.toasts
                                .error(format!("{}: {error}", t("Printing failed")));
                            self.printing.message = Some(Err(error));
                        }
                    },
                    Err(error) => {
                        self.toasts
                            .error(format!("{}: {error}", t("Printing failed")));
                        self.printing.message = Some(Err(error));
                    }
                }
                self.printing.output = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if self
            .printing
            .editor
            .as_ref()
            .is_some_and(|editor| editor.viewport != ctx.viewport_id())
        {
            return;
        }
        let Some(mut editor) = self.printing.editor.take() else {
            return;
        };
        editor.poll(ctx);
        let mut close = false;
        let mut print = false;
        let mut save = false;
        let busy = self.printing.busy();
        let touch_allowed = widgets::touch_activation_allowed(ctx);
        let pointer_down = ctx.input(|input| input.pointer.primary_down());
        let focused = ctx.input(|input| {
            input.focused
                && !input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::WindowFocused(false)))
        });
        let frame = ctx.cumulative_frame_nr();
        if pointer_down && editor.gesture.is_none() {
            editor.gesture = Some(PrintGesture {
                settings: editor.settings,
                frame,
                canceled: false,
            });
        }
        if let Some(gesture) = &mut editor.gesture {
            gesture.canceled |=
                !touch_allowed || !focused || frame > gesture.frame.saturating_add(1);
            gesture.frame = frame;
        }
        let activation_allowed = touch_allowed
            && focused
            && editor
                .gesture
                .as_ref()
                .is_none_or(|gesture| !gesture.canceled);
        let settings_before = editor.settings;
        let labels = crate::i18n::dialog_labels();
        let response = thinoda_ui::Dialog::new(egui::Id::unique("print-map"), t("Print"))
            .icon(thinoda_ui::icons::PRINT)
            .labels(&labels)
            .modal(true)
            .close_on_backdrop(true)
            .default_width(860.0)
            .default_height(700.0)
            .min_size(egui::vec2(360.0, 300.0))
            .fit_content_height(false)
            .show_with_footer(ctx, &[t("Continue to print…"), t("Save print PDF…"), t("Close")], |ui| {
                    ui.add(egui::Label::new(RichText::new(&editor.title).strong().size(15.0)).wrap());
                    if let Some(message) = &self.printing.message {
                        match message {
                            Ok(key) => { ui.label(t(key)); }
                            Err(error) => { ui.colored_label(Palette::of(ctx).danger, format!("{}: {error}", t("Printing failed"))); }
                        }
                    }
                    ui.separator();
                    if ui.available_width() >= 680.0 {
                        ui.columns(2, |columns| {
                            columns[0].add_enabled_ui(!busy, |ui| editor.controls(ui));
                            editor.preview_ui(&mut columns[1]);
                        });
                    } else {
                        ui.add_enabled_ui(!busy, |ui| editor.controls(ui));
                        ui.add_space(12.0);
                        editor.preview_ui(ui);
                    }
                    ui.add_space(12.0);
                    let hint = if files::is_web() {
                        t("Continue opens the browser print dialog. Select the same paper size and orientation there and set its margins to none or default; the page already contains the margins chosen here. Use Save print PDF… for exact page output.")
                    } else {
                        t("Continue opens the OS print dialog with printer selection and driver settings. The whole preview page, including margins, is fitted proportionally inside the selected printable area. Changing OS paper or orientation scales the page without reflow; driver options may further change output. Resolution here controls source detail, not printer quality.")
                    };
                    widgets::caption(ui, hint);
                    if editor.failed.is_some() && ui.button(t("Retry preview")).clicked() && activation_allowed {
                        editor.failed = None;
                    }
                    crate::ui::reveal_changed_focus(ui);
                    editor.ready() && !busy
            }, |ui, ready| {
                print = ui.add_enabled(ready, widgets::primary(ui, t("Continue to print…"))).clicked() && activation_allowed;
                save = ui.add_enabled_ui(ready, |ui| widgets::secondary_button(ui, t("Save print PDF…"))).inner.clicked() && activation_allowed;
                close = ui.add_enabled_ui(!busy, |ui| widgets::secondary_button(ui, t("Close"))).inner.clicked() && activation_allowed;
                if busy {
                    ui.spinner();
                    ui.label(t("Preparing print document…"));
                }
            });
        if !activation_allowed {
            editor.settings = editor
                .gesture
                .as_ref()
                .map_or(settings_before, |gesture| gesture.settings);
        }
        if !pointer_down {
            editor.gesture = None;
        }
        if print || save {
            let document = Arc::clone(editor.rendered.as_ref().expect("ready print document"));
            if editor.gantt {
                // This is a task chart rather than a board-scene export.
                self.begin_print_output(ctx, document, editor.title.clone(), save);
            } else {
                self.request_print_output(
                    ctx,
                    &editor.workbook,
                    editor.sheet,
                    document,
                    editor.title.clone(),
                    save,
                );
            }
        }
        if self.printing.busy() || (!close && !(response.close_requested && activation_allowed)) {
            self.printing.editor = Some(editor);
        }
    }

    pub(crate) fn begin_print_output(
        &mut self,
        ctx: &Context,
        document: Arc<PrintDocument>,
        title: String,
        save: bool,
    ) {
        let path = if save {
            let Some(path) = files::save_target(
                Some(t("Save print PDF…")),
                &[("PDF", &["pdf"])],
                "map-print.pdf",
                None,
                files::Target::Download,
            ) else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let repaint = ctx.clone();
        let (sender, receiver) = mpsc::channel();
        self.printing.message = None;
        self.printing.output = Some(receiver);
        let _ = run_background("thinoda-print", move || {
            let result = if let Some(path) = path {
                save_pdf(&document, &path).map(|()| PreparedOutput::PdfSaved(path))
            } else {
                prepare_output(&document, title)
            };
            let _ = sender.send(result);
            repaint.request_repaint();
        });
    }
}

fn save_pdf(document: &PrintDocument, path: &std::path::Path) -> Result<(), String> {
    if path
        .extension()
        .is_none_or(|e| !e.eq_ignore_ascii_case("pdf"))
    {
        return Err(t("Print PDF must be saved with a .pdf extension").into());
    }
    let bytes = document.pdf().map_err(|e| e.to_string())?;
    thinoda_platform::fs::atomic_write(path, &bytes, false).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_output(document: &PrintDocument, title: String) -> OutputResult {
    prepare_native_page(document).map(|page| PreparedOutput::Native(page, title))
}

#[cfg(target_arch = "wasm32")]
fn prepare_output(document: &PrintDocument, title: String) -> OutputResult {
    browser_print_html(document, &title).map(PreparedOutput::Browser)
}

/// HTML page with the rendered print image at its exact paper size (browser print).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn browser_print_html(document: &PrintDocument, title: &str) -> Result<String, String> {
    let mut png = std::io::Cursor::new(Vec::new());
    document
        .image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let [w, h] = document.settings.size_mm();
    Ok(thinoda_platform::web::print_document(
        title,
        &png.into_inner(),
        [f64::from(w), f64::from(h)],
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_native_page(document: &PrintDocument) -> Result<PrintPage, String> {
    PrintPage::from_rgb(
        document.image.as_raw(),
        document.image.width(),
        document.image.height(),
        document.settings.size_mm().map(f64::from),
        document.settings.dpi,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers, accesskit::Role};
    use egui_kittest::{Harness, kittest::Queryable};
    use thinoda_platform::settings::ThemeMode;

    fn tiny_document() -> PrintDocument {
        PrintDocument {
            settings: PrintSettings::default(),
            image: image::RgbImage::from_pixel(12, 8, image::Rgb([10, 90, 150])),
        }
    }

    #[test]
    fn gantt_print_captures_the_schedule_and_returns_preview_to_root() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let topic = app.doc().unwrap().view.primary().unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .set_task(topic, Some(thinoda_core::Task::default()))
            .unwrap();
        let before = app.doc().unwrap().doc.workbook().clone();
        app.begin_gantt_print(&ctx);
        let viewport = egui::ViewportId::from_hash_of("gantt-test");
        app.printing.editor.as_mut().unwrap().viewport = viewport;
        let editor = app.printing.editor.as_ref().unwrap();
        assert!(editor.gantt);
        assert_eq!(editor.workbook.as_ref(), &before);
        app.return_print_viewport(viewport);
        assert_eq!(
            app.printing.editor.as_ref().unwrap().viewport,
            egui::ViewportId::ROOT
        );
        assert_eq!(app.doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn print_preview_freezes_the_source_view_appearance() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let accent = egui::Color32::from_rgb(220, 30, 150);
        let doc = app.doc_mut().unwrap();
        doc.doc
            .replace(Workbook::new(crate::visual_export::test_helpers::sheet()));
        doc.view.accent = accent;
        doc.view.dark = true;
        let before = doc.doc.workbook().clone();
        app.begin_print(&ctx);
        let expected = crate::visual_export::for_view(accent, true);
        let doc = app.doc_mut().unwrap();
        doc.view.accent = egui::Color32::TRANSPARENT;
        doc.view.dark = false;
        let editor = app.printing.editor.as_mut().unwrap();
        assert_eq!(editor.visual, expected);
        assert_eq!(editor.workbook.as_ref(), &before);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            editor.poll(&ctx);
            assert!(editor.failed.is_none(), "print preview failed");
            if editor.ready() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "print preview timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let pixels = editor
            .rendered
            .as_ref()
            .unwrap()
            .image
            .pixels()
            .filter(|pixel| pixel[0] > 170 && pixel[1] < 100 && pixel[2] > 100)
            .count();
        assert!(pixels > 20);
        assert_eq!(app.doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn preview_thumbnail_preserves_page_aspect_ratio_without_upscaling() {
        for dimensions in [(1754, 1240), (1240, 1754), (3508, 4961), (12, 8)] {
            let image = image::RgbImage::new(dimensions.0, dimensions.1);
            let thumb = preview_thumbnail(&image);
            assert!(thumb.width() <= 900 && thumb.height() <= 900);
            assert!(thumb.width() <= image.width() && thumb.height() <= image.height());
            let ratio = image.width() as f32 / image.height() as f32;
            assert!((thumb.width() as f32 / thumb.height() as f32 - ratio).abs() < 0.003);
        }
    }

    #[test]
    fn stale_render_results_cannot_enable_print_and_worker_errors_are_visible() {
        let settings = PrintSettings::default();
        let (sender, receiver) = mpsc::channel();
        let mut editor = PrintEditor {
            viewport: egui::ViewportId::ROOT,
            gantt: false,
            workbook: Arc::new(Workbook::default()),
            sheet: 0,
            visual: VisualExportContext::default(),
            title: "Map".into(),
            settings,
            pending: Some((settings, receiver)),
            rendered: None,
            preview: None,
            failed: None,
            gesture: None,
        };
        let ctx = Context::default();
        assert!(sender.send(Err("Rendering failed".into())).is_ok());
        editor.poll(&ctx);
        assert_eq!(editor.failed, Some((settings, "Rendering failed".into())));
        assert!(!editor.ready() && editor.pending.is_none());

        let (sender, receiver) = mpsc::channel();
        editor.pending = Some((settings, receiver));
        editor.settings.landscape = false;
        editor.failed = None;
        assert!(sender.send(Ok(tiny_document())).is_ok());
        editor.poll(&ctx);
        assert!(editor.rendered.is_none() && editor.preview.is_none() && !editor.ready());
        assert_eq!(editor.pending.as_ref().unwrap().0, editor.settings);

        let (sender, receiver) = mpsc::channel();
        editor.pending = Some((editor.settings, receiver));
        drop(sender);
        editor.poll(&ctx);
        assert!(editor.failed.is_some() && !editor.ready());
        assert!(editor.pending.is_none());
    }

    #[test]
    fn native_page_uses_rendered_geometry_and_rejects_mismatched_pixels() {
        assert!(prepare_native_page(&tiny_document()).is_err());
        for paper in Paper::ALL {
            for landscape in [false, true] {
                let document = render_print(
                    &Workbook::default(),
                    0,
                    PrintSettings {
                        paper,
                        landscape,
                        grayscale: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                assert!(prepare_native_page(&document).is_ok());
            }
        }
    }

    #[test]
    fn native_outcomes_do_not_claim_physical_completion() {
        let mut state = PrintState::default();
        state.native_result(Ok(PrintOutcome::Cancelled));
        assert_eq!(state.message, Some(Ok("Printing cancelled")));
        state.native_result(Err("driver unavailable".into()));
        assert_eq!(state.message, Some(Err("driver unavailable".into())));
        state.native_result(Ok(PrintOutcome::Submitted));
        assert_eq!(
            state.message,
            Some(Ok(
                "Print job submitted to the OS. Physical output is not confirmed."
            ))
        );
        assert!(!state.active());
        state.native_open = true;
        assert!(state.active());
        state.native_open = false;
        let (_sender, receiver) = mpsc::channel();
        state.output = Some(receiver);
        assert!(state.active());
    }

    #[test]
    fn pdf_save_is_atomic_and_rejects_wrong_extension() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("printed.pdf");
        save_pdf(&tiny_document(), &path).unwrap();
        assert!(std::fs::read(path).unwrap().starts_with(b"%PDF-1.4"));
        let wrong = directory.path().join("printed.png");
        assert!(save_pdf(&tiny_document(), &wrong).is_err());
        assert!(!wrong.exists());
        let file = directory.path().join("not-a-directory");
        std::fs::write(&file, b"occupied").unwrap();
        assert!(save_pdf(&tiny_document(), &file.join("print.pdf")).is_err());
    }

    fn harness(theme: ThemeMode, size: egui::Vec2) -> Harness<'static, ThinodaApp> {
        let mut app = ThinodaApp::headless();
        app.settings.theme = theme;
        let mut harness = Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .with_context_setup(|ctx| {
                ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu)
            })
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(3);
        harness
    }

    fn wait_ready(h: &mut Harness<'_, ThinodaApp>) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            h.run_steps(1);
            let editor = h.state().printing.editor.as_ref().unwrap();
            assert!(editor.failed.is_none(), "{:?}", editor.failed);
            if editor.ready() {
                break;
            }
            assert!(std::time::Instant::now() < until, "print preview timed out");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(2);
    }

    #[test]
    fn print_margin_drag_rolls_back_the_whole_rejected_sequence() {
        use egui::{Event, PointerButton, TouchDeviceId, TouchId, TouchPhase};
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            for reject in ["cancel", "multitouch", "focus", "clean"] {
                let mut h = harness(theme, egui::vec2(1280.0, 850.0));
                let ctx = h.ctx.clone();
                h.state_mut().exec(&ctx, Cmd::Print);
                wait_ready(&mut h);
                let before = h.state().printing.editor.as_ref().unwrap().settings;
                let start = h
                    .get_by_role_and_label(Role::SpinButton, "Margins")
                    .rect()
                    .center();
                let end = start + egui::vec2(40.0, 0.0);
                h.event(Event::PointerMoved(start));
                h.event(Event::Touch {
                    device_id: TouchDeviceId(1),
                    id: TouchId(1),
                    phase: TouchPhase::Start,
                    pos: start,
                    force: None,
                });
                h.event(Event::PointerButton {
                    pos: start,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                });
                h.run_steps(2);
                for fraction in [0.3, 0.7, 1.0] {
                    let pos = start.lerp(end, fraction);
                    h.event(Event::PointerMoved(pos));
                    h.event(Event::Touch {
                        device_id: TouchDeviceId(1),
                        id: TouchId(1),
                        phase: TouchPhase::Move,
                        pos,
                        force: None,
                    });
                    h.run_steps(2);
                }
                assert_ne!(
                    h.state()
                        .printing
                        .editor
                        .as_ref()
                        .unwrap()
                        .settings
                        .margin_mm,
                    before.margin_mm
                );
                if reject == "focus" {
                    h.event(Event::WindowFocused(false));
                    h.run_steps(1);
                }
                if reject == "multitouch" {
                    h.event(Event::Touch {
                        device_id: TouchDeviceId(1),
                        id: TouchId(2),
                        phase: TouchPhase::Start,
                        pos: end + egui::vec2(40.0, 0.0),
                        force: None,
                    });
                    h.run_steps(2);
                    h.event(Event::Touch {
                        device_id: TouchDeviceId(1),
                        id: TouchId(2),
                        phase: TouchPhase::End,
                        pos: end + egui::vec2(40.0, 0.0),
                        force: None,
                    });
                }
                h.event(Event::Touch {
                    device_id: TouchDeviceId(1),
                    id: TouchId(1),
                    phase: if reject == "cancel" {
                        TouchPhase::Cancel
                    } else {
                        TouchPhase::End
                    },
                    pos: end,
                    force: None,
                });
                h.run_steps(2);
                h.event(Event::PointerButton {
                    pos: end,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
                h.run_steps(4);
                let after = h.state().printing.editor.as_ref().unwrap().settings;
                if reject == "clean" {
                    assert_ne!(after.margin_mm, before.margin_mm);
                } else {
                    assert_eq!(after, before, "{reject}");
                }
                assert!(!h.state().printing.busy());
            }
        }
    }

    #[test]
    fn rejected_touch_cannot_start_output_or_close_print_preview() {
        use egui::{Event, PointerButton, TouchDeviceId, TouchId, TouchPhase};
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let mut h = harness(theme, egui::vec2(1280.0, 850.0));
            let ctx = h.ctx.clone();
            h.state_mut().exec(&ctx, Cmd::Print);
            wait_ready(&mut h);
            let before = h.state().doc().unwrap().doc.workbook().clone();
            let revision = h.state().doc().unwrap().doc.state_id();
            let settings = h.state().printing.editor.as_ref().unwrap().settings;
            for label in [
                "Continue to print…",
                "Save print PDF…",
                "Close",
                "Portrait",
                "Dark map",
                "Map background",
                "Grayscale",
                "backdrop",
            ] {
                let pos = if label == "backdrop" {
                    egui::pos2(5.0, 5.0)
                } else {
                    h.get_by_label(label).rect().center()
                };
                for (contacts, canceled) in [(1, true), (2, false), (3, false)] {
                    h.event(Event::PointerMoved(pos));
                    h.event(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    });
                    for phase in [
                        TouchPhase::Start,
                        if canceled {
                            TouchPhase::Cancel
                        } else {
                            TouchPhase::End
                        },
                    ] {
                        for id in 1..=contacts {
                            h.event(Event::Touch {
                                device_id: TouchDeviceId(1),
                                id: TouchId(id),
                                phase,
                                pos: pos + egui::vec2((id - 1) as f32 * 40.0, 0.0),
                                force: None,
                            });
                        }
                        h.run_steps(2);
                    }
                    h.event(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    });
                    h.run_steps(4);
                    assert!(
                        h.state().printing.editor.is_some(),
                        "rejected {label} closes preview"
                    );
                    assert!(!h.state().printing.busy(), "rejected {label} starts output");
                    assert_eq!(
                        h.state().printing.editor.as_ref().unwrap().settings,
                        settings,
                        "{label}"
                    );
                    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
                    assert_eq!(h.state().doc().unwrap().doc.state_id(), revision);
                }
            }
            h.get_by_role_and_label(Role::Button, "Close").focus();
            h.key_press(Key::Space);
            h.run_steps(4);
            assert!(!h.state().printing.active());
        }
    }

    #[test]
    fn prepared_native_page_stays_modal_and_cancel_or_error_preserves_retry() {
        let mut h = harness(ThemeMode::Light, egui::vec2(1280.0, 850.0));
        let ctx = h.ctx.clone();
        h.state_mut().exec(&ctx, Cmd::Print);
        wait_ready(&mut h);
        let before = h.state().doc().unwrap().doc.workbook().clone();
        h.get_by_role_and_label(Role::Button, "Continue to print…")
            .click();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            h.run_steps(1);
            if h.state().printing.native.is_some() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "native page preparation timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Headless harness has no eframe adapter: it can test the native request
        // and input gating without ever opening a dialog or submitting a job.
        h.key_press(Key::Escape);
        h.key_press(Key::Delete);
        h.key_press_modifiers(Modifiers::COMMAND, Key::N);
        h.run_steps(2);
        assert!(h.state().printing.editor.is_some());
        assert!(!h.state().command_available(&Cmd::Print));
        assert_eq!(h.state().docs.len(), 1);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        h.state_mut().printing.native.take().unwrap();
        h.state_mut()
            .printing
            .native_result(Ok(PrintOutcome::Cancelled));
        h.run_steps(2);
        h.get_by_label("Printing cancelled");
        assert!(h.state().printing.editor.as_ref().unwrap().ready());
        h.state_mut()
            .printing
            .native_result(Err("test driver failed".into()));
        h.run_steps(2);
        h.get_by_label("Printing failed: test driver failed");
        h.get_by_role_and_label(Role::Button, "Continue to print…");
        h.get_by_role_and_label(Role::Button, "Close").click();
        h.run_steps(2);
        assert!(!h.state().printing.active());
    }

    #[test]
    fn menu_preview_settings_and_close_work_in_both_themes_without_edits() {
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let mut h = harness(theme, egui::vec2(1280.0, 850.0));
            let before = h.state().doc().unwrap().doc.workbook().clone();
            let selected = h.state().doc().unwrap().view.selection.clone();
            let state = h.state().doc().unwrap().doc.state_id();
            h.get_by_label(crate::i18n::t("Main Menu")).click();
            h.run_steps(2);
            h.get_by_role_and_label(Role::Button, "File").click();
            h.run_steps(2);
            h.get_by_role_and_label(Role::Button, "Print Ctrl+P")
                .click();
            h.run_steps(2);
            assert!(h.state().printing.active());
            assert!(!h.state().command_available(&Cmd::Print));
            wait_ready(&mut h);
            h.get_by_role_and_label(Role::Image, "Print preview");
            let old = h
                .state()
                .printing
                .editor
                .as_ref()
                .unwrap()
                .rendered
                .as_ref()
                .unwrap()
                .image
                .dimensions();
            h.get_by_label("Portrait").click();
            h.run_steps(2);
            wait_ready(&mut h);
            let editor = h.state().printing.editor.as_ref().unwrap();
            assert_eq!(
                editor.rendered.as_ref().unwrap().image.dimensions(),
                (old.1, old.0)
            );
            h.get_by_label("Grayscale").click();
            h.run_steps(2);
            wait_ready(&mut h);
            let editor = h.state().printing.editor.as_ref().unwrap();
            assert!(editor.settings.grayscale);
            assert!(
                editor
                    .rendered
                    .as_ref()
                    .unwrap()
                    .image
                    .pixels()
                    .all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2])
            );
            h.get_by_role_and_label(Role::Button, "Continue to print…");
            h.get_by_role_and_label(Role::Button, "Save print PDF…");
            assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
            assert_eq!(h.state().doc().unwrap().doc.state_id(), state);
            assert_eq!(h.state().doc().unwrap().view.selection, selected);
            h.get_by_role_and_label(Role::Button, "Close").click();
            h.run_steps(2);
            assert!(!h.state().printing.active());
            assert!(h.state().printing.native.is_none());
        }
    }

    #[test]
    fn keyboard_entry_source_snapshot_modal_and_small_window() {
        let mut h = harness(ThemeMode::Dark, egui::vec2(720.0, 480.0));
        let ctx = h.ctx.clone();
        h.state_mut().exec(&ctx, Cmd::NewSheet);
        h.state_mut().exec(&ctx, Cmd::ToggleOutliner);
        let sheet = h.state().doc().unwrap().doc.active_index();
        h.key_press_modifiers(Modifiers::COMMAND, Key::P);
        h.run_steps(2);
        assert_eq!(h.state().printing.editor.as_ref().unwrap().sheet, sheet);
        let before = h.state().doc().unwrap().doc.state_id();
        h.key_press(Key::Tab);
        h.key_press(Key::Delete);
        h.key_press_modifiers(Modifiers::COMMAND, Key::N);
        h.run_steps(2);
        assert_eq!(h.state().docs.len(), 1);
        assert_eq!(h.state().doc().unwrap().doc.state_id(), before);
        for label in ["Close", "Continue to print…", "Save print PDF…"] {
            let rect = h.get_by_role_and_label(Role::Button, label).rect();
            assert!(ctx.content_rect().contains_rect(rect), "{label}: {rect:?}");
        }
        h.key_press(Key::Escape);
        h.run_steps(2);
        assert!(!h.state().printing.active());
        h.state_mut().exec(&ctx, Cmd::Home);
        assert!(!h.state().command_available(&Cmd::Print));
        h.state_mut().exec(&ctx, Cmd::Print);
        assert!(!h.state().printing.active());
        assert!(
            ThinodaApp::palette_commands()
                .iter()
                .any(|(cmd, _)| *cmd == Cmd::Print)
        );
    }

    #[test]
    fn opening_commits_title_and_freezes_only_current_sheet() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        app.exec(&ctx, Cmd::NewSheet);
        let index = app.doc().unwrap().doc.active_index();
        let doc = app.doc_mut().unwrap();
        let sheet = doc.doc.sheet().clone();
        doc.view
            .begin_edit_with(&sheet, sheet.root, "Unsaved title for printing");
        app.exec(&ctx, Cmd::Print);
        let editor = app.printing.editor.as_ref().unwrap();
        assert_eq!(editor.sheet, index);
        assert_eq!(editor.workbook.as_ref(), app.doc().unwrap().doc.workbook());
        let sheet = &editor.workbook.sheets[index];
        assert_eq!(
            sheet.topics[&sheet.root].title,
            "Unsaved title for printing"
        );
        assert!(app.doc().unwrap().view.editing_topic().is_none());
    }
}
