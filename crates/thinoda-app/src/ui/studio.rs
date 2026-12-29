//! Project navigation shared by the desktop, browser and mobile hosts.

use super::{document_tabs, guarded_menu};
use crate::{
    app::{CenterMode, Cmd, SidebarFamily, ThinodaApp},
    brand,
    i18n::t,
    menus::{MenuEntry, PROJECT_FORMATS, export_entries, item},
};
use egui::{Align, Layout, RichText, Ui, vec2};
use thinoda_canvas::Action;
use thinoda_io::Format;
use thinoda_ui::{Bar, BarButton, icons, widgets};

mod start;

pub(super) const HEADER_HEIGHT: f32 = 56.0;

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
            let menu = BarButton::icon(icons::MENU, t("Main Menu"))
                .menu()
                .show(ui, Bar::Header);
            guarded_menu(ui, menu, |ui| self.main_menu(ui, &mut cmd));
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
                    let mut export = BarButton::icon(icons::EXPORT, t("Export")).menu();
                    if width >= 480.0 {
                        export = export.label(t("Export"));
                    }
                    let export = export.show(ui, Bar::Header);
                    guarded_menu(ui, export, |ui| self.studio_exchange(ui, &mut cmd));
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
                        Bar::Header.divider(ui);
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
                        Bar::Header.divider(ui);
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
                        vec2(space, Bar::Header.height_in(ui.ctx())),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if visible.len() > 1 && space >= 300.0 {
                                let (selected, new, close) = document_tabs(
                                    ui,
                                    Bar::Header,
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
        let mut button = BarButton::icon(icon, t(label))
            .hint(&hint)
            .selected(selected);
        if with_label {
            button = button.label(t(label));
        }
        let response = ui
            .add_enabled_ui(enabled, |ui| button.show(ui, Bar::Header))
            .inner;
        if response.clicked() {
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
        let close_width = if close {
            Bar::Header.height_in(ui.ctx()) + ui.spacing().item_spacing.x
        } else {
            0.0
        };
        let button = if width < 100.0 {
            BarButton::icon(icons::OPEN, t("Files"))
        } else {
            BarButton::text(&title, t("Files")).max_width(width - close_width)
        };
        let mut switch = None;
        let files = button.hint(&title).menu().show(ui, Bar::Header);
        guarded_menu(ui, files, |ui| {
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
        });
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
        entries.extend(export_entries(|format| {
            let scope = match format {
                Format::MindManager => t("Current sheet").to_owned(),
                Format::PowerPoint => format!("{}: {count}", t("Slides")),
                _ => format!("{}: {}", t("All sheets"), book.sheets.len()),
            };
            MenuEntry::Command {
                label: format!("{}  ·  {scope}", t(format.label())),
                command: Cmd::Export(format),
            }
        }));
        entries.push(MenuEntry::Separator);
        entries.push(item("Edit Presentation", Cmd::EditPresentation));
        if count > 0 {
            entries.push(item("Pitch", Cmd::Pitch));
        }
        self.render_menu_entries(ui, &entries, pending);
    }
}
