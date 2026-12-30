//! Presentation drafts and outputs share saved frames; playback never owns a document.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
};

use egui::Context;
use thinoda_core::{PresentationSource, Rect, Sheet, TopicId};
use thinoda_io::ExportOptions;
use thinoda_ui::{Palette, widgets};

use crate::{app::ThinodaApp, i18n::t};

mod pitch_ai;
mod pitch_editor;
mod pitch_motion;
mod pitch_player;
mod pitch_preview;
use pitch_preview::SlidePreview;

#[cfg(test)]
mod tests;

impl ThinodaApp {
    pub(crate) fn new_presentation(&mut self) {
        let mut sheet = Sheet::new(t("Slides"), t("New presentation"));
        for (title, prompt, color) in [
            ("Agenda", "What are we deciding?", crate::brand::MINT),
            ("Decision", "What do we recommend?", crate::brand::SKY),
            ("Actions", "Who does what next?", crate::brand::GOLD),
        ] {
            let branch = sheet.add_child(sheet.root, None, t(title));
            if let Some(topic) = sheet.topic_mut(branch) {
                topic.style.fill = Some(crate::ui::to_color(color));
                topic.style.text_color = Some(crate::ui::to_color(crate::brand::INK));
                topic.style.line_color = Some(crate::ui::to_color(color));
            }
            sheet.add_child(branch, None, t(prompt));
        }
        match thinoda_io::generate_presentation(&sheet, &ExportOptions::default()) {
            Ok(slides) => {
                sheet.presentation = slides;
                self.new_doc(thinoda_core::Workbook::new(sheet));
            }
            Err(error) => {
                self.toasts.error(crate::doc::export_error(error));
            }
        }
    }
}

#[derive(Clone)]
struct PitchOwner {
    document: String,
    sheet: usize,
    root: TopicId,
    revision: u64,
    viewport: egui::ViewportId,
}

struct PitchEditor {
    owner: PitchOwner,
    sheet: Sheet,
    layout: Arc<thinoda_core::Layout>,
    /// Camera snapshot from the map, in sheet coordinates.
    viewport_frame: Rect,
    selected: usize,
    generation: u64,
    confirm_discard: bool,
    next_slide_id: Option<thinoda_core::SlideId>,
    preview: SlidePreview,
    error: Option<String>,
    composing: bool,
    ai: pitch_ai::PitchAi,
}

struct PitchPlayer {
    owner: PitchOwner,
    sheet: Arc<Sheet>,
    layout: Arc<thinoda_core::Layout>,
    selected: usize,
    presenter: bool,
    fullscreen: bool,
    playback: pitch_motion::Playback,
}

#[derive(Default)]
pub(crate) struct PitchState {
    editor: Option<PitchEditor>,
    player: Option<PitchPlayer>,
    output: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}

impl PitchState {
    pub(crate) fn ai_busy(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|editor| editor.ai.is_busy())
    }

    pub(crate) fn blocks_map(&self) -> bool {
        self.editor.is_some() || (crate::files::is_web() && self.player.is_some())
    }
}

impl ThinodaApp {
    pub(crate) fn begin_presentation_editor(&mut self, ctx: &Context) {
        let Some(doc) = self.doc_mut() else { return };
        if let Err(error) = doc
            .flush_inspector_edit(ctx)
            .and_then(|()| doc.commit_canvas_drafts())
        {
            self.toasts.error(error);
            return;
        }
        let viewport_frame = current_view_frame(&doc.view);
        self.pitch.editor = Some(PitchEditor {
            owner: PitchOwner {
                document: doc.key.clone(),
                sheet: doc.doc.active_index(),
                root: doc.doc.sheet().root,
                revision: doc.doc.state_id(),
                viewport: ctx.viewport_id(),
            },
            sheet: doc.doc.sheet().clone(),
            layout: doc.view.layout_for(&doc.doc),
            viewport_frame,
            selected: 0,
            generation: 0,
            confirm_discard: false,
            next_slide_id: doc
                .doc
                .sheet()
                .presentation
                .slides
                .iter()
                .map(|slide| slide.id.0)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .map(thinoda_core::SlideId),
            preview: Default::default(),
            error: None,
            composing: false,
            ai: Default::default(),
        });
    }

    fn apply_presentation_draft(&mut self, editor: &PitchEditor) -> Result<(), String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|doc| doc.key == editor.owner.document)
            .ok_or_else(|| t("The document changed. Try again.").to_string())?;
        if doc.doc.state_id() != editor.owner.revision
            || doc.doc.active_index() != editor.owner.sheet
            || doc.doc.sheet().root != editor.owner.root
            || doc.inspector_edit.is_some()
            || doc.view.editing_topic().is_some()
            || doc.view.editing_board_object().is_some()
        {
            return Err(t("The document changed. Try again.").into());
        }
        doc.doc
            .replace_presentation(editor.sheet.presentation.clone())
            .map_err(|error| error.to_string())
    }

    /// An editor snapshot must not silently omit a newer, uncommitted source edit.
    fn presentation_snapshot_has_pending_edit(&self, owner: &PitchOwner) -> bool {
        self.docs
            .iter()
            .find(|doc| doc.key == owner.document)
            .is_some_and(|doc| {
                doc.inspector_edit
                    .as_ref()
                    .is_some_and(|edit| edit.sheet_index == owner.sheet)
                    || doc
                        .fim_edit
                        .as_ref()
                        .is_some_and(|edit| edit.sheet == owner.sheet)
                    || (doc.doc.active_index() == owner.sheet
                        && (doc.view.editing_topic().is_some()
                            || doc.view.editing_board_object().is_some()))
            })
    }

    fn presentation_source_frame(
        &mut self,
        owner: &PitchOwner,
        source: PresentationSource,
    ) -> Result<Rect, String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|doc| doc.key == owner.document)
            .filter(|doc| {
                doc.doc.state_id() == owner.revision
                    && doc.doc.active_index() == owner.sheet
                    && doc.doc.sheet().root == owner.root
            })
            .ok_or_else(|| t("The document changed. Try again.").to_string())?;
        match source {
            PresentationSource::Branch(topic) => doc
                .view
                .topic_group_bounds(&doc.doc, &[topic])
                .map(|bounds| bounds.expand(24.0)),
            PresentationSource::Zone(id) => doc
                .doc
                .sheet()
                .zones
                .iter()
                .find(|zone| zone.id == id)
                .map(|zone| zone.frame),
            PresentationSource::Viewport => Some(current_view_frame(&doc.view)),
        }
        .ok_or_else(|| t("Not possible here").to_string())
    }

    pub(crate) fn presentation_dialog(&mut self, ctx: &Context) {
        if self
            .pitch
            .editor
            .as_ref()
            .is_some_and(|editor| editor.owner.viewport != ctx.viewport_id())
        {
            return;
        }
        let Some(mut editor) = self.pitch.editor.take() else {
            return;
        };
        let ime = ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Ime(_)))
        });
        let focus = ctx
            .memory(|memory| memory.focused())
            .unwrap_or(egui::Id::unique("pitch-ime"));
        thinoda_canvas::protect_ime_candidate_keys(ctx, focus, &mut editor.composing);
        let touch = widgets::touch_activation_allowed(ctx);
        let options = ExportOptions {
            dark: Palette::of(ctx).dark,
            ..Default::default()
        };
        let source = self
            .docs
            .iter()
            .find(|doc| {
                doc.key == editor.owner.document
                    && doc.doc.state_id() == editor.owner.revision
                    && doc.doc.active_index() == editor.owner.sheet
            })
            .and_then(|doc| match doc.view.selected_object {
                Some(thinoda_canvas::ObjectSelection::Zone(id)) => {
                    Some(PresentationSource::Zone(id))
                }
                _ => doc
                    .view
                    .primary()
                    .filter(|id| doc.doc.sheet().is_presentation_branch(*id))
                    .map(PresentationSource::Branch),
            });
        let mut apply = false;
        let mut powerpoint = false;
        let mut cancel = false;
        let mut generate = false;
        let mut add = false;
        let mut capture_view = false;
        let mut export = None;
        let has_slides = !editor.sheet.presentation.slides.is_empty();
        let labels = crate::i18n::dialog_labels();
        let response = thinoda_ui::Dialog::new(egui::Id::unique("presentation-editor"), t("Edit Presentation"))
            .icon(thinoda_ui::icons::EDIT_PRESENTATION)
            .labels(&labels)
            .modal(true)
            .enabled(!editor.confirm_discard)
            .default_width(1060.0)
            .default_height(700.0)
            .min_size(egui::vec2(280.0, 240.0))
            .scroll(false)
            .show(ctx, |ui| {
            // Reserve the actual wrapped footer before sizing the scroll area.
            // Using the screen height here can place actions outside the
            // dialog's interactive clip, even when they appear on-screen.
            let body_height = (ui.available_height()
                - widgets::action_row_height(ui, &[t("Apply"), t("Cancel"), t("Export a copy")])
                - ui.spacing().item_spacing.y)
                .max(0.0);
            egui::ScrollArea::vertical()
                .min_scrolled_height(0.0)
                .max_height(body_height)
                .show_viewport(ui, |ui, viewport| {
                let content_top = ui.cursor().top();
                ui.strong(&editor.sheet.title);
                if has_slides {
                    widgets::caption(ui, t("Generate replaces the slide draft. Apply saves one undoable change; Cancel keeps the saved presentation."));
                } else {
                    ui.label(t("No slides yet. Generate branch and Zone slides, or add the selected branch."));
                }
                ui.horizontal_wrapped(|ui| {
                    let start = if has_slides {
                        ui.button(t("Generate Slides"))
                    } else {
                        widgets::primary_button(ui, t("Generate Slides"))
                    };
                    generate = start.clicked() && touch;
                    add = ui.add_enabled(source.is_some(), egui::Button::new(t("Add Selected Branch or Zone"))).clicked() && touch;
                    capture_view = ui.button(t("Capture current view")).clicked() && touch;
                });
                if has_slides {
                    let filmstrip_height = (viewport.height() - (ui.cursor().top() - content_top)).max(0.0);
                    editor.workspace_with_height(ui, touch && !ime && !editor.composing, filmstrip_height);
                } else {
                    widgets::section_heading(ui, t("Map"));
                    let size = egui::vec2(ui.available_width(), (viewport.height() - 140.0).clamp(96.0, 360.0));
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    thinoda_canvas::paint_thumbnail(ui.painter(), &editor.sheet, &editor.layout, rect, ui.visuals().dark_mode);
                }
                if let Some(error) = &editor.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                let ai_touch = touch && !ime && !editor.composing;
                self.pitch_ai_panel(ui, &mut editor, ai_touch);
                crate::ui::reveal_changed_focus(ui);
            });
            widgets::action_row(ui, |ui| {
                apply = ui.add_enabled(
                    !editor.sheet.presentation.slides.is_empty() || editor.generation != 0,
                    widgets::primary(ui, t("Apply")),
                ).clicked() && touch;
                cancel = widgets::secondary_button(ui, t("Cancel")).clicked() && touch;
                ui.add_enabled_ui(self.pitch.output.is_none() && !editor.sheet.presentation.slides.is_empty(), |ui| {
                    let mut button = widgets::secondary(ui, t("Export a copy"));
                    if !touch {
                        button = button.sense(egui::Sense::hover());
                    }
                    let button = ui.add(button);
                    crate::ui::guarded_menu(ui, button, |ui| {
                        for (label, images) in [("Export PDF", false), ("Export Slide Images", true)] {
                            if ui.button(t(label)).clicked() && touch {
                                export = Some(images);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button(t("Apply and export PowerPoint")).clicked() && touch {
                            powerpoint = true;
                            ui.close();
                        }
                    });
                });
            });
        });
        if !ime && !editor.composing {
            if generate {
                match thinoda_io::generate_presentation(&editor.sheet, &options) {
                    Ok(presentation) => match editor.replace_generated(presentation) {
                        Ok(()) => editor.error = None,
                        Err(error) => editor.error = Some(error),
                    },
                    Err(error) => editor.error = Some(error.to_string()),
                }
            }
            if add && let Some(source) = source {
                match self
                    .presentation_source_frame(&editor.owner, source)
                    .and_then(|frame| {
                        let title = match source {
                            PresentationSource::Branch(topic) => {
                                editor.sheet.topic(topic).map(|topic| topic.title.as_str())
                            }
                            PresentationSource::Zone(id) => editor
                                .sheet
                                .zones
                                .iter()
                                .find(|zone| zone.id == id)
                                .map(|zone| zone.name.as_str()),
                            PresentationSource::Viewport => Some(t("View")),
                        }
                        .ok_or_else(|| t("Not possible here").to_string())?
                        .to_string();
                        editor.add_slide(&title, source, frame)
                    }) {
                    Ok(_) => {
                        editor.selected = editor.sheet.presentation.slides.len() - 1;
                        editor.generation += 1;
                        editor.error = None;
                    }
                    Err(error) => editor.error = Some(error),
                }
            }
            if capture_view {
                match editor.add_slide(
                    t("View"),
                    PresentationSource::Viewport,
                    editor.viewport_frame,
                ) {
                    Ok(_) => {
                        editor.selected = editor.sheet.presentation.slides.len() - 1;
                        editor.generation += 1;
                        editor.error = None;
                    }
                    Err(error) => editor.error = Some(error),
                }
            }
            if let Some(images) = export {
                if self.presentation_snapshot_has_pending_edit(&editor.owner) {
                    self.toasts.warning(t("The document changed. Try again."));
                } else {
                    self.request_pitch_export(
                        ctx,
                        (
                            &editor.owner.document,
                            editor.owner.sheet,
                            editor.owner.revision,
                        ),
                        editor.sheet.clone(),
                        options,
                        images,
                    );
                }
            }
            if apply || powerpoint {
                match self.apply_presentation_draft(&editor) {
                    Ok(()) => {
                        if powerpoint {
                            if let Some(index) = self
                                .docs
                                .iter()
                                .position(|doc| doc.key == editor.owner.document)
                            {
                                self.active = index;
                            }
                            self.export(thinoda_io::Format::PowerPoint, false);
                        }
                        ctx.request_repaint();
                        return;
                    }
                    Err(error) => {
                        log::warn!("Presentation draft: {error}");
                        editor.error = Some(error);
                    }
                }
            }
        }
        if ime
            || editor.composing
            || (!cancel
                && !crate::ui::dismiss_draft(
                    ctx,
                    t("Edit Presentation"),
                    &mut editor.confirm_discard,
                    response.close_requested && touch,
                    || {
                        self.docs
                            .iter()
                            .find(|doc| doc.key == editor.owner.document)
                            .and_then(|doc| doc.doc.workbook().sheets.get(editor.owner.sheet))
                            .is_none_or(|sheet| sheet.presentation != editor.sheet.presentation)
                    },
                ))
        {
            self.pitch.editor = Some(editor);
        }
    }

    pub(crate) fn return_pitch_viewport(&mut self, viewport: egui::ViewportId) {
        if let Some(editor) = &mut self.pitch.editor
            && editor.owner.viewport == viewport
        {
            editor.owner.viewport = egui::ViewportId::ROOT;
        }
    }

    pub(crate) fn begin_pitch_export(
        &mut self,
        ctx: &Context,
        sheet: Sheet,
        options: ExportOptions,
        images: bool,
        visual: thinoda_io::VisualExportContext,
    ) {
        let extension = if images { "zip" } else { "pdf" };
        let Some(path) = crate::files::save_target(
            Some(t("Export")),
            &[(extension, &[extension])],
            &format!("presentation.{extension}"),
            None,
            crate::files::Target::Download,
        ) else {
            return;
        };
        let (sender, receiver) = mpsc::channel();
        self.pitch.output = Some(receiver);
        let repaint = ctx.clone();
        if let Err(error) =
            thinoda_platform::system::run_background("thinoda-pitch-export", move || {
                let result =
                    Self::pitch_bytes(&sheet, &options, images, visual).and_then(|bytes| {
                        thinoda_platform::fs::atomic_write(&path, &bytes, false)
                            .map_err(|error| error.to_string())?;
                        Ok(path)
                    });
                let _ = sender.send(result);
                repaint.request_repaint_of(egui::ViewportId::ROOT);
            })
        {
            self.pitch.output = None;
            self.toasts
                .error(format!("{}: {error}", t("Export failed")));
        }
    }

    fn pitch_bytes(
        sheet: &Sheet,
        options: &ExportOptions,
        images: bool,
        visual: thinoda_io::VisualExportContext,
    ) -> Result<Vec<u8>, String> {
        if images {
            thinoda_io::export_presentation_png_zip_with_visual_context(sheet, options, visual)
        } else {
            thinoda_io::export_presentation_pdf_with_visual_context(sheet, options, visual)
        }
        .map_err(crate::doc::export_error)
    }

    fn poll_pitch_export(&mut self, ctx: &Context) {
        let Some(receiver) = &self.pitch.output else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(t("Export worker stopped unexpectedly").into())
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
        };
        self.pitch.output = None;
        match result.and_then(|path| {
            crate::files::deliver(&path)?;
            Ok(path)
        }) {
            Ok(_) if crate::files::is_web() => self.toasts.success(t("Download started")),
            Ok(path) => self
                .toasts
                .success(format!("{} {}", t("Exported to"), path.display())),
            Err(error) => self
                .toasts
                .error(format!("{}: {error}", t("Export failed"))),
        };
    }
}

/// Converts the last painted canvas rectangle through the same camera as the map.
fn current_view_frame(view: &thinoda_canvas::MapView) -> Rect {
    let canvas = view.canvas_rect();
    let transform = thinoda_canvas::Xf {
        origin: canvas.center() + view.offset,
        zoom: view.zoom,
    };
    let min = transform.sheet(canvas.min);
    Rect::from_min_size(min, transform.sheet(canvas.max) - min)
}

/// Keep frame clips even when their labels are hidden by a slide's visibility
/// settings, and do not reroute a connector to a deliberately hidden topic.
fn presentation_paint_sheet(
    sheet: &Sheet,
    resolved: &thinoda_core::ResolvedPresentationSlide,
) -> Sheet {
    let mut paint_sheet = sheet.clone();
    let visible_zones: std::collections::HashSet<_> =
        resolved.zones.iter().map(|zone| zone.id).collect();
    paint_sheet.zones.retain_mut(|zone| {
        if visible_zones.contains(&zone.id) {
            true
        } else if zone.clip {
            zone.name.clear();
            zone.color = Some(thinoda_core::Color::rgba(0, 0, 0, 0));
            zone.background_color = None;
            true
        } else {
            false
        }
    });
    let visible_objects = resolved.scene_canvas_object_ids(sheet);
    paint_sheet
        .canvas
        .objects
        .retain(|object| visible_objects.contains(&object.id));
    paint_sheet
}
