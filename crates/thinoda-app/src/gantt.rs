//! A synchronized projection of sheet tasks, never a second document owner.

use egui::{Align, Context, Layout, RichText, Ui, vec2};
use std::{path::PathBuf, sync::mpsc};
use thinoda_core::{ComputedTask, LocalDate, Sheet, Task, TopicId, WorkCalendar};
use thinoda_ui::{Palette, icons, widgets};

use crate::{
    app::{Cmd, ThinodaApp},
    doc::OpenDoc,
    i18n::t,
    ui::{WorkspaceRow, workspace_label, workspace_topic_title},
};

mod timeline;

#[cfg(test)]
#[path = "gantt_tests.rs"]
mod tests;

#[derive(Default)]
pub(crate) struct GanttState {
    owner: Option<(String, usize)>,
    root: Option<TopicId>,
    switch_error: Option<String>,
    day_width: f32,
    choosing_topic: bool,
    query: String,
    output: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}

enum ChartAction {
    Plan(TopicId),
    Change(TopicId, Task),
    Calendar,
    Undo,
    Redo,
    Print,
    Export(&'static str),
}

impl GanttState {
    fn workspace(
        &mut self,
        ui: &mut Ui,
        doc: &OpenDoc,
        sheet_index: usize,
        embedded: bool,
    ) -> Result<Option<ChartAction>, String> {
        let sheet = doc
            .doc
            .workbook()
            .sheets
            .get(sheet_index)
            .filter(|sheet| Some(sheet.root) == self.root)
            .ok_or_else(|| t("The document changed. Try again.").to_owned())?;
        let selected = (doc.doc.active_index() == sheet_index)
            .then(|| doc.view.primary())
            .flatten();
        let owner = egui::Id::unique((
            "gantt_sheet",
            doc.doc.instance_id(),
            sheet_index,
            sheet.root,
        ));
        let palette = Palette::of_ui(ui);
        ui.painter().rect_filled(ui.max_rect(), 0, palette.surface);
        ui.spacing_mut().item_spacing.y = 0.0;
        let count = sheet.scheduling.tasks.len();
        let schedule = (1..=1000)
            .contains(&count)
            .then(|| sheet.compute_schedule());
        let range = schedule
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .and_then(|tasks| timeline_range(tasks.values().copied()));
        if !embedded {
            let title = t("Gantt Chart");
            let detail = range.and_then(|(start, end)| {
                let caption = format!("{}   ·   {start} – {end}", sheet.title);
                let measure = |text: &str, size| {
                    ui.painter()
                        .layout_no_wrap(text.into(), egui::FontId::proportional(size), palette.text)
                        .size()
                        .x
                };
                (measure(title, 17.0) + measure(&caption, 14.0) + 76.0 <= ui.available_width())
                    .then_some(caption)
            });
            crate::ui::workspace_heading(
                ui,
                icons::GANTT,
                title,
                detail.as_deref().unwrap_or(&sheet.title),
                None,
            );
        }
        let action = self.toolbar(ui, doc, sheet, range);
        if action.is_some() {
            return Ok(action);
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        if count == 0 || self.choosing_topic {
            return Ok(self
                .choose_topic(ui, owner, sheet, selected)
                .map(ChartAction::Plan));
        }
        let Some(schedule) = schedule else {
            ui.colored_label(
                palette.danger,
                t("Too many tasks for the interactive chart. Use Gantt export."),
            );
            return Ok(None);
        };
        let schedule = match schedule {
            Ok(schedule) => schedule,
            Err(error) => {
                ui.colored_label(palette.danger, crate::i18n::model_error(error));
                return Ok(None);
            }
        };
        let chart = timeline::Timeline::new(self.day_width, range, ui.available_width());
        chart.show(ui, owner, doc.doc.state_id(), selected, sheet, &schedule)
    }

    fn toolbar(
        &mut self,
        ui: &mut Ui,
        doc: &OpenDoc,
        sheet: &Sheet,
        range: Option<(LocalDate, LocalDate)>,
    ) -> Option<ChartAction> {
        let width = ui.available_width();
        let compact = width < 900.0;
        let has_tasks = !sheet.scheduling.tasks.is_empty();
        let touch = widgets::touch_activation_allowed(ui.ctx());
        let mut action = None;
        let response = ui.allocate_ui_with_layout(
            vec2(width, if compact { 40.0 } else { 50.0 }),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = if compact { 3.0 } else { 8.0 };
                ui.add_space(if compact { 2.0 } else { 10.0 });
                if has_tasks {
                    let (label, icon) = if self.choosing_topic {
                        (t("Back"), icons::ARROW_LEFT)
                    } else {
                        (t("Add task"), icons::ADD)
                    };
                    let available = self.choosing_topic
                        || sheet
                            .content_topics()
                            .any(|topic| !sheet.scheduling.tasks.contains_key(&topic.id));
                    let button = ui
                        .add_enabled_ui(available, |ui| {
                            if width >= 480.0 {
                                widgets::primary_button(ui, label)
                            } else {
                                widgets::icon_button(ui, icon, label, true)
                            }
                        })
                        .inner;
                    if button.clicked() && touch {
                        self.choosing_topic = !self.choosing_topic;
                        self.query.clear();
                    }
                }
                let show_tool = |ui: &mut Ui, icon, label| {
                    if compact {
                        widgets::icon_button(ui, icon, label, false)
                    } else {
                        let button = if thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icon) {
                            egui::Button::new((RichText::new(icon).size(17.0), label))
                        } else {
                            egui::Button::new(label)
                        };
                        ui.add(button.frame_when_inactive(false).min_size(vec2(0.0, 32.0)))
                            .accessible_name(label)
                    }
                };
                if show_tool(ui, icons::CALENDAR, t("Work Calendar")).clicked() && touch {
                    action = Some(ChartAction::Calendar);
                }
                let edits = doc.has_inspector_changes()
                    || doc.fim_edit.is_some()
                    || doc.view.has_title_changes()
                    || doc.view.has_board_label_changes();
                for (icon, label, enabled, next) in [
                    (
                        icons::UNDO,
                        "Undo",
                        doc.doc.can_undo() || edits,
                        ChartAction::Undo,
                    ),
                    (
                        icons::REDO,
                        "Redo",
                        doc.doc.can_redo() && !edits,
                        ChartAction::Redo,
                    ),
                ] {
                    if ui
                        .add_enabled_ui(enabled, |ui| {
                            widgets::icon_button(ui, icon, t(label), false)
                        })
                        .inner
                        .clicked()
                        && touch
                    {
                        action = Some(next);
                    }
                }
                if let Some((start, finish)) = range
                    && !self.choosing_topic
                {
                    if !compact {
                        widgets::vdivider(ui);
                        ui.label(
                            RichText::new(t("Timeline zoom")).color(Palette::of_ui(ui).text_muted),
                        );
                    }
                    let days = start.days_until(finish) + 1;
                    if width < 270.0 {
                        let glyph =
                            if thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icons::ZOOM_IN) {
                                icons::ZOOM_IN
                            } else {
                                "+"
                            };
                        crate::ui::guarded_menu_button(ui, glyph, |ui| {
                            ui.label(t("Timeline zoom"));
                            ui.horizontal(|ui| self.zoom_controls(ui, width, days, 108.0));
                        })
                        .response
                        .accessible_name(t("Timeline zoom"))
                        .on_hover_text(t("Timeline zoom"));
                    } else {
                        self.zoom_controls(ui, width, days, (width - 248.0).clamp(36.0, 108.0));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(if compact { 2.0 } else { 10.0 });
                    ui.add_enabled_ui(has_tasks && self.output.is_none(), |ui| {
                        let export = if width < 560.0
                            && thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icons::EXPORT)
                        {
                            RichText::new(icons::EXPORT).size(18.0)
                        } else if thinoda_ui::fonts::ensure_icon_symbol(
                            ui.ctx(),
                            icons::CHEVRON_DOWN,
                        ) {
                            RichText::new(format!("{}  {}", t("Export"), icons::CHEVRON_DOWN))
                        } else {
                            RichText::new(t("Export"))
                        };
                        crate::ui::guarded_menu_button(ui, export, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for extension in ["svg", "png", "pdf", "csv"] {
                                if ui.button(extension.to_uppercase()).clicked() && touch {
                                    action = Some(ChartAction::Export(extension));
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .accessible_name(t("Export"))
                        .on_hover_text(t("Export"));
                    });
                    if ui
                        .add_enabled_ui(has_tasks, |ui| show_tool(ui, icons::PRINT, t("Print")))
                        .inner
                        .clicked()
                        && touch
                    {
                        action = Some(ChartAction::Print);
                    }
                });
            },
        );
        let rect = response.response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            (1.0, Palette::of_ui(ui).border),
        );
        action
    }

    fn zoom_controls(&mut self, ui: &mut Ui, width: f32, days: i32, slider_width: f32) {
        let touch = widgets::touch_activation_allowed(ui.ctx());
        let mut zoom = self.day_width;
        ui.spacing_mut().slider_width = slider_width;
        ui.add(
            egui::Slider::new(&mut zoom, timeline::ZOOM)
                .show_value(false)
                .step_by(1.0),
        )
        .accessible_name(t("Timeline zoom"))
        .on_hover_text(t("Timeline zoom"));
        if touch && ui.is_enabled() {
            self.day_width = zoom;
        }
        let fit = timeline::fit_width(width, days);
        let fit_button = ui
            .add_enabled_ui(fit.is_some(), |ui| {
                widgets::icon_button(ui, icons::FIT, t("Fit timeline"), false)
            })
            .inner;
        if fit_button.clicked()
            && touch
            && let Some(fit) = fit
        {
            self.day_width = fit;
        }
    }

    fn choose_topic(
        &mut self,
        ui: &mut Ui,
        owner: egui::Id,
        sheet: &Sheet,
        selected: Option<TopicId>,
    ) -> Option<TopicId> {
        let mut chosen = None;
        let touch = widgets::touch_activation_allowed(ui.ctx());
        let mut topics = sheet.content_ids_ordered();
        topics.retain(|id| !sheet.scheduling.tasks.contains_key(id));
        let margin = (ui.available_width() * 0.04).clamp(8.0, 30.0) as i8;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(margin, 12))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(760.0));
                egui::ScrollArea::vertical()
                    .id_salt(owner.with("picker"))
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        if topics.is_empty() && sheet.scheduling.tasks.is_empty() {
                            ui.heading(t("No topics on this sheet"));
                            ui.label(t("Add a topic on the map before planning a task."));
                            return;
                        }
                        ui.heading(if sheet.scheduling.tasks.is_empty() {
                            t("Plan your first task")
                        } else {
                            t("Add task")
                        });
                        if ui.available_height() >= 125.0 {
                            ui.label(t("Choose a topic to set dates, progress and dependencies."));
                        }
                        if topics.len() > 8 || !self.query.is_empty() {
                            widgets::search_field(ui, &mut self.query, t("Search topics"));
                        }
                        ui.add_space(4.0);
                        let query = self.query.trim().to_lowercase();
                        let mut found = false;
                        for id in topics {
                            let Some(topic) = sheet.topic(id) else {
                                continue;
                            };
                            let title = workspace_topic_title(topic);
                            if !query.is_empty() && !title.to_lowercase().contains(&query) {
                                continue;
                            }
                            found = true;
                            let parent = topic
                                .parent
                                .filter(|&id| !sheet.is_anchor(id))
                                .and_then(|parent| sheet.topic(parent))
                                .map(workspace_topic_title);
                            ui.push_id(id, |ui| {
                                let response = workspace_label(
                                    ui,
                                    vec2(ui.available_width(), 44.0),
                                    &title,
                                    parent.as_deref(),
                                    Some(id) == selected,
                                    WorkspaceRow::Choice,
                                );
                                if response.gained_focus() {
                                    response.scroll_to_me(None);
                                }
                                if response.clicked() && touch {
                                    chosen = Some(id);
                                }
                            });
                        }
                        if !found {
                            ui.label(t("No results"));
                        }
                    });
            });
        chosen
    }
}

impl ThinodaApp {
    pub(crate) fn is_gantt_viewport(&self) -> bool {
        !crate::files::is_web()
            && self.gantt.owner.as_ref().is_some_and(|(key, sheet)| {
                self.current_viewport == egui::ViewportId::from_hash_of(("gantt", key, sheet))
            })
    }

    pub(crate) fn open_gantt(&mut self) {
        self.gantt.switch_error = None;
        self.gantt.choosing_topic = false;
        self.gantt.query.clear();
        self.gantt.root = self.doc().map(|doc| doc.doc.sheet().root);
        self.gantt.owner = self
            .doc()
            .map(|doc| (doc.key.clone(), doc.doc.active_index()));
        if self.gantt.day_width == 0.0 {
            self.gantt.day_width = 18.0;
        }
    }

    pub(crate) fn gantt_window(&mut self, ctx: &Context) {
        if let Some(receiver) = &self.gantt.output {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err(t("Export worker stopped unexpectedly").into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.gantt.output = None;
                match result.and_then(|path| {
                    crate::files::deliver(&path)?;
                    Ok(path)
                }) {
                    Ok(_) if crate::files::is_web() => self.toasts.success(t("Download started")),
                    Ok(path) => {
                        self.toasts
                            .success(format!("{} {}", t("Exported to"), path.display()))
                    }
                    Err(error) => self
                        .toasts
                        .error(format!("{}: {error}", t("Export failed"))),
                };
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let Some((key, sheet)) = self.gantt.owner.clone() else {
            return;
        };
        if !self.docs.iter().any(|doc| {
            doc.key == key
                && doc
                    .doc
                    .workbook()
                    .sheets
                    .get(sheet)
                    .is_some_and(|sheet| Some(sheet.root) == self.gantt.root)
        }) {
            let viewport = egui::ViewportId::from_hash_of(("gantt", &key, sheet));
            self.cancel_planning_viewport(viewport);
            self.return_print_viewport(viewport);
            self.gantt.owner = None;
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !ctx.embed_viewports() {
            let viewport = egui::ViewportId::from_hash_of(("gantt", &key, sheet));
            let previous_viewport = self.current_viewport;
            let previous_active = self.active;
            self.current_viewport = viewport;
            if let Some(index) = self.docs.iter().position(|doc| doc.key == key) {
                self.active = index;
            }
            ctx.show_viewport_immediate(
                viewport,
                egui::ViewportBuilder::default()
                    .with_title(format!("{} - Thinoda", t("Gantt Chart")))
                    .with_min_inner_size([280.0, 228.0])
                    .with_inner_size([1100.0, 650.0]),
                |ui, _class| {
                    let ctx = ui.ctx().clone();
                    if ctx.input(|input| input.viewport().close_requested()) {
                        self.return_planning_viewport(viewport);
                        self.return_print_viewport(viewport);
                        self.gantt.owner = None;
                        ctx.request_repaint_of(egui::ViewportId::ROOT);
                        return;
                    }
                    if ctx.input(|input| input.focused)
                        && !self.any_modal_open()
                        && let Some(doc) = self.doc_mut()
                        && doc.doc.active_index() != sheet
                    {
                        if let Err(error) = doc.switch_sheet(sheet) {
                            if self.gantt.switch_error.as_ref() != Some(&error) {
                                self.toasts.error(error.clone());
                                self.gantt.switch_error = Some(error);
                            }
                            self.toasts.show_localized(
                                &ctx,
                                self.any_modal_open(),
                                None,
                                t("Dismiss"),
                            );
                            return;
                        }
                        self.gantt.switch_error = None;
                    }
                    #[cfg(target_os = "macos")]
                    if ctx.input(|input| input.focused) {
                        self.poll_native_menus(&ctx);
                    }
                    if ctx.input(|input| input.focused)
                        && !self.any_modal_open()
                        && !ctx.text_edit_focused()
                    {
                        for (shortcut, command) in
                            self.profile_bindings(&self.settings.keymaps, self.mode, ctx.os())
                        {
                            if self.command_available(&command)
                                && ctx.input_mut(|input| input.consume_shortcut(&shortcut))
                            {
                                self.exec(&ctx, command);
                                break;
                            }
                        }
                    }
                    self.gantt_ui(ui, &key, sheet, false);
                    self.planning_dialog(&ctx);
                    self.print_dialog(&ctx);
                    self.toasts
                        .show_localized(&ctx, self.any_modal_open(), None, t("Dismiss"));
                    #[cfg(target_os = "macos")]
                    if ctx.input(|input| input.focused) {
                        self.sync_native_menus(&ctx);
                    }
                },
            );
            self.current_viewport = previous_viewport;
            self.active = previous_active.min(self.docs.len());
            return;
        }
        self.gantt_embedded(ctx, &key, sheet);
    }

    fn gantt_embedded(&mut self, ctx: &Context, key: &str, sheet: usize) {
        let mut open = true;
        let labels = crate::i18n::dialog_labels();
        let Some(source) = self
            .docs
            .iter()
            .find(|doc| doc.key == key)
            .and_then(|doc| doc.doc.workbook().sheets.get(sheet))
        else {
            return;
        };
        let title = format!("{} · {}", t("Gantt Chart"), source.title);
        let _ = thinoda_ui::Dialog::new(egui::Id::unique(("gantt", key, sheet)), &title)
            .icon(thinoda_ui::icons::GANTT)
            .labels(&labels)
            .open(&mut open)
            .enabled(!self.any_modal_open())
            .default_width(1000.0)
            .default_height(600.0)
            .min_size(vec2(240.0, 212.0))
            .scroll(false)
            .show(ctx, |ui| self.gantt_ui(ui, key, sheet, true));
        if !open {
            self.gantt.owner = None;
        }
    }

    fn gantt_ui(&mut self, ui: &mut Ui, key: &str, sheet_index: usize, embedded: bool) {
        let Some(index) = self.docs.iter().position(|doc| doc.key == key) else {
            return;
        };
        let doc = &self.docs[index];
        let revision = doc.doc.state_id();
        let blocked = self.any_modal_open();
        let result = ui
            .add_enabled_ui(!blocked, |ui| {
                self.gantt.workspace(ui, doc, sheet_index, embedded)
            })
            .inner;
        let action = match result {
            Ok(Some(action)) => action,
            Ok(None) => return,
            Err(error) => {
                self.toasts.error(error);
                return;
            }
        };
        let ctx = ui.ctx();
        match action {
            ChartAction::Change(topic, task) => {
                if let Err(error) =
                    self.apply_gantt_task(ctx, key, sheet_index, revision, topic, task)
                {
                    self.toasts.error(error);
                }
            }
            ChartAction::Export(extension) => {
                self.begin_gantt_export(ctx, key, sheet_index, extension)
            }
            ChartAction::Undo | ChartAction::Redo => {
                let doc = &mut self.docs[index];
                if let Err(error) = doc
                    .flush_inspector_edit(ctx)
                    .and_then(|()| doc.commit_canvas_drafts())
                {
                    self.toasts.error(error);
                } else if matches!(action, ChartAction::Undo) {
                    doc.doc.undo();
                } else {
                    doc.doc.redo();
                }
            }
            ChartAction::Plan(_) | ChartAction::Calendar | ChartAction::Print => {
                let doc = &mut self.docs[index];
                if let Err(error) = doc
                    .flush_inspector_edit(ctx)
                    .and_then(|()| doc.commit_canvas_drafts())
                    .and_then(|()| doc.switch_sheet(sheet_index))
                {
                    self.toasts.error(error);
                    return;
                }
                let active = self.active;
                self.active = index;
                if let ChartAction::Plan(topic) = action {
                    doc.view.select_only(topic);
                    self.gantt.choosing_topic = false;
                    self.gantt.query.clear();
                    self.exec(ctx, Cmd::TaskPlanning);
                } else if matches!(action, ChartAction::Calendar) {
                    self.exec(ctx, Cmd::WorkCalendar);
                } else {
                    self.begin_gantt_print(ctx);
                }
                self.active = active;
            }
        }
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    fn begin_gantt_export(
        &mut self,
        ctx: &Context,
        key: &str,
        sheet: usize,
        extension: &'static str,
    ) {
        let Some(doc) = self.docs.iter_mut().find(|doc| doc.key == key) else {
            return;
        };
        if let Err(error) = doc.flush_inspector_edit(ctx) {
            self.toasts.error(error);
            return;
        }
        if let Err(error) = doc.commit_canvas_drafts() {
            self.toasts.error(error);
            return;
        }
        let Some(sheet) = doc.doc.workbook().sheets.get(sheet).cloned() else {
            return;
        };
        let Some(path) = crate::files::save_target(
            Some(t("Export")),
            &[(extension, &[extension])],
            &format!("gantt.{extension}"),
            None,
            crate::files::Target::Download,
        ) else {
            return;
        };
        let repaint = ctx.clone();
        let (sender, receiver) = mpsc::channel();
        self.gantt.output = Some(receiver);
        if let Err(error) =
            thinoda_platform::system::run_background("thinoda-gantt-export", move || {
                let result = Self::gantt_bytes(&sheet, extension).and_then(|bytes| {
                    thinoda_platform::fs::atomic_write(&path, &bytes, false)
                        .map_err(|error| error.to_string())?;
                    Ok(path)
                });
                let _ = sender.send(result);
                repaint.request_repaint_of(egui::ViewportId::ROOT);
            })
        {
            self.gantt.output = None;
            self.toasts
                .error(format!("{}: {error}", t("Export failed")));
        }
    }
    fn gantt_bytes(sheet: &thinoda_core::Sheet, extension: &str) -> Result<Vec<u8>, String> {
        if extension == "csv" {
            return thinoda_io::export_gantt_csv(sheet).map_err(crate::doc::export_error);
        }
        let document = thinoda_io::render_gantt(sheet).map_err(crate::doc::export_error)?;
        match extension {
            "svg" => Ok(document.svg.into_bytes()),
            "png" => document.png(1.0).map_err(|error| error.to_string()),
            "pdf" => document.pdf().map_err(|error| error.to_string()),
            _ => Err(format!("Unsupported Gantt output: {extension}")),
        }
    }

    fn apply_gantt_task(
        &mut self,
        ctx: &Context,
        key: &str,
        sheet: usize,
        revision: u64,
        topic: TopicId,
        task: Task,
    ) -> Result<(), String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|doc| doc.key == key)
            .ok_or_else(|| t("The document changed. Try again.").to_string())?;
        doc.flush_inspector_edit(ctx)?;
        doc.commit_canvas_drafts()?;
        if doc.doc.state_id() != revision || sheet >= doc.doc.workbook().sheets.len() {
            return Err(t("The document changed. Try again.").into());
        }
        doc.doc
            .edit_book("Task planning", |book| {
                book.sheets[sheet]
                    .set_task(topic, Some(task))
                    .map_err(|error| thinoda_core::EditError::Invalid(error.to_string()))
            })
            .map_err(crate::i18n::model_error)
    }
}

fn drag_task(
    task: &Task,
    computed: ComputedTask,
    calendar: &WorkCalendar,
    days: i32,
    resize: bool,
) -> Result<Task, String> {
    let start = computed
        .start_date
        .ok_or_else(|| t("Set a start date before a due date.").to_string())?;
    let mut edited = task.clone();
    if resize {
        let finish = computed
            .finish_date
            .ok_or_else(|| t("Set a start date before a due date.").to_string())?
            .checked_add_days(days)
            .map_err(|error| error.to_string())?;
        edited.duration_days = Some(
            calendar
                .working_duration(start, finish)
                .map_err(crate::i18n::model_error)?,
        );
    } else {
        edited.start_date = Some(
            start
                .checked_add_days(days)
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(edited)
}

fn timeline_range(tasks: impl Iterator<Item = ComputedTask>) -> Option<(LocalDate, LocalDate)> {
    tasks
        .filter_map(|task| Some((task.start_date?, task.finish_date?)))
        .fold(None, |range, (start, finish)| {
            Some(match range {
                Some((first, last)) => (first.min(start), last.max(finish)),
                None => (start, finish),
            })
        })
}
