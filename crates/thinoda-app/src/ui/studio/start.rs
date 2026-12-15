//! Project start: a continuous map, diagram and deck strip, then actual files.

use super::PROJECT_FORMATS;
use crate::{
    app::{Cmd, ThinodaApp},
    brand::{self, GOLD, INK, MINT, SKY},
    i18n::t,
    ui::reveal_changed_focus,
};
use egui::{
    Align, Align2, Button, Color32, FontId, Layout, Painter, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use thinoda_core::templates;
use thinoda_ui::{Palette, icons, widgets};

const PAPER: Color32 = Color32::from_rgb(236, 248, 251);

impl ThinodaApp {
    pub(in crate::ui) fn studio_start(&mut self, ui: &mut Ui) {
        let palette = Palette::of_ui(ui);
        let mut cmd = None;
        let touch = widgets::touch_activation_allowed(ui.ctx());
        let margin = ((ui.available_width() - 1080.0) / 2.0).max(if ui.available_width() < 620.0 {
            14.0
        } else {
            40.0
        });
        let top = (ui.available_height() * 0.04).clamp(12.0, 40.0);
        egui::Frame::new().fill(palette.bg).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical()
                .id_salt("studio_projects")
                .show(ui, |ui| {
                    ui.add_space(top);
                    ui.horizontal_top(|ui| {
                        ui.add_space(margin);
                        ui.vertical(|ui| {
                            let width = (ui.available_width() - margin).max(1.0);
                            ui.set_width(width);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;
                                let size = if width < 500.0 { 25.0 } else { 32.0 };
                                ui.heading(RichText::new(t("Projects")).size(size).strong());
                                if width >= 620.0 {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        open_button(ui, &mut cmd);
                                        if ui
                                            .add(quiet(icons::LINK, "Import draw.io link…"))
                                            .accessible_name(t("Import draw.io link…"))
                                            .clicked()
                                        {
                                            cmd = Some(Cmd::ImportDrawioLink);
                                        }
                                    });
                                } else {
                                    open_button(ui, &mut cmd);
                                }
                            });
                            ui.add_space(14.0);
                            starters(ui, &mut cmd);
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 20.0;
                                if ui
                                    .add(quiet(icons::TEMPLATE, "Browse templates"))
                                    .accessible_name(t("Browse templates"))
                                    .clicked()
                                    && touch
                                {
                                    self.studio_home.gallery = true;
                                    self.studio_home.query.clear();
                                    self.template_choice = None;
                                    self.template_category = None;
                                }
                                if ui
                                    .add(quiet(icons::BOARD_FRAME, "Blank Canvas"))
                                    .accessible_name(t("Blank Canvas"))
                                    .clicked()
                                {
                                    cmd = Some(Cmd::NewFromTemplate("blank-canvas"));
                                }
                                if width < 620.0
                                    && ui
                                        .add(quiet(icons::LINK, "Import draw.io link…"))
                                        .accessible_name(t("Import draw.io link…"))
                                        .clicked()
                                {
                                    cmd = Some(Cmd::ImportDrawioLink);
                                }
                            });
                            ui.add_space(22.0);
                            if width >= 700.0 {
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(width * 0.55);
                                        self.recent_projects(ui, &mut cmd);
                                    });
                                    ui.add_space(36.0);
                                    ui.vertical(|ui| {
                                        ui.set_width(ui.available_width());
                                        format_guide(ui);
                                    });
                                });
                            } else {
                                self.recent_projects(ui, &mut cmd);
                                ui.add_space(20.0);
                                format_guide(ui);
                            }
                            ui.add_space(18.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                brand::github_badge(ui, 44.0);
                            });
                        });
                    });
                    reveal_changed_focus(ui);
                });
        });
        if touch && let Some(command) = cmd {
            self.exec(ui.ctx(), command);
        }
    }

    fn recent_projects(&mut self, ui: &mut Ui, cmd: &mut Option<Cmd>) {
        let palette = Palette::of_ui(ui);
        ui.heading(t("Recent"));
        ui.add_space(6.0);
        let mut pin = None;
        let recent = self.settings.existing_recent();
        if recent.is_empty() {
            ui.label(RichText::new(t("No recent files")).color(palette.text_muted));
        }
        for entry in recent.iter().take(20) {
            let path = &entry.path;
            ui.separator();
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 52.0).max(40.0);
                let name = crate::startup::display_name(path);
                let location = path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let cloud = thinoda_platform::cloud::provider_for_path(&self.services.cloud, path);
                let location = match cloud {
                    Some(provider) => format!("{} · {location}", provider.name),
                    None => location,
                };
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    &format!("{name}\n"),
                    0.0,
                    egui::TextFormat::simple(FontId::proportional(15.0), palette.text),
                );
                job.append(
                    &location,
                    0.0,
                    egui::TextFormat::simple(FontId::proportional(12.0), palette.text_muted),
                );
                if ui
                    .add_sized(vec2(width, 50.0), Button::new(job).frame(false).truncate())
                    .accessible_name(path.display().to_string())
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    *cmd = Some(Cmd::OpenPath(path.clone()));
                }
                let (icon, label) = if entry.pinned {
                    (icons::PIN, t("Unpin"))
                } else {
                    (icons::UNPIN, t("Pin"))
                };
                if ui
                    .add(
                        Button::new(RichText::new(icon).size(19.0))
                            .frame(false)
                            .min_size(vec2(44.0, 44.0))
                            .selected(entry.pinned),
                    )
                    .accessible_name(format!("{label}: {name}"))
                    .on_hover_text(label)
                    .clicked()
                    && widgets::touch_activation_allowed(ui.ctx())
                {
                    pin = Some((path.clone(), !entry.pinned));
                }
            });
        }
        if recent.len() < 3 {
            ui.add_space(18.0);
            ui.heading(t("Templates"));
            ui.add_space(4.0);
            for id in ["meeting", "project", "swimlane"] {
                let Some(info) = templates::TEMPLATES.iter().find(|info| info.id == id) else {
                    continue;
                };
                ui.separator();
                let slot = egui::IdSalt::new("template");
                let row = Button::new((
                    egui::Atom::custom(slot, vec2(76.0, 46.0)),
                    RichText::new(t(info.name)).size(15.0),
                ))
                .frame_when_inactive(false)
                .wrap()
                .atom_ui(ui);
                if let Some(rect) = row.rect(slot).filter(|rect| ui.is_rect_visible(*rect)) {
                    crate::template_gallery::paint_preview(ui, rect, info.id);
                }
                if row.response.clicked() {
                    *cmd = Some(Cmd::NewFromTemplate(info.id));
                }
            }
        }
        if let Some((path, pinned)) = pin {
            self.settings.pin_recent(path, pinned);
            self.save_settings();
        }
    }
}

fn open_button(ui: &mut Ui, cmd: &mut Option<Cmd>) {
    let (fill, text) = if ui.visuals().dark_mode {
        (MINT, INK)
    } else {
        (INK, PAPER)
    };
    let label = t("Open File…");
    let button = Button::new(
        RichText::new(format!("{}   {label}", icons::OPEN))
            .size(16.0)
            .strong()
            .color(text),
    )
    .corner_radius(8)
    .fill(fill)
    .min_size(vec2(144.0, 46.0));
    if ui.add(button).accessible_name(label).clicked() {
        *cmd = Some(Cmd::Open);
    }
}

fn quiet(icon: &str, label: &'static str) -> Button<'static> {
    Button::new(RichText::new(format!("{icon}   {}", t(label))).size(14.0))
        .frame_when_inactive(false)
        .min_size(vec2(0.0, 44.0))
        .wrap()
}

fn format_guide(ui: &mut Ui) {
    let palette = Palette::of_ui(ui);
    ui.heading(t("Import and Export"));
    ui.add_space(6.0);
    for (format, description) in PROJECT_FORMATS {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t(format.label())).strong().size(15.0));
            ui.label(
                RichText::new(format!(".{}", format.extensions()[0])).color(palette.text_muted),
            );
        });
        ui.label(RichText::new(t(description)).color(palette.text_muted));
    }
    ui.add_space(6.0);
    ui.label(t("Save as .thinoda to keep the complete project."));
}

fn starters(ui: &mut Ui, cmd: &mut Option<Cmd>) {
    let width = ui.available_width();
    let stacked = width < 620.0;
    let height = if stacked {
        264.0
    } else {
        (width * 0.21).clamp(168.0, 218.0)
    };
    let (strip, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(strip);
    painter.rect_filled(strip, 14, INK);
    let rule = Color32::from_rgb(55, 84, 100);
    for (index, (name, action, accent)) in [
        ("Mind Map", Cmd::New, MINT),
        ("Flowchart", Cmd::NewFromTemplate("flowchart"), SKY),
        ("New presentation", Cmd::NewPresentation, GOLD),
    ]
    .into_iter()
    .enumerate()
    {
        let size = if stacked {
            vec2(width, height / 3.0)
        } else {
            vec2(width / 3.0, height)
        };
        let axis = if stacked {
            vec2(0.0, size.y)
        } else {
            vec2(size.x, 0.0)
        };
        let rect = Rect::from_min_size(strip.min + axis * index as f32, size);
        if index != 0 {
            let ends = if stacked {
                [
                    rect.left_top() + vec2(18.0, 0.0),
                    rect.right_top() - vec2(18.0, 0.0),
                ]
            } else {
                [
                    rect.left_top() + vec2(0.0, 18.0),
                    rect.left_bottom() - vec2(0.0, 18.0),
                ]
            };
            painter.line_segment(ends, Stroke::new(1.0, rule));
        }
        let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
        let label = t(name);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        let active = response.hovered() || response.has_focus();
        if active {
            painter.rect_filled(rect.shrink(5.0), 10, Color32::from_rgb(29, 64, 83));
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.shrink(5.0),
                10,
                Stroke::new(2.0, accent),
                StrokeKind::Inside,
            );
        }
        let art = if stacked {
            Rect::from_min_size(
                rect.min + vec2(10.0, 5.0),
                vec2((width * 0.36).min(146.0), size.y - 10.0),
            )
        } else {
            Rect::from_min_max(rect.min + vec2(16.0, 16.0), rect.max - vec2(16.0, 53.0))
        };
        illustration(&painter, art, index, accent);
        let left = if stacked {
            art.right() + 10.0
        } else {
            rect.left() + 24.0
        };
        let y = if stacked {
            rect.center().y
        } else {
            rect.bottom() - 33.0
        };
        let title = painter.layout(
            label.to_owned(),
            FontId::proportional(if stacked { 16.0 } else { 18.0 }),
            PAPER,
            (rect.right() - left - 44.0).max(20.0),
        );
        painter.galley(pos2(left, y - title.size().y / 2.0), title, PAPER);
        painter.text(
            pos2(rect.right() - 25.0, y),
            Align2::CENTER_CENTER,
            if active {
                icons::ARROW_RIGHT
            } else {
                icons::ADD
            },
            FontId::proportional(22.0),
            accent,
        );
        let key = response.has_focus()
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
            });
        if ui.is_enabled() && (key || response.clicked()) {
            *cmd = Some(action);
        }
    }
}

fn illustration(p: &Painter, area: Rect, index: usize, accent: Color32) {
    let scale = (area.width() / 212.0).min(area.height() / 116.0);
    let at = |x, y| area.center() + vec2(x, y) * scale;
    let block = |x, y, w, h, r, color| {
        p.rect_filled(
            Rect::from_center_size(at(x, y), vec2(w, h) * scale),
            r * scale,
            color,
        );
    };
    let stroke = Stroke::new(2.5 * scale, accent);
    match index {
        0 => {
            for (x, y, color) in [
                (-76.0, -31.0, GOLD),
                (-76.0, 31.0, MINT),
                (76.0, -31.0, SKY),
                (76.0, 31.0, MINT),
            ] {
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [at(0.0, 0.0), at(x * 0.63, 0.0), at(x * 0.37, y), at(x, y)],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2.5 * scale, color),
                ));
                block(x, y, 46.0, 15.0, 7.0, color);
            }
            block(0.0, 0.0, 64.0, 29.0, 13.0, PAPER);
            block(0.0, 0.0, 34.0, 3.0, 1.5, INK);
        }
        1 => {
            p.line_segment([at(-68.0, 0.0), at(0.0, 0.0)], stroke);
            for y in [-32.0, 32.0] {
                p.add(egui::Shape::line(
                    vec![at(0.0, 0.0), at(0.0, y), at(56.0, y)],
                    stroke,
                ));
                p.add(egui::Shape::convex_polygon(
                    vec![at(46.0, y - 5.0), at(55.0, y), at(46.0, y + 5.0)],
                    accent,
                    Stroke::NONE,
                ));
                block(77.0, y, 44.0, 20.0, 4.0, if y < 0.0 { MINT } else { PAPER });
            }
            block(-74.0, 0.0, 48.0, 24.0, 12.0, SKY);
            p.add(egui::Shape::convex_polygon(
                vec![at(-22.0, 0.0), at(0.0, -20.0), at(22.0, 0.0), at(0.0, 20.0)],
                GOLD,
                Stroke::NONE,
            ));
        }
        _ => {
            for (x, y, color) in [(21.0, -12.0, SKY), (0.0, 0.0, MINT), (-21.0, 12.0, PAPER)] {
                block(x, y, 125.0, 76.0, 7.0, INK);
                block(x, y, 120.0, 71.0, 5.0, color);
            }
            block(-44.0, 0.0, 46.0, 6.0, 2.0, INK);
            block(-50.0, 12.0, 34.0, 3.0, 1.0, INK);
            block(-54.0, 20.0, 26.0, 3.0, 1.0, INK);
            for (x, h, color) in [
                (1.0, 13.0, SKY),
                (12.0, 24.0, Color32::from_rgb(18, 141, 135)),
                (23.0, 38.0, GOLD),
            ] {
                block(x, 30.0 - h / 2.0, 8.0, h, 2.0, color);
            }
        }
    }
}
