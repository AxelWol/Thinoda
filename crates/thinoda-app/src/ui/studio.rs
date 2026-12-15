//! Project navigation shared by the desktop, browser and mobile hosts.

use super::{document_tabs, guarded_menu_button};
use crate::{
    app::{CenterMode, Cmd, EXPORT_MENU, SidebarFamily, ThinodaApp},
    brand,
    i18n::t,
    menus::{MenuEntry, item},
};
use egui::{Align, Button, Layout, RichText, Ui, vec2};
use thinoda_canvas::Action;
use thinoda_io::Format;
use thinoda_ui::{Palette, icons, widgets};

mod start;

pub(super) const HEADER_HEIGHT: f32 = 56.0;
const PROJECT_FORMATS: [(Format, &str); 4] = [
    (Format::XMind, "Maps and sheets"),
    (Format::MindManager, "One map at a time"),
    (Format::DrawIo, "Multi-page diagrams"),
    (Format::PowerPoint, "Slide text to branches"),
];

#[derive(Default)]
pub(crate) struct StudioHome {
    pub(super) gallery: bool,
    pub(super) query: String,
}

impl ThinodaApp {
    pub(crate) fn studio_enabled(&self) -> bool {
        self.settings.studio_workspace.unwrap_or(false)
    }

    pub(super) fn studio_header(&mut self, ui: &mut Ui, show_doc: bool) {
        let mut cmd = None;
        let width = ui.available_width();
        let visible = self.visible_document_indices(self.current_viewport);
        let active = self.active;
        ui.spacing_mut().item_spacing.x = if width >= 900.0 { 12.0 } else { 4.0 };
        ui.horizontal_centered(|ui| {
            ui.scope(|ui| {
                ui.spacing_mut().button_padding = vec2(12.0, 10.0);
                guarded_menu_button(ui, RichText::new(icons::MENU).size(21.0), |ui| {
                    ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                    self.main_menu(ui, &mut cmd)
                })
                .response
                .accessible_name(t("Main Menu"))
                .on_hover_text(t("Main Menu"));
            });
            if show_doc {
                if width >= 330.0 {
                    self.studio_tool(ui, &mut cmd, Cmd::Home, "Home", false, false);
                }
            } else {
                if width >= 270.0 {
                    brand::logo(ui, 27.0);
                }
                if width >= 350.0 {
                    ui.label(RichText::new("Thinoda").size(18.0).strong());
                    ui.add_space(10.0);
                }
            }

            // Reserve the rightmost controls first. Optional tools yield to
            // document switching; their commands always remain in Main Menu.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if show_doc {
                    let export = if width >= 480.0 {
                        format!("{}  {}", t("Export"), icons::CHEVRON_DOWN)
                    } else {
                        icons::EXPORT.to_owned()
                    };
                    ui.scope(|ui| {
                        let palette = Palette::of_ui(ui);
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = palette.accent_soft;
                        ui.spacing_mut().button_padding = vec2(11.0, 9.0);
                        guarded_menu_button(
                            ui,
                            RichText::new(export).size(if width >= 480.0 { 14.0 } else { 20.0 }),
                            |ui| self.studio_exchange(ui, &mut cmd),
                        )
                        .response
                        .accessible_name(t("Export"))
                        .on_hover_text(t("Export"));
                    });
                    self.studio_tool(ui, &mut cmd, Cmd::Save, "Save", false, width >= 930.0);
                    if ui.available_width() > 118.0 {
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::ToggleFormatPanel,
                            "Format Panel",
                            self.inspector_visible(ui.ctx())
                                && self.sidebar_family == SidebarFamily::Format,
                            false,
                        );
                    }
                    if ui.available_width() > 265.0 {
                        self.studio_tool(ui, &mut cmd, Cmd::Find, "Find…", self.search.open, false);
                        ui.separator();
                    }
                    if ui.available_width() > 280.0 {
                        let labels = ui.available_width() >= 630.0;
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::EditPresentation,
                            "Slides",
                            false,
                            labels,
                        );
                        if ui.available_width() > 360.0 {
                            self.studio_tool(
                                ui,
                                &mut cmd,
                                Cmd::Gantt,
                                "Gantt Chart",
                                false,
                                labels,
                            );
                        }
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::ToggleOutliner,
                            if self.mode == CenterMode::Outliner {
                                "Map"
                            } else {
                                "Outliner"
                            },
                            false,
                            labels,
                        );
                        ui.separator();
                    }
                    if ui.available_width() > 300.0 {
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::Canvas(Action::Redo),
                            "Redo",
                            false,
                            false,
                        );
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::Canvas(Action::Undo),
                            "Undo",
                            false,
                            false,
                        );
                    }
                } else {
                    self.studio_tool(ui, &mut cmd, Cmd::Settings, "Settings", false, false);
                    if width >= 350.0 {
                        self.studio_tool(ui, &mut cmd, Cmd::UserGuide, "User Guide", false, false);
                    }
                    if ui.available_width() > 100.0 {
                        self.studio_tool(
                            ui,
                            &mut cmd,
                            Cmd::Palette,
                            "Command Palette…",
                            false,
                            width >= 700.0,
                        );
                    }
                }
                let space = ui.available_width();
                if !visible.is_empty() && space > 0.0 {
                    ui.allocate_ui_with_layout(
                        vec2(space, 44.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if visible.len() > 1 && space >= 300.0 {
                                let (selected, new, close) = document_tabs(
                                    ui,
                                    space,
                                    &self.docs,
                                    &visible,
                                    self.current_viewport,
                                    active,
                                );
                                if let Some(index) = selected {
                                    self.active = index;
                                }
                                if new {
                                    cmd = Some(Cmd::Home);
                                }
                                if let Some(index) = close {
                                    cmd = Some(Cmd::CloseTab(index));
                                }
                            } else {
                                self.studio_switcher(ui, &visible, &mut cmd);
                            }
                        },
                    );
                }
            });
        });
        if let Some(command) = cmd
            && widgets::touch_activation_allowed(ui.ctx())
        {
            self.exec(ui.ctx(), command);
        }
    }

    fn studio_tool(
        &self,
        ui: &mut Ui,
        pending: &mut Option<Cmd>,
        command: Cmd,
        label: &'static str,
        selected: bool,
        with_label: bool,
    ) {
        let icon = if command == Cmd::ToggleOutliner && self.mode == CenterMode::Outliner {
            icons::MAP
        } else {
            crate::command_icons::command_glyph(&command).symbol
        };
        let button = if with_label {
            Button::new((
                RichText::new(icon).size(18.0),
                RichText::new(t(label)).size(14.0),
            ))
        } else {
            Button::new(RichText::new(icon).size(20.0))
        };
        let enabled = match command {
            Cmd::Canvas(Action::Undo) => {
                self.command_available(&command)
                    || self.doc().is_some_and(|doc| doc.has_inspector_changes())
            }
            Cmd::Canvas(Action::Redo) => {
                self.command_available(&command)
                    && !self.doc().is_some_and(|doc| doc.has_inspector_changes())
            }
            _ => self.command_available(&command),
        };
        let hint = Self::shortcut_hint_for_mode(ui.ctx(), &command, self.mode).map_or_else(
            || t(label).to_owned(),
            |hint| format!("{}  {hint}", t(label)),
        );
        if ui
            .add_enabled(
                enabled,
                button
                    .min_size(vec2(44.0, 44.0))
                    .frame_when_inactive(selected)
                    .selected(selected),
            )
            .accessible_name(t(label))
            .on_hover_text(hint)
            .clicked()
        {
            *pending = Some(command);
        }
    }

    fn studio_switcher(&mut self, ui: &mut Ui, visible: &[usize], pending: &mut Option<Cmd>) {
        let title = self.doc().map_or_else(
            || t("Files").to_owned(),
            |doc| format!("{}{}", if doc.is_dirty() { "• " } else { "" }, doc.title()),
        );
        let width = ui.available_width();
        let close = self.doc().is_some() && width >= 210.0;
        let label = if width < 68.0 {
            RichText::new(icons::CHEVRON_DOWN).size(18.0)
        } else {
            RichText::new(format!("{}  {title}", icons::CHEVRON_DOWN)).strong()
        };
        let text = egui::WidgetText::from(label).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (width - if close { 72.0 } else { 20.0 }).max(18.0),
            egui::TextStyle::Button,
        );
        let mut switch = None;
        guarded_menu_button(ui, text, |ui| {
            ui.set_max_width((ui.ctx().content_rect().width() - 40.0).clamp(120.0, 360.0));
            ui.spacing_mut().interact_size.y = 38.0;
            for &index in visible {
                let doc = &self.docs[index];
                let label = format!("{}{}", if doc.is_dirty() { "• " } else { "" }, doc.title());
                let selected = ui.selectable_label(index == self.active, label);
                if selected.clicked() && widgets::touch_activation_allowed(ui.ctx()) {
                    switch = Some(index);
                    ui.close();
                }
            }
            ui.separator();
            self.render_menu_entry(ui, &item("New Tab", Cmd::Home), pending);
            self.render_menu_entry(ui, &item("Open…", Cmd::Open), pending);
            if self.doc().is_some() {
                self.render_menu_entry(ui, &item("Close Tab", Cmd::CloseTab(self.active)), pending);
            }
        })
        .response
        .accessible_name(t("Files"))
        .on_hover_text(title);
        if let Some(index) = switch {
            self.active = index;
        }
        if close {
            self.studio_tool(
                ui,
                pending,
                Cmd::CloseTab(self.active),
                "Close Tab",
                false,
                false,
            );
        }
    }

    fn studio_exchange(&mut self, ui: &mut Ui, pending: &mut Option<Cmd>) {
        let Some(doc) = self.doc() else { return };
        let book = doc.doc.workbook();
        let count = book.active().presentation.slides.len();
        let width = (ui.ctx().content_rect().width() - 44.0).clamp(120.0, 320.0);
        ui.set_width(width);
        ui.spacing_mut().button_padding = vec2(8.0, 5.0);
        ui.spacing_mut().interact_size.y = 36.0;
        if let Some(source) = &doc.import_source {
            ui.add(
                egui::Label::new(format!(
                    "{}: {}",
                    t("Converted copy"),
                    crate::startup::display_name(source)
                ))
                .wrap(),
            );
        }
        if let Some(path) = &doc.path {
            ui.add(
                egui::Label::new(format!(
                    "{}: {}",
                    t("File"),
                    crate::startup::display_name(path)
                ))
                .wrap(),
            );
        }
        ui.label(t("Save as .thinoda to keep the complete project."));
        let mut entries = vec![
            item("Save As…", Cmd::SaveAs),
            MenuEntry::Separator,
            MenuEntry::Caption(t("Export a copy").to_owned()),
        ];
        for (format, _) in PROJECT_FORMATS {
            let scope = match format {
                Format::MindManager => t("Current sheet").to_owned(),
                Format::PowerPoint => format!("{}: {count}", t("Slides")),
                _ => format!("{}: {}", t("All sheets"), book.sheets.len()),
            };
            entries.push(MenuEntry::Command {
                label: format!("{}  ·  {scope}", t(format.label())),
                command: Cmd::Export(format),
            });
        }
        entries.push(MenuEntry::Submenu {
            label: t("More formats").to_owned(),
            entries: EXPORT_MENU
                .iter()
                .filter(|format| !PROJECT_FORMATS.iter().any(|(family, _)| family == *format))
                .map(|format| item(format.label(), Cmd::Export(*format)))
                .collect(),
        });
        entries.push(MenuEntry::Separator);
        entries.push(item("Edit Presentation", Cmd::EditPresentation));
        if count > 0 {
            entries.push(item("Pitch", Cmd::Pitch));
        }
        self.render_menu_entries(ui, &entries, pending);
    }
}
