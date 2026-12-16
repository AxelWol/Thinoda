//! A frozen task rail and date ruler over one scrolling timeline.

use std::collections::BTreeMap;

use egui::{
    Align, Align2, FontId, Id, Layout, Painter, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};
use thinoda_core::{ComputedTask, LocalDate, Sheet, Task, Topic, TopicId, Weekday, WorkCalendar};
use thinoda_ui::Palette;

use super::{ChartAction, drag_task};
use crate::{
    i18n::{calendar_labels, t},
    ui::{WorkspaceRow, touch_numeric_value, workspace_label, workspace_topic_title},
};

pub(super) const ZOOM: std::ops::RangeInclusive<f32> = 4.0..=48.0;
const HEADER: f32 = 44.0;
const EDGE: f32 = 10.0;
const PROGRESS: f32 = 136.0;
const BAR_HEIGHT: f32 = 20.0;

fn rail_width(width: f32) -> f32 {
    if width < 700.0 {
        (width * 0.49).clamp(152.0, 240.0).min(width * 0.6)
    } else {
        (width * 0.39).clamp(324.0, 430.0)
    }
}

pub(super) fn fit_width(width: f32, days: i32) -> Option<f32> {
    // Leave room for the scrollbar even if the last row is only just clipped.
    let room = width
        - rail_width(width)
        - 2.0 * EDGE
        - egui::style::ScrollStyle::solid().allocated_width();
    let day = (room / days as f32).floor().min(*ZOOM.end());
    ZOOM.contains(&day).then_some(day)
}

pub(super) struct Timeline {
    day: f32,
    range: Option<(LocalDate, LocalDate)>,
    rail: f32,
    stacked: bool,
    row_height: f32,
}

impl Timeline {
    pub(super) fn new(day: f32, range: Option<(LocalDate, LocalDate)>, width: f32) -> Self {
        let stacked = width < if range.is_some() { 700.0 } else { 360.0 };
        let rail = if range.is_some() {
            rail_width(width)
        } else {
            (width - egui::style::ScrollStyle::solid().allocated_width()).max(0.0)
        };
        Self {
            day,
            range,
            rail,
            stacked,
            row_height: if stacked { 76.0 } else { 52.0 },
        }
    }

    pub(super) fn show(
        &self,
        ui: &mut Ui,
        owner: Id,
        revision: u64,
        selected: Option<TopicId>,
        sheet: &Sheet,
        schedule: &BTreeMap<TopicId, ComputedTask>,
    ) -> Result<Option<ChartAction>, String> {
        let span = self.range.map_or(0.0, |(first, last)| {
            (first.days_until(last) + 1) as f32 * self.day
        });
        let palette = Palette::of_ui(ui);
        if span > 100_000.0 {
            ui.colored_label(
                palette.danger,
                t("Timeline too wide. Reduce zoom or narrow the schedule."),
            );
            return Ok(None);
        }
        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, HEADER), Sense::hover());
        let divider = header.left() + self.rail;
        let axis = Rect::from_min_max(pos2(divider, header.top()), header.max);
        ui.painter().rect_filled(header, 0, palette.surface_alt);
        ui.painter().hline(
            header.x_range(),
            header.bottom(),
            (1.0, palette.control_border),
        );
        let label = |x, title| {
            ui.painter().text(
                pos2(x, header.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13.0),
                palette.text,
            );
        };
        label(header.left() + 12.0, t("Task"));
        if !self.stacked {
            label(divider - PROGRESS, t("Progress"));
        }
        let ruler = ui.painter().with_clip_rect(ui.clip_rect().intersect(axis));
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        let output = egui::ScrollArea::both()
            .id_salt(owner.with("timeline"))
            .auto_shrink(false)
            .min_scrolled_width(0.0)
            .min_scrolled_height(0.0)
            .show_viewport(ui, |body, viewport| {
                let origin = body.max_rect().min;
                let height = self.row_height * sheet.scheduling.tasks.len() as f32;
                let plot_width = if self.range.is_some() {
                    span + 2.0 * EDGE
                } else {
                    0.0
                };
                body.set_min_size(vec2(self.rail + plot_width, height));
                let visible = viewport
                    .translate(origin.to_vec2())
                    .intersect(body.clip_rect());
                let plot = Rect::from_min_max(pos2(divider, visible.top()), visible.max);
                let rail = Rect::from_min_max(
                    pos2(header.left(), visible.top()),
                    pos2(divider, visible.bottom()),
                )
                .intersect(body.clip_rect());
                let painter = body.painter().with_clip_rect(plot);
                let x = origin.x + self.rail + EDGE;
                if let Some((start, _)) = self.range {
                    self.grid(
                        &ruler,
                        &painter,
                        x,
                        start,
                        &sheet.scheduling.calendar,
                        palette,
                    );
                }
                let mut bars = BTreeMap::new();
                let mut action = None;
                let active = body.is_enabled()
                    && body.input(|input| input.focused && !input.key_pressed(egui::Key::Escape));
                for (i, (&topic, task)) in sheet.scheduling.tasks.iter().enumerate() {
                    let y = origin.y + i as f32 * self.row_height;
                    let row = Rect::from_min_size(
                        pos2(header.left(), y),
                        vec2(self.rail, self.row_height),
                    );
                    let dates = schedule[&topic];
                    let is_selected = Some(topic) == selected;
                    if visible.y_range().intersects(row.y_range()) {
                        body.painter().hline(
                            visible.x_range(),
                            row.bottom(),
                            (1.0, palette.border),
                        );
                        if is_selected && self.range.is_some() {
                            painter.rect_filled(
                                Rect::from_min_max(
                                    pos2(divider, y),
                                    pos2(plot.right(), row.bottom()),
                                ),
                                0,
                                palette.accent_soft.gamma_multiply(0.45),
                            );
                        }
                    }
                    let id = owner.with(topic);
                    let gesture = active.then(|| id.with((revision, self.day.to_bits())));
                    let mut cells = body.new_child(
                        UiBuilder::new()
                            .id_salt(id.with("cells"))
                            .max_rect(row)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    cells.set_clip_rect(rail);
                    let (progress, edit) = self.task_controls(
                        &mut cells,
                        &sheet.topics[&topic],
                        task,
                        dates,
                        gesture,
                        is_selected,
                    );
                    action = edit.or(action);
                    let (Some((first, _)), Some(start), Some(finish)) =
                        (self.range, dates.start_date, dates.finish_date)
                    else {
                        if self.range.is_some()
                            && dates.start_date.is_some()
                            && visible.y_range().intersects(row.y_range())
                        {
                            painter.text(
                                pos2(divider + EDGE, row.center().y),
                                Align2::LEFT_CENTER,
                                t("Unscheduled"),
                                FontId::proportional(12.0),
                                palette.text_muted,
                            );
                        }
                        continue;
                    };
                    let left = x + first.days_until(start) as f32 * self.day;
                    let length = (start.days_until(finish) + 1) as f32 * self.day;
                    let bar = Rect::from_min_size(
                        pos2(left, row.center().y - BAR_HEIGHT * 0.5),
                        vec2(length, BAR_HEIGHT),
                    );
                    let mut track =
                        body.new_child(UiBuilder::new().id_salt(id.with("bar")).max_rect(bar));
                    track.set_clip_rect(plot);
                    let (preview, change) = self.drag(
                        &mut track,
                        bar,
                        gesture,
                        task,
                        dates,
                        &sheet.scheduling.calendar,
                    )?;
                    if let Some(edited) = change {
                        action = Some(ChartAction::Change(topic, edited));
                    }
                    bars.insert(topic, (preview, progress));
                }
                for dependency in &sheet.scheduling.dependencies {
                    if let (Some(&(from, _)), Some(&(to, _))) = (
                        bars.get(&dependency.predecessor),
                        bars.get(&dependency.successor),
                    ) {
                        connector(&painter, from, to, palette);
                    }
                }
                for (bar, progress) in bars.into_values().filter(|(bar, _)| plot.intersects(*bar)) {
                    paint_bar(&painter, bar, progress, palette);
                }
                Ok(action)
            });
        if self.range.is_some() {
            ui.painter().vline(
                divider,
                header.top()..=output.inner_rect.bottom(),
                (1.0, palette.border),
            );
        }
        output.inner
    }

    fn task_controls(
        &self,
        ui: &mut Ui,
        topic: &Topic,
        task: &Task,
        dates: ComputedTask,
        gesture: Option<Id>,
        selected: bool,
    ) -> (f32, Option<ChartAction>) {
        let row = ui.max_rect();
        let title = workspace_topic_title(topic);
        let date_line = match (dates.start_date, dates.finish_date) {
            (Some(first), Some(last)) if first == last => first.to_string(),
            (Some(first), Some(last)) => format!("{first} – {last}"),
            (Some(first), None) => format!("{}: {first}", t("Start date")),
            (None, Some(last)) => format!("{}: {last}", t("Due date")),
            (None, None) => t("Unscheduled").to_owned(),
        };
        let label_width = self.rail - if self.stacked { 8.0 } else { PROGRESS + 8.0 };
        ui.add_space(3.0);
        let name = workspace_label(
            ui,
            vec2(label_width.max(1.0), 44.0),
            &title,
            Some(&date_line),
            selected,
            WorkspaceRow::Item,
        );
        let slider_rect = if self.stacked {
            Rect::from_min_size(
                row.left_bottom() + vec2(8.0, -30.0),
                vec2((self.rail - 16.0).max(1.0), 28.0),
            )
        } else {
            Rect::from_min_size(
                pos2(row.right() - PROGRESS, row.center().y - 14.0),
                vec2(PROGRESS - 8.0, 28.0),
            )
        };
        let mut progress_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("progress")
                .max_rect(slider_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        progress_ui.spacing_mut().slider_width = (slider_rect.width() - 56.0).max(1.0);
        progress_ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        progress_ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        let mut progress = f32::from(task.progress_percent);
        let (slider, commit) = touch_numeric_value(
            &mut progress_ui,
            &mut progress,
            "percent",
            gesture,
            |ui, value| {
                ui.add(egui::Slider::new(value, 0.0..=100.0).integer().suffix("%"))
                    .accessible_name(format!("{}: {title}", t("Progress")))
            },
        );
        if name.gained_focus() || slider.gained_focus() {
            ui.scroll_to_rect(row, None);
        }
        let action = if commit && progress.round() as u8 != task.progress_percent {
            let mut edited = task.clone();
            edited.progress_percent = progress.round() as u8;
            Some(ChartAction::Change(topic.id, edited))
        } else if name.clicked() && thinoda_ui::widgets::touch_activation_allowed(ui.ctx()) {
            Some(ChartAction::Plan(topic.id))
        } else {
            None
        };
        (progress, action)
    }

    fn drag(
        &self,
        ui: &mut Ui,
        bar: Rect,
        gesture: Option<Id>,
        task: &Task,
        dates: ComputedTask,
        calendar: &WorkCalendar,
    ) -> Result<(Rect, Option<Task>), String> {
        // Even a one-day bar at minimum zoom needs a move target as well as an end grip.
        let split = bar.right() - (bar.width() * 0.4).min(8.0);
        let mut preview = bar;
        let mut change = None;
        for (resize, left, right, salt) in [
            (false, bar.left() - 3.0, split, "move"),
            (true, split, bar.right() + 4.0, "resize"),
        ] {
            let area =
                Rect::from_min_max(pos2(left, bar.top() - 4.0), pos2(right, bar.bottom() + 4.0));
            let mut days = 0.0;
            let (_, commit) = touch_numeric_value(ui, &mut days, salt, gesture, |ui, value| {
                let mut response = ui.interact(area, ui.scope_id().with(salt), Sense::drag());
                if response.dragged() {
                    *value += response.drag_delta().x / self.day;
                    response.mark_changed();
                }
                response
                    .on_hover_cursor(if resize {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::Grab
                    })
                    .on_hover_text(t(if resize { "Due date" } else { "Start date" }))
            });
            let shift = days.round() * self.day;
            if resize {
                preview.max.x = (preview.max.x + shift).max(preview.min.x + self.day);
            } else {
                preview = preview.translate(vec2(shift, 0.0));
            }
            if commit && shift != 0.0 {
                change = Some(drag_task(
                    task,
                    dates,
                    calendar,
                    days.round() as i32,
                    resize,
                )?);
            }
        }
        Ok((preview, change))
    }

    fn grid(
        &self,
        ruler: &Painter,
        plot: &Painter,
        x: f32,
        start: LocalDate,
        calendar: &WorkCalendar,
        palette: Palette,
    ) {
        let axis = ruler.clip_rect();
        let visible = plot.clip_rect();
        let months = calendar_labels().months;
        let first = ((visible.left() - x) / self.day).floor().max(0.0) as i32;
        let last = (((visible.right() - x) / self.day).ceil() as i32)
            .min(start.days_until(LocalDate::MAX) + 1);
        let mut month_x = None;
        // Limit calendar work to the visible dates, not a potentially multi-year range.
        for offset in first..last {
            let Ok(date) = start.checked_add_days(offset) else {
                break;
            };
            let left = x + offset as f32 * self.day;
            let center = left + self.day * 0.5;
            let week = date.weekday() == Weekday::Monday;
            let working = calendar.is_working_day(date);
            if !working {
                plot.rect_filled(
                    Rect::from_min_max(
                        pos2(left, visible.top()),
                        pos2(left + self.day, visible.bottom()),
                    ),
                    0,
                    palette.surface_alt,
                );
            }
            if week || self.day >= 18.0 {
                plot.vline(
                    left,
                    visible.y_range(),
                    (
                        1.0,
                        if week {
                            palette.control_border
                        } else {
                            palette.border
                        },
                    ),
                );
            }
            if (self.day >= 18.0 || week)
                && center >= axis.left() + 7.0
                && center <= axis.right() - 7.0
            {
                ruler.text(
                    pos2(center, axis.bottom() - 11.0),
                    Align2::CENTER_CENTER,
                    date.day().to_string(),
                    FontId::proportional(11.0),
                    if working {
                        palette.text
                    } else {
                        palette.text_muted
                    },
                );
            }
            let month_left = *month_x.get_or_insert(left.max(axis.left()));
            if offset + 1 == last
                || date
                    .checked_add_days(1)
                    .is_ok_and(|next| next.month() != date.month())
            {
                let right = (left + self.day).min(axis.right());
                let name = format!("{} {}", months[date.month() as usize - 1], date.year());
                let font = FontId::proportional(13.0);
                let mut month = ruler.layout_no_wrap(name, font.clone(), palette.text);
                if month.size().x + 8.0 > right - month_left {
                    month = ruler.layout_no_wrap(
                        format!("{:04}-{:02}", date.year(), date.month()),
                        font,
                        palette.text,
                    );
                }
                if month.size().x + 8.0 <= right - month_left {
                    ruler.galley(
                        pos2(month_left + 4.0, axis.top() + 4.0),
                        month,
                        palette.text,
                    );
                }
                ruler.vline(right, axis.y_range(), (1.0, palette.border));
                month_x = None;
            }
        }
    }
}

fn paint_bar(painter: &Painter, bar: Rect, progress: f32, palette: Palette) {
    painter.rect_filled(bar, 4, palette.surface);
    painter.rect_filled(bar, 4, palette.accent_soft);
    let completed = bar.left() + bar.width() * progress / 100.0;
    if progress > 0.0 {
        let mut done = bar;
        done.max.x = completed;
        painter.rect_filled(done, 4, palette.accent);
    }
    painter.rect_stroke(bar, 4, (1.0, palette.selection_edge()), StrokeKind::Inside);
    if bar.width() >= 14.0 {
        let grip = bar.right() - 4.0;
        let color = if grip <= completed {
            palette.accent_text
        } else {
            palette.text_muted
        };
        painter.vline(grip, bar.top() + 5.0..=bar.bottom() - 5.0, (1.5, color));
    }
}

fn connector(painter: &Painter, from: Rect, to: Rect, palette: Palette) {
    let start = from.right_center();
    let end = to.left_center();
    if !Rect::from_two_pos(start, end)
        .expand(8.0)
        .intersects(painter.clip_rect())
    {
        return;
    }
    let stroke = Stroke::new(1.2, palette.text_muted);
    let mid = (start.x + end.x) * 0.5;
    let points = if end.x >= start.x + 16.0 {
        vec![start, pos2(mid, start.y), pos2(mid, end.y), end]
    } else {
        let y = start.y + (end.y - start.y).signum() * 17.0;
        vec![
            start,
            pos2(start.x + 7.0, start.y),
            pos2(start.x + 7.0, y),
            pos2(end.x - 7.0, y),
            pos2(end.x - 7.0, end.y),
            end,
        ]
    };
    painter.add(egui::Shape::line(points, stroke));
    for dy in [-3.0, 3.0] {
        painter.line_segment([end + vec2(-4.0, dy), end], stroke);
    }
}
