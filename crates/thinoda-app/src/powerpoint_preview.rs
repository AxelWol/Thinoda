use egui::{Ui, vec2};
use thinoda_core::{Layout, Rect, Sheet};
use thinoda_io::PresentationAspectRatio;
use thinoda_ui::{Palette, icons, widgets};

use crate::i18n::t;

#[derive(Clone, PartialEq)]
struct PreviewKey {
    document: String,
    sheet: usize,
    revision: u64,
    index: usize,
    ratio: PresentationAspectRatio,
    include_sheet_visuals: bool,
    dark: bool,
    pixels_per_point: f32,
}

struct VectorPreview {
    sheet: Sheet,
    layout: Layout,
    frame: Rect,
}

#[derive(Default)]
pub(crate) struct PowerPointPreview {
    index: usize,
    rendered: Option<(PreviewKey, Result<VectorPreview, String>)>,
}

impl PowerPointPreview {
    fn navigate(&mut self, ui: &mut Ui, total: usize) {
        if total == 0 {
            return;
        }
        self.index = self.index.min(total - 1);
        ui.horizontal_wrapped(|ui| {
            let allowed = widgets::touch_activation_allowed(ui.ctx());
            if total > 1 {
                for (icon, label, destination) in [
                    (
                        icons::ARROW_LEFT,
                        t("Previous Slide"),
                        self.index.checked_sub(1),
                    ),
                    (
                        icons::ARROW_RIGHT,
                        t("Next Slide"),
                        (self.index + 1 < total).then_some(self.index + 1),
                    ),
                ] {
                    if ui
                        .add_enabled(
                            destination.is_some(),
                            egui::Button::new(egui::RichText::new(icon).size(16.0)),
                        )
                        .accessible_name(label)
                        .on_hover_text(label)
                        .clicked()
                        && allowed
                        && let Some(index) = destination
                    {
                        self.index = index;
                    }
                }
            }
            ui.label(format!(
                "{}  ·  {} / {total}",
                t("Slide preview"),
                self.index + 1
            ));
        });
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        sheet: &Sheet,
        owner: &(String, usize, u64),
        ratio: PresentationAspectRatio,
        include_sheet_visuals: bool,
        available: egui::Vec2,
    ) {
        let dark = Palette::of_ui(ui).dark;
        if self.rendered.as_ref().is_some_and(|(key, _)| {
            key.document != owner.0
                || key.sheet != owner.1
                || key.revision != owner.2
                || key.include_sheet_visuals != include_sheet_visuals
        }) {
            self.index = 0;
        }
        self.navigate(
            ui,
            sheet.presentation.slides.len() + usize::from(include_sheet_visuals),
        );
        let key = PreviewKey {
            document: owner.0.clone(),
            sheet: owner.1,
            revision: owner.2,
            index: self.index,
            ratio,
            include_sheet_visuals,
            dark,
            pixels_per_point: ui.ctx().pixels_per_point(),
        };
        if self
            .rendered
            .as_ref()
            .is_none_or(|(rendered, _)| *rendered != key)
        {
            let result = (|| {
                thinoda_core::images::validate_visual(sheet)?;
                let resolved = if include_sheet_visuals && self.index == 0 {
                    thinoda_io::presentation::resolve_full_sheet_slide(
                        sheet,
                        &thinoda_io::ExportOptions {
                            dark,
                            ..Default::default()
                        },
                    )
                    .map_err(|error| error.to_string())?
                } else {
                    let slide = sheet.presentation.slides.get(self.index - usize::from(include_sheet_visuals))
                        .ok_or_else(|| t("No slides yet. Generate branch and Zone slides, or add the selected branch.").to_owned())?;
                    let layout = thinoda_core::layout_sheet(
                        sheet,
                        &thinoda_canvas::EguiMeasure::new(ui.ctx()),
                        dark,
                    );
                    thinoda_core::resolve_presentation_slide(sheet, slide, &layout)?
                };
                let frame = thinoda_io::presentation::fit_presentation_frame(resolved.frame, ratio)
                    .map_err(|error| error.to_string())?;
                let mut sheet = sheet.clone();
                let visible = resolved.scene_canvas_object_ids(&sheet);
                sheet
                    .canvas
                    .objects
                    .retain(|object| visible.contains(&object.id));
                sheet.zones = resolved.zones;
                Ok(VectorPreview {
                    sheet,
                    layout: resolved.layout,
                    frame,
                })
            })();
            self.rendered = Some((key, result));
        }

        let mut retry = false;
        egui::Frame::new()
            .fill(Palette::of_ui(ui).surface_alt)
            .inner_margin(8.0)
            .show(ui, |ui| {
                let size = (available - vec2(16.0, 16.0)).max(vec2(1.0, 1.0));
                if let Some((_, result)) = &self.rendered {
                    match result {
                        Ok(scene) => {
                            let (region, response) =
                                ui.allocate_exact_size(size, egui::Sense::hover());
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Image,
                                    true,
                                    t("Slide preview"),
                                )
                            });
                            let zoom = (region.width() / scene.frame.size.x)
                                .min(region.height() / scene.frame.size.y);
                            let center = scene.frame.center();
                            let xf = thinoda_canvas::Xf {
                                origin: region.center() - vec2(center.x, center.y) * zoom,
                                zoom,
                            };
                            let crop = xf.rect(scene.frame).intersect(region);
                            let painter = ui.painter_at(crop);
                            let background =
                                thinoda_core::theme::Theme::for_settings(&scene.sheet.theme)
                                    .background(&scene.sheet.theme, dark);
                            painter.rect_filled(crop, 0.0, thinoda_canvas::color32(background));
                            thinoda_canvas::paint_map(
                                &painter,
                                &scene.sheet,
                                &scene.layout,
                                xf,
                                &thinoda_canvas::PaintOptions {
                                    dark,
                                    accent: Palette::of_ui(ui).accent,
                                    ..Default::default()
                                },
                            );
                        }
                        Err(error) => {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                format!("{}: {error}", t("Slide preview failed")),
                            );
                            retry = ui.button(t("Retry")).clicked()
                                && thinoda_ui::widgets::touch_activation_allowed(ui.ctx());
                        }
                    }
                }
            });
        if retry {
            self.rendered = None;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn preview_follows_slide_order_and_resets_when_an_overview_is_prepended() {
        let mut sheet = Sheet::new("Preview", "Center");
        let first = sheet.add_child(sheet.root, None, "Opening");
        let last = sheet.add_child(sheet.root, None, "Closing");
        sheet.presentation =
            thinoda_io::generate_presentation(&sheet, &Default::default()).unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_context_setup(crate::install_context)
            .build_ui_state(
                move |ui, state: &mut (PowerPointPreview, bool)| {
                    state.0.show(
                        ui,
                        &sheet,
                        &("source".into(), 0, 1),
                        PresentationAspectRatio::default(),
                        state.1,
                        vec2(360.0, 220.0),
                    );
                },
                (PowerPointPreview::default(), false),
            );
        let visible = |h: &egui_kittest::Harness<'_, (PowerPointPreview, bool)>, id| {
            h.state()
                .0
                .rendered
                .as_ref()
                .unwrap()
                .1
                .as_ref()
                .unwrap()
                .layout
                .topics
                .contains_key(&id)
        };
        h.run_steps(3);
        assert!(visible(&h, first) && !visible(&h, last));
        h.get_by_label(t("Next Slide")).click();
        h.run_steps(3);
        assert!(!visible(&h, first) && visible(&h, last));
        h.state_mut().1 = true;
        h.run_steps(3);
        assert!(visible(&h, first) && visible(&h, last));
        h.get_by_label(t("Next Slide")).click();
        h.run_steps(3);
        assert!(visible(&h, first) && !visible(&h, last));
    }

    #[test]
    fn preview_and_export_use_the_same_resolved_page_theme() {
        let sheet = crate::visual_export::test_helpers::sheet();
        for dark in [false, true] {
            let accent = egui::Color32::from_rgb(221, 12, 179);
            let ctx = crate::visual_export::test_helpers::context(accent, dark);
            let mut preview = PowerPointPreview::default();
            let mut output = ctx.run_ui(crate::visual_export::test_helpers::input(), |ui| {
                preview.show(
                    ui,
                    &sheet,
                    &("source".into(), 0, 1),
                    PresentationAspectRatio::Widescreen16x9,
                    false,
                    vec2(400.0, 300.0),
                );
            });
            output.textures_delta.clear();
            let background = thinoda_core::theme::Theme::for_settings(&sheet.theme)
                .background(&sheet.theme, dark);
            let canvas_background = thinoda_canvas::color32(background);
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::Shape::Rect(rect)
                    if rect.fill == canvas_background
                        && rect.rect.width() > 100.0
                        && rect.rect.height() > 100.0
            )));
            let options = crate::visual_export::options_for_gui_export(
                thinoda_io::Format::PowerPoint,
                dark,
                PresentationAspectRatio::Widescreen16x9,
                false,
                false,
            );
            let bytes =
                thinoda_io::presentation::render_presentation_pptx_slide_png_with_visual_context(
                    &sheet,
                    0,
                    &options,
                    crate::visual_export::for_view(accent, dark),
                )
                .unwrap();
            let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
            assert_eq!(
                image.get_pixel(0, 0).0,
                [background.r, background.g, background.b, background.a]
            );
        }
    }

    #[test]
    fn powerpoint_preview_uses_the_current_accent_for_automatic_board_strokes() {
        let sheet = crate::visual_export::test_helpers::sheet();
        for dark in [false, true] {
            let accent = egui::Color32::from_rgb(221, 12, 179);
            let ctx = crate::visual_export::test_helpers::context(accent, dark);
            let mut preview = PowerPointPreview::default();
            for accent in [accent, egui::Color32::TRANSPARENT] {
                crate::visual_export::test_helpers::set_accent(&ctx, accent, dark);
                let mut output = ctx.run_ui(crate::visual_export::test_helpers::input(), |ui| {
                    preview.show(
                        ui,
                        &sheet,
                        &("source".into(), 0, 1),
                        PresentationAspectRatio::Widescreen16x9,
                        false,
                        vec2(400.0, 300.0),
                    );
                });
                output.textures_delta.clear();
                crate::visual_export::test_helpers::assert_stroke(
                    &output,
                    thinoda_canvas::automatic_board_stroke(accent, dark),
                );
            }
        }
    }

    #[test]
    fn preview_is_vector_and_rekeys_for_ratio_theme_and_revision() {
        let mut sheet = Sheet::new("Preview", "Center");
        sheet.insert_child(sheet.root, "Editable topic").unwrap();
        sheet.presentation =
            thinoda_io::generate_presentation(&sheet, &Default::default()).unwrap();
        let original = sheet.clone();
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            move |ui, state: &mut (PowerPointPreview, PresentationAspectRatio, u64)| {
                state.0.show(
                    ui,
                    &sheet,
                    &("source".into(), 0, state.2),
                    state.1,
                    false,
                    vec2(400.0, 250.0),
                );
            },
            (
                PowerPointPreview::default(),
                PresentationAspectRatio::Widescreen16x9,
                1,
            ),
        );
        h.run_steps(2);
        let scene = h.state().0.rendered.as_ref().unwrap().1.as_ref().unwrap();
        assert!(!scene.layout.topics.is_empty());
        assert!((scene.frame.size.x / scene.frame.size.y - 16.0 / 9.0).abs() < 0.001);
        assert_eq!(scene.sheet.presentation, original.presentation);
        h.state_mut().1 = PresentationAspectRatio::Standard4x3;
        h.state_mut().2 = 2;
        h.ctx.set_visuals(egui::Visuals::dark());
        h.run_steps(2);
        let (key, scene) = h.state().0.rendered.as_ref().unwrap();
        assert!(key.dark);
        assert_eq!(key.revision, 2);
        let scene = scene.as_ref().unwrap();
        assert!((scene.frame.size.x / scene.frame.size.y - 4.0 / 3.0).abs() < 0.001);
    }

    #[test]
    fn preview_reports_an_empty_deck_without_a_fallback_map() {
        let sheet = Sheet::new("Empty", "Must not appear");
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            move |ui, preview: &mut PowerPointPreview| {
                preview.show(
                    ui,
                    &sheet,
                    &("source".into(), 0, 1),
                    PresentationAspectRatio::default(),
                    false,
                    vec2(400.0, 250.0),
                );
            },
            PowerPointPreview::default(),
        );
        h.run_steps(2);
        assert!(h.state().rendered.as_ref().unwrap().1.is_err());
    }

    #[test]
    fn overview_option_rekeys_an_empty_deck_to_a_complete_sheet_preview() {
        let mut sheet = Sheet::new("Overview", "Visible map");
        let object = sheet
            .add_canvas_object(thinoda_core::CanvasObject::shape(
                thinoda_core::ShapeKind::Diamond,
                Rect::from_min_size(
                    thinoda_core::Vec2::new(900.0, 100.0),
                    thinoda_core::Vec2::new(100.0, 60.0),
                ),
            ))
            .unwrap();
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            move |ui, state: &mut (PowerPointPreview, bool)| {
                state.0.show(
                    ui,
                    &sheet,
                    &("source".into(), 0, 1),
                    PresentationAspectRatio::default(),
                    state.1,
                    vec2(400.0, 250.0),
                );
            },
            (PowerPointPreview::default(), false),
        );
        h.run_steps(2);
        assert!(h.state().0.rendered.as_ref().unwrap().1.is_err());
        h.state_mut().1 = true;
        h.run_steps(2);
        let (key, result) = h.state().0.rendered.as_ref().unwrap();
        assert!(key.include_sheet_visuals);
        let preview = result.as_ref().unwrap();
        assert!(preview.sheet.canvas.object(object).is_some());
        assert!(preview.frame.max().x >= 1000.0);
    }
}
