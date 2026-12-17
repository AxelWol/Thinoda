//! Explicit, cancel-safe notes equation editor and offline vector preview.

use egui::{Align2, FontId, Id, Response, Ui};
use thinoda_core::equations::{self as math, Primitive};

use crate::i18n::t;

pub(crate) const TITLE: &str = "Equation preview in notes";
pub(crate) const SCOPE: &str = "Notes equations render in visual exports for visible topics. XMind preserves source; CSV/OPML require note-format-loss consent. Map Shot and unsupported formats remain blocked.";
pub(crate) const HELP: &str = "512 bytes maximum. Use groups, \\frac{a}{b}, ^{...} and _{...}. Limited syntax, not general LaTeX or chemistry.";
pub(crate) const PLAIN_ERROR: &str =
    "Format this nonempty plain note as Markdown explicitly before adding an equation.";

#[derive(Clone, Debug)]
struct Draft {
    owner: Id,
    frame: u64,
    source: String,
    enlarged: bool,
    confirm_discard: bool,
    error: Option<&'static str>,
}

pub(crate) fn enlarged_active(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<Draft>(Id::unique("notes-equation-draft"))
            .is_some_and(|draft| {
                draft.enlarged && ctx.cumulative_frame_nr() <= draft.frame.saturating_add(1)
            })
    })
}

pub(crate) fn editing_active(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<Draft>(Id::unique("notes-equation-draft"))
            .is_some_and(|draft| ctx.cumulative_frame_nr() <= draft.frame.saturating_add(1))
    })
}

impl Draft {
    fn belongs_to(&self, owner: Id, frame: u64) -> bool {
        self.owner == owner && frame <= self.frame.saturating_add(1)
    }
}

fn layout(source: &str, ui: &Ui) -> Result<math::Layout, &'static str> {
    math::layout(source, 22.0, |character, size| {
        ui.fonts_mut(|fonts| {
            let font = FontId::proportional(size);
            (fonts.glyph_width(&font, character), fonts.row_height(&font))
        })
    })
}

fn paint(ui: &mut Ui, source: &str, layout: &math::Layout) {
    egui::ScrollArea::horizontal()
        .max_height(240.0)
        .show(ui, |ui| {
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(layout.width + 12.0, layout.height + 12.0),
                egui::Sense::hover(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Label, ui.is_enabled(), source)
            });
            let origin = rect.min + egui::vec2(6.0, 6.0);
            let color = ui.visuals().text_color();
            for primitive in &layout.primitives {
                match primitive {
                    Primitive::Glyph {
                        character,
                        x,
                        y,
                        size,
                    } => {
                        ui.painter().text(
                            origin + egui::vec2(*x, *y),
                            Align2::LEFT_TOP,
                            character,
                            FontId::proportional(*size),
                            color,
                        );
                    }
                    Primitive::Rule { x, y, width } => {
                        let start = origin + egui::vec2(*x, *y);
                        ui.painter().line_segment(
                            [start, start + egui::vec2(*width, 0.0)],
                            egui::Stroke::new(1.0, color),
                        );
                    }
                }
            }
        });
}

/// Returns a complete replacement note only on an explicit successful action.
/// The caller commits it through the same conflict-checked notes edit as typing.
pub(crate) fn tools(
    ui: &mut Ui,
    response: &Response,
    source: &str,
    markdown: bool,
    revision: u64,
) -> Option<String> {
    // One active draft across documents/topics; source/format/revision changes or
    // leaving the inspector invalidates it, including undo followed by redo.
    let id = Id::unique("notes-equation-draft");
    let owner = response.id.with((source, markdown, revision));
    let frame = ui.ctx().cumulative_frame_nr();
    let request_id = id.with("open-request");
    let source_owner = response.id.with((source, markdown));
    let open_requested = crate::notes::editor_open_requested(ui, request_id, source_owner, frame);
    let mut draft = ui.data_mut(|data| {
        let draft = data
            .get_temp::<Draft>(id)
            .filter(|draft| draft.belongs_to(owner, frame));
        data.remove::<Draft>(id);
        draft
    });
    let allowed = ui.is_enabled() && thinoda_ui::widgets::touch_activation_allowed(ui.ctx());
    ui.separator();
    ui.strong(t(TITLE));
    ui.small(t(SCOPE));
    let block = if markdown {
        math::split_note(source)
    } else {
        Ok(None)
    };
    if let Err(error) = &block {
        ui.colored_label(ui.visuals().error_fg_color, t(error));
    }
    let original = block
        .ok()
        .flatten()
        .map_or("\\frac{a}{b}+x^{2}", |(_, math)| math);
    if draft.is_none() {
        if let Ok(Some((_, source))) = block {
            match layout(source, ui) {
                Ok(layout) => paint(ui, source, &layout),
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, t(error));
                }
            }
        }
        let can_edit = block.is_ok() && (markdown || source.is_empty());
        if ui
            .add_enabled(can_edit, egui::Button::new(t("Edit notes equation")))
            .clicked()
            && allowed
        {
            // Clicking here can blur/commit the ordinary Notes buffer later in
            // this frame. Start the scratch draft on the next frame, with that
            // commit's revision, rather than immediately invalidating it.
            ui.data_mut(|data| data.insert_temp(request_id, (source_owner, frame)));
            ui.ctx().request_repaint();
        }
        if open_requested && can_edit && allowed {
            // A new edit session must not reuse a canceled TextEdit undo buffer.
            egui::text_edit::TextEditState::default().store(ui.ctx(), id.with(owner));
            ui.memory_mut(|memory| memory.request_focus(id.with(owner)));
            draft = Some(Draft {
                owner,
                frame,
                source: original.to_owned(),
                enlarged: false,
                confirm_discard: false,
                error: None,
            });
        }
        if !markdown && !source.is_empty() {
            ui.small(t(PLAIN_ERROR));
        }
    }
    let mut replacement = None;
    if let Some(mut pending) = draft {
        let enlarged = pending.enlarged;
        // Consume before TextEdit/canvas handling: cancellation must not also
        // clear the selected topic or escape the surrounding view.
        let escape = allowed
            && !pending.confirm_discard
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut apply = false;
        let mut remove = false;
        let mut cancel = false;
        let existing = block.is_ok_and(|value| value.is_some());
        let mut content = |ui: &mut Ui| {
            if enlarged {
                ui.small(t("Apply to keep edits. Cancel discards them. Unapplied dialog edits are not saved or recovered."));
                ui.small(t("Changing the selection, tab or document revision closes enlarged editors without applying their edits. Apply before editing elsewhere."));
            }
            if !enlarged && ui.button(t("Enlarge equation editor")).clicked() && allowed {
                pending.enlarged = true;
            }
            ui.small(t(HELP));
            let label = ui.strong(t("Equation source"));
            let response = ui.add(
                egui::TextEdit::multiline(&mut pending.source)
                    .id(id.with(owner))
                    .desired_rows(if enlarged { 10 } else { 3 })
                    .desired_width(ui.available_width())
                    .code_editor(),
            );
            if response.labelled_by(label.id).changed() {
                pending.error = None;
            }
            let preview = layout(&pending.source, ui);
            match &preview {
                Ok(layout) => paint(ui, &pending.source, layout),
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, t(error));
                }
            }
            if let Some(error) = pending.error {
                ui.colored_label(ui.visuals().error_fg_color, t(error));
            }
            if enlarged {
                crate::ui::reveal_changed_focus(ui);
            }
            preview.is_ok()
        };
        let mut actions = |ui: &mut Ui, valid| {
            apply = ui
                .add_enabled(
                    valid,
                    thinoda_ui::widgets::primary(ui, t("Apply notes equation")),
                )
                .clicked()
                && allowed;
            cancel = thinoda_ui::widgets::secondary_button(ui, t("Cancel equation edit")).clicked()
                && allowed;
            remove = existing
                && thinoda_ui::widgets::danger_button(ui, t("Remove notes equation")).clicked()
                && allowed;
        };
        let dismiss = if enlarged {
            let labels = crate::i18n::dialog_labels();
            let captions = [
                t("Apply notes equation"),
                t("Cancel equation edit"),
                t("Remove notes equation"),
            ];
            let result = thinoda_ui::Dialog::new(id.with("dialog"), t("Equation editor"))
                .icon(thinoda_ui::icons::EDIT)
                .labels(&labels)
                .enabled(ui.is_enabled() && !pending.confirm_discard)
                .default_width(720.0)
                .default_height(480.0)
                .min_size(egui::vec2(280.0, 160.0))
                .show_with_footer(
                    ui.ctx(),
                    &captions[..if existing { 3 } else { 2 }],
                    content,
                    actions,
                );
            crate::ui::dismiss_draft(
                ui.ctx(),
                t("Equation editor"),
                &mut pending.confirm_discard,
                escape || result.close_requested,
                || pending.source != original,
            )
        } else {
            let valid = content(ui);
            ui.horizontal_wrapped(|ui| actions(ui, valid));
            escape
        };
        if (apply || remove) && !dismiss && !cancel {
            match math::replace_note(source, apply.then_some(pending.source.as_str())) {
                Ok(note) => replacement = Some(note),
                Err(error) => pending.error = Some(error),
            }
        }
        if replacement.is_none() && !dismiss && !cancel {
            pending.frame = frame;
            ui.data_mut(|data| data.insert_temp(id, pending));
        }
    }
    replacement
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equation_messages_exist_in_every_translation_catalog() {
        for language in crate::i18n::Lang::ALL {
            for key in [
                TITLE,
                SCOPE,
                HELP,
                PLAIN_ERROR,
                "Edit notes equation",
                "Equation source",
                "Apply notes equation",
                "Remove notes equation",
                "Cancel equation edit",
                math::SYNTAX_ERROR,
                math::LIMIT_ERROR,
                math::BLOCK_ERROR,
                math::EXPORT_ERROR,
            ] {
                if language != crate::i18n::Lang::En {
                    assert_ne!(crate::i18n::t_in(language, key), key, "{language:?}: {key}");
                }
            }
        }
    }

    #[test]
    fn equation_draft_requires_exact_owner_revision_and_frame_continuity() {
        let owner = Id::unique(("document-a", "topic-a", "source", false, 1));
        let draft = Draft {
            owner,
            frame: 10,
            source: "x".into(),
            enlarged: false,
            confirm_discard: false,
            error: None,
        };
        assert!(draft.belongs_to(owner, 11));
        assert!(!draft.belongs_to(owner, 12));
        for owner in [
            Id::unique(("document-b", "topic-a", "source", false, 1)),
            Id::unique(("document-a", "topic-b", "source", false, 1)),
            Id::unique(("document-a", "topic-a", "changed", false, 1)),
            Id::unique(("document-a", "topic-a", "source", true, 1)),
            Id::unique(("document-a", "topic-a", "source", false, 2)),
        ] {
            assert!(!draft.belongs_to(owner, 11));
        }
    }
}
