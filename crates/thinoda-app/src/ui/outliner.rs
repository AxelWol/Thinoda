//! Layout shared by the inline Outliner and the optional desktop ribbon.

use egui::{Color32, KeyboardShortcut, Rect, Stroke, Ui, vec2};
use thinoda_canvas::Action;
use thinoda_core::{Sheet, TopicId};
use thinoda_ui::{Palette, Tokens, icons, ribbon::Detail, widgets};

use super::{
    WORKSPACE_HEADING_HEIGHT, scroll_row_offset, workspace_heading, workspace_topic_title,
};
use crate::{
    app::{Cmd, ThinodaApp},
    i18n::t,
};

const ACTIONS: [(&str, Action); 9] = [
    ("Add Sibling", Action::InsertSibling),
    ("Add Child", Action::InsertChild),
    ("Edit Topic", Action::StartEdit),
    ("Move Up", Action::MoveUp),
    ("Move Down", Action::MoveDown),
    ("Indent", Action::Indent),
    ("Outdent", Action::Outdent),
    ("Delete Topic", Action::Delete),
    ("Delete Topic Only", Action::DeleteKeepChildren),
];

pub(crate) fn outliner_ribbon_height(compact: bool, collapsed: bool) -> f32 {
    WORKSPACE_HEADING_HEIGHT
        + if collapsed {
            0.0
        } else if compact {
            38.0
        } else {
            46.0
        }
}

impl ThinodaApp {
    pub(super) fn outline_tools(
        &self,
        ui: &mut Ui,
        ribbon: bool,
        shortcuts: &[(KeyboardShortcut, Action)],
    ) -> (Option<Action>, bool) {
        let collapsed = ribbon && self.settings.ribbon_collapsed;
        let short = !ribbon && ui.available_height() < 180.0;
        let compact = self.settings.compact_ribbon || short;
        let toggle = ribbon.then(|| {
            if collapsed {
                (icons::CHEVRON_RIGHT, t("Expand Ribbon"))
            } else {
                (icons::CHEVRON_DOWN, t("Collapse Ribbon"))
            }
        });
        let selected = self
            .doc()
            .and_then(|doc| doc.doc.sheet().topic(doc.view.primary()?));
        let summary = selected.map_or_else(
            || t("Select a topic to edit").to_owned(),
            |topic| format!("{}: {}", t("Selected Topic"), workspace_topic_title(topic)),
        );
        let mut action = None;
        let mut toggle_ribbon = false;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            if !short {
                toggle_ribbon =
                    workspace_heading(ui, icons::OUTLINER, t("Outliner"), &summary, toggle);
            }
            if collapsed {
                return;
            }
            let height = (outliner_ribbon_height(compact, false) - WORKSPACE_HEADING_HEIGHT)
                .min(ui.available_height().max(0.0));
            let width = ui.available_width().max(0.0);
            let palette = Palette::of_ui(ui);
            let strip = Rect::from_min_size(ui.cursor().min, vec2(width, height));
            ui.painter().rect_filled(strip, 0, palette.surface);
            ui.painter()
                .hline(strip.x_range(), strip.bottom() - 1.0, (1.0, palette.border));
            // Give up captions, not commands. Only the smallest panes need to scroll.
            let inset = if width < 400.0 { 4.0 } else { 12.0 };
            let slots = width
                - 2.0 * inset
                - 2.0 * Tokens::SPACE_XS
                - 10.0 * ui.spacing().item_spacing.x
                - 2.0 * 9.0;
            let icon_w = (slots / ACTIONS.len() as f32)
                .floor()
                .clamp(28.0, if compact { 34.0 } else { 40.0 });
            let widths = ACTIONS.map(|(label, _)| {
                let text = ui.painter().layout_no_wrap(
                    t(label).into(),
                    egui::FontId::proportional(12.0),
                    palette.text,
                );
                text.size().x.ceil() + if compact { 44.0 } else { 52.0 }
            });
            let labels = [ACTIONS.len(), 3]
                .into_iter()
                .find(|&count| {
                    widths[..count].iter().sum::<f32>() + (ACTIONS.len() - count) as f32 * icon_w
                        <= slots
                })
                .unwrap_or(0);
            let touch = widgets::touch_activation_allowed(ui.ctx());
            scroll_row_offset(ui, "outline_actions", width, height, None, |ui| {
                ui.add_space(inset);
                for (index, (label, command)) in ACTIONS.into_iter().enumerate() {
                    if index == 3 || index == 7 {
                        widgets::vdivider(ui);
                    }
                    let label = t(label);
                    let hint = shortcuts.iter().find(|(_, action)| action == &command).map(
                        |(shortcut, _)| format!("{label}  {}", ui.ctx().format_shortcut(shortcut)),
                    );
                    let cmd = Cmd::Canvas(command.clone());
                    let (detail, width) = if index < labels {
                        (Detail::Labeled, widths[index])
                    } else {
                        (Detail::Icon, icon_w)
                    };
                    let (button, activated) = ui
                        .add_enabled_ui(self.command_available(&cmd), |ui| {
                            thinoda_ui::ribbon::command_button_with_size(
                                ui,
                                crate::command_icons::command_glyph(&cmd),
                                label,
                                if compact { detail.compact() } else { detail },
                                false,
                                hint.as_deref(),
                                vec2(width, (height - 4.0).max(0.0)),
                            )
                        })
                        .inner;
                    if button.gained_focus() {
                        button.scroll_to_me(None);
                    }
                    if activated && touch {
                        button.request_focus();
                        action = Some(command);
                    }
                }
                ui.add_space(inset);
            });
        });
        (action, toggle_ribbon)
    }
}

/// Preorder is also the keyboard order. Skip an entire collapsed subtree.
pub(super) fn rows(sheet: &Sheet) -> Vec<(TopicId, usize)> {
    let mut pending: Vec<_> = sheet
        .content_top_level_ids()
        .into_iter()
        .rev()
        .map(|id| (id, 0))
        .collect();
    let mut rows = Vec::new();
    while let Some((id, depth)) = pending.pop() {
        let Some(topic) = sheet.topic(id) else {
            continue;
        };
        rows.push((id, depth));
        if !topic.collapsed {
            pending.extend(topic.children.iter().rev().map(|child| (*child, depth + 1)));
        }
    }
    rows
}

pub(super) const INDENT: f32 = 22.0;

/// A branch line ends at the last child; deeper rows keep their ancestors' lines.
pub(super) fn guides(ui: &Ui, row: Rect, following: &[bool], color: Color32) {
    if !ui.is_rect_visible(row) || following.len() < 2 {
        return;
    }
    let stroke = Stroke::new(1.0, color);
    let gap = ui.spacing().item_spacing.y * 0.5;
    for (level, continues) in following.iter().copied().enumerate().skip(1) {
        let x = row.left() + Tokens::ICON_BUTTON * 0.5 + (level - 1) as f32 * INDENT;
        if continues {
            ui.painter()
                .vline(x, row.top() - gap..=row.bottom() + gap, stroke);
        }
        if level + 1 == following.len() {
            let y = row.center().y;
            if !continues {
                ui.painter().vline(x, row.top() - gap..=y, stroke);
            }
            ui.painter().hline(x..=x + INDENT - 8.0, y, stroke);
        }
    }
}

pub(super) fn disclosure(ui: &mut Ui, collapsed: bool, title: &str) -> egui::Response {
    let response = widgets::icon_button(
        ui,
        if collapsed {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        },
        &format!("{}: {title}", t("Collapse / Expand")),
        false,
    );
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(!collapsed));
    response
}
