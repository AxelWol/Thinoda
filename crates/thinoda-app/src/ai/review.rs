use super::*;

/// Request ownership survives transport completion, but never enters saved files.
pub struct AiTarget {
    pub command: AiCommand,
    pub doc_key: Option<String>,
    pub topic: Option<TopicId>,
    pub(crate) source: Option<(usize, TopicId, u64)>,
    pub(crate) viewport: egui::ViewportId,
    pub(super) config: AiConfig,
    /// Frozen board/object proposal request (issue #180); `None` for outline commands.
    pub(crate) board: Option<std::sync::Arc<board::BoardRequest>>,
    /// The answer is only shown (empty selection, FIM sheet); it is never applied.
    pub(crate) display_only: bool,
    /// Some items were left out of the bounded context sent to the model.
    pub(crate) context_truncated: bool,
}

pub struct AiReview {
    pub target: AiTarget,
    pub result: AiResult,
    /// Validated proposal for board targets and the per-change review choices.
    pub(crate) proposal: Option<thinoda_ai::Proposal>,
    pub(crate) accepted: Vec<bool>,
}

/// Toggles one proposed change; new items and the changes that use them are
/// accepted or rejected together so the applied subset stays well-formed.
pub(crate) fn set_accepted(
    proposal: &thinoda_ai::Proposal,
    accepted: &mut [bool],
    index: usize,
    on: bool,
) {
    accepted[index] = on;
    if on {
        for (j, item) in accepted[..index].iter_mut().enumerate() {
            if !*item && board::dependents(proposal, j).contains(&index) {
                *item = true;
            }
        }
    } else {
        for j in board::dependents(proposal, index) {
            accepted[j] = false;
        }
    }
}

fn outline_text(nodes: &[thinoda_ai::OutlineNode], depth: usize, text: &mut String) {
    use std::fmt::Write;
    for node in nodes {
        let _ = writeln!(text, "{}- {}", "  ".repeat(depth), node.title);
        outline_text(&node.children, depth + 1, text);
    }
}

impl ThinodaApp {
    pub(super) fn validate_ai_target(&self, target: &AiTarget) -> Result<(), &'static str> {
        if !self.ai_available() {
            return Err(t("AI provider is not ready. Check AI settings."));
        }
        let current = config(&self.settings.ai);
        if current.provider != target.config.provider
            || current.base_url != target.config.base_url
            || current.model != target.config.model
            || current.api_key != target.config.api_key
            || current.temperature != target.config.temperature
        {
            return Err(t("AI settings changed. Try again."));
        }
        if target.command == AiCommand::GenerateMap || target.display_only {
            return Ok(());
        }
        let Some(doc) = self
            .docs
            .iter()
            .find(|doc| Some(&doc.key) == target.doc_key.as_ref())
        else {
            return Err(t("The topic no longer exists"));
        };
        if target.source
            != Some((
                doc.doc.active_index(),
                doc.doc.sheet().root,
                doc.doc.state_id(),
            ))
            || doc.inspector_edit.is_some()
            || doc.view.editing_topic().is_some()
            || doc.view.editing_board_object().is_some()
        {
            if target.board.as_ref().is_some_and(|req| req.new_sheet)
                && doc.inspector_edit.is_none()
                && doc.view.editing_topic().is_none()
                && doc.view.editing_board_object().is_none()
            {
                return Ok(());
            }
            return Err(t("The document changed. Try again."));
        }
        if let Some(req) = &target.board {
            if !req.new_sheet && !board::handles_exist(doc.doc.sheet(), req) {
                return Err(t("The selected item no longer exists"));
            }
            return Ok(());
        }
        if target.topic.is_none_or(|topic| {
            doc.doc.sheet().is_anchor(topic) || doc.doc.sheet().topic(topic).is_none()
        }) {
            return Err(t("The topic no longer exists"));
        }
        Ok(())
    }

    /// Review is nonmodal: map edits remain possible and invalidate Apply.
    pub(crate) fn ai_review_window(&mut self, ctx: &Context) {
        if self
            .ai
            .review
            .as_ref()
            .is_none_or(|review| review.target.viewport != self.current_viewport)
        {
            return;
        }
        let mut review = self.ai.review.take().unwrap();
        let validation = self.validate_ai_target(&review.target);
        let lines = match (&review.target.board, &review.proposal) {
            (Some(request), Some(proposal)) => self
                .docs
                .iter()
                .find(|doc| Some(&doc.key) == review.target.doc_key.as_ref())
                .map(|doc| board::describe(doc.doc.sheet(), request, proposal)),
            _ => None,
        };
        let mut open = true;
        let mut apply = false;
        let mut discard = false;
        let allowed = widgets::touch_activation_allowed(ctx);
        let labels = crate::i18n::dialog_labels();
        let display_only = review.target.display_only;
        let actions = if display_only {
            &[t("Close")][..]
        } else {
            &[t("Apply AI Result"), t("Discard AI Result")][..]
        };
        let _ = thinoda_ui::Dialog::new(
            egui::Id::unique("thinoda_ai_response"),
            t("Review AI Result"),
        )
        .icon(thinoda_ui::icons::AI)
        .labels(&labels)
        .open(&mut open)
        .default_width(564.0)
        .default_height(460.0)
        .show_with_footer(
            ctx,
            actions,
            |ui| {
                ui.heading(t(review.target.command.label()));
                if let Some(doc) = self
                    .docs
                    .iter()
                    .find(|doc| Some(&doc.key) == review.target.doc_key.as_ref())
                    && let Some(topic) =
                        review.target.topic.and_then(|id| doc.doc.sheet().topic(id))
                {
                    ui.strong(&topic.title);
                }
                if review.target.display_only {
                    widgets::caption(ui, t("This answer is shown only and is not applied."));
                } else {
                    widgets::caption(ui, t("Nothing changes until you apply this result."));
                }
                if review.target.context_truncated {
                    widgets::caption(ui, t("Some items were left out of the AI context."));
                }
                widgets::caption(ui, format!("{}: {}", t("Model"), review.result.model));
                if review.result.kind == OutputKind::Map {
                    ui.label(t("This result creates a new map."));
                }
                if review.result.kind == OutputKind::Sheet
                    || review.target.board.as_ref().is_some_and(|r| r.new_sheet)
                {
                    ui.label(t("Apply creates a new sheet. The source stays unchanged."));
                }
                if let Err(error) = validation
                    && !review.target.display_only
                {
                    ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
                }
                ui.separator();
                if let (Some(lines), Some(proposal)) = (&lines, &review.proposal) {
                    if !proposal.summary.trim().is_empty() {
                        widgets::caption(ui, &proposal.summary);
                    }
                    widgets::caption(ui, t("Choose the changes to apply."));
                    let mut toggled = None;
                    for (i, line) in lines.iter().enumerate() {
                        let mut on = review.accepted[i];
                        if ui.checkbox(&mut on, line.as_str()).changed() && allowed {
                            toggled = Some((i, on));
                        }
                    }
                    if let Some((i, on)) = toggled {
                        set_accepted(proposal, &mut review.accepted, i, on);
                    }
                    crate::ui::reveal_changed_focus(ui);
                    return validation.is_ok() && review.accepted.iter().any(|a| *a);
                }
                let text = match &review.result.output {
                    AiOutput::Text(text) => text.clone(),
                    AiOutput::Outline(outline) => {
                        let mut text = outline.title.clone().unwrap_or_default();
                        text.push('\n');
                        outline_text(&outline.items, 0, &mut text);
                        text
                    }
                };
                ui.add(egui::TextEdit::multiline(&mut text.as_str()).desired_width(f32::INFINITY));
                validation.is_ok() && review.proposal.is_none()
            },
            |ui, ready| {
                if display_only {
                    discard = widgets::secondary_button(ui, t("Close")).clicked() && allowed;
                } else {
                    apply = ui
                        .add_enabled(ready, widgets::primary(ui, t("Apply AI Result")))
                        .clicked()
                        && allowed;
                    discard =
                        widgets::secondary_button(ui, t("Discard AI Result")).clicked() && allowed;
                }
            },
        );
        if apply && open && !discard && !review.target.display_only {
            let result = if review.target.board.is_some() {
                self.apply_board_ai(&review).map(|_| ())
            } else {
                self.apply_ai(&review.target, &review.result)
            };
            if let Err(error) = result {
                self.toasts.error(error);
                self.ai.review = Some(review);
            }
        } else if !discard && (open || !allowed) {
            self.ai.review = Some(review);
        }
    }

    pub(super) fn ai_stream_window(&mut self, ctx: &Context) {
        let Some(pending) = &self.ai.pending else {
            return;
        };
        if pending.target.viewport != self.current_viewport {
            return;
        }
        let mut open = true;
        let mut cancel = false;
        let allowed = widgets::touch_activation_allowed(ctx);
        let labels = crate::i18n::dialog_labels();
        let _ = thinoda_ui::Dialog::new(
            egui::Id::unique("thinoda_ai_response"),
            t("AI is still working…"),
        )
        .icon(thinoda_ui::icons::AI)
        .labels(&labels)
        .open(&mut open)
        .default_width(520.0)
        .default_height(360.0)
        // The stream can grow between press and release. Keep Cancel in place.
        .fit_content_height(false)
        .show_with_footer(
            ctx,
            &[t("Cancel AI Request")],
            |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.strong(t(pending.target.command.label()));
                    ui.label(format!("{:.0}s", pending.started.elapsed().as_secs_f32()));
                });
                widgets::caption(ui, t("Nothing changes until you apply this result."));
                ui.add(egui::Label::new(&pending.preview).selectable(true).wrap());
            },
            |ui, ()| {
                cancel = widgets::secondary_button(ui, t("Cancel AI Request")).clicked() && allowed;
            },
        );
        if cancel || (!open && allowed) {
            self.cancel_ai();
        }
    }

    pub(crate) fn return_ai_viewport(&mut self, viewport: egui::ViewportId) {
        self.return_ai_chat_viewport(viewport);
        self.return_prompt_editor_viewport(viewport);
        self.return_semantic_viewport(viewport);
        if let Some((target, _)) = &mut self.ai.prompted_target
            && target.viewport == viewport
        {
            target.viewport = egui::ViewportId::ROOT;
        }
        if self.ai.prompt_viewport == Some(viewport) {
            self.ai.prompt_viewport = Some(egui::ViewportId::ROOT);
        }
        if let Some(pending) = &mut self.ai.pending
            && pending.target.viewport == viewport
        {
            pending.target.viewport = egui::ViewportId::ROOT;
        }
        if let Some(review) = &mut self.ai.review
            && review.target.viewport == viewport
        {
            review.target.viewport = egui::ViewportId::ROOT;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn result(app: &ThinodaApp) -> AiReview {
        let doc = app.doc().unwrap();
        let root = doc.doc.sheet().root;
        AiReview {
            target: AiTarget {
                command: AiCommand::Explain,
                doc_key: Some(doc.key.clone()),
                topic: Some(root),
                source: Some((doc.doc.active_index(), root, doc.doc.state_id())),
                viewport: egui::ViewportId::ROOT,
                config: config(&app.settings.ai),
                board: None,
                display_only: false,
                context_truncated: false,
            },
            result: AiResult {
                kind: OutputKind::Note,
                output: AiOutput::Text("Reviewed explanation\n".repeat(200)),
                model: "local-test".into(),
            },
            proposal: None,
            accepted: Vec::new(),
        }
    }

    #[test]
    fn display_only_answers_offer_close_and_are_never_applied() {
        let mut app = ThinodaApp::headless();
        let before = app.doc().unwrap().doc.workbook().clone();
        let mut review = result(&app);
        review.target.topic = None;
        review.target.display_only = true;
        review.target.context_truncated = true;
        assert!(app.apply_ai(&review.target, &review.result).is_err());
        app.ai.review = Some(review);
        let mut h = Harness::builder()
            .with_size(egui::vec2(480.0, 420.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        h.ctx
            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        h.run_steps(3);
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, "Apply AI Result")
                .is_none()
        );
        h.get_by_label("This answer is shown only and is not applied.");
        h.get_by_label("Some items were left out of the AI context.");
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Close")
            .click();
        h.run_steps(2);
        assert!(h.state().ai.review.is_none());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn generated_diagram_applies_to_a_new_sheet_as_one_undo_step() {
        let mut app = ThinodaApp::headless();
        app.start_ai(AiCommand::GenerateDiagram);
        let (target, _) = app.ai.prompted_target.take().unwrap();
        assert!(app.ai.prompt.is_some());
        let request = target.board.clone().unwrap();
        assert!(request.new_sheet);
        let reply = r#"{"version":1,"ops":[
            {"op":"add_shape","id":"n1","shape":"process","label":"Start"},
            {"op":"add_shape","id":"n2","shape":"process","label":"End"},
            {"op":"add_connector","id":"n3","from":"n1","to":"n2"}]}"#;
        let proposal = thinoda_ai::proposal::parse_proposal(reply, &request.policy).unwrap();
        let before = app.doc().unwrap().doc.workbook().clone();
        let mut review = AiReview {
            target,
            result: AiResult {
                kind: OutputKind::Proposal,
                output: AiOutput::Text(reply.into()),
                model: "local-test".into(),
            },
            accepted: vec![true; proposal.ops.len()],
            proposal: Some(proposal),
        };
        let proposal = review.proposal.clone().unwrap();
        set_accepted(&proposal, &mut review.accepted, 0, false);
        assert_eq!(review.accepted, [false, true, false]);
        set_accepted(&proposal, &mut review.accepted, 1, false);
        assert_eq!(
            app.apply_board_ai(&review).unwrap_err(),
            t("Select at least one change.")
        );
        review.accepted = vec![true; 3];
        assert_eq!(app.apply_board_ai(&review).unwrap(), 3);
        let doc = app.doc_mut().unwrap();
        assert_eq!(doc.doc.workbook().sheets.len(), before.sheets.len() + 1);
        assert_eq!(doc.doc.sheet().canvas.objects.len(), 3);
        assert!(doc.doc.undo());
        assert_eq!(doc.doc.workbook(), &before);
    }
    #[test]
    fn ai_review_rejects_an_active_board_label_draft() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .add_canvas_object(thinoda_core::CanvasObject::shape(
                thinoda_core::ShapeKind::Rectangle,
                thinoda_core::Rect::from_center_size(
                    thinoda_core::Vec2::ZERO,
                    thinoda_core::Vec2::new(120.0, 80.0),
                ),
            ))
            .unwrap();
        let review = result(&app);
        let doc = app.doc_mut().unwrap();
        assert!(doc.view.begin_board_label(&doc.doc, id));

        assert!(app.validate_ai_target(&review.target).is_err());
        assert!(app.apply_ai(&review.target, &review.result).is_err());
        assert_eq!(app.doc().unwrap().view.editing_board_object(), Some(id));
    }

    #[test]
    fn ai_review_requires_apply_and_keeps_small_window_discard_reachable() {
        for apply in [false, true] {
            let mut app = ThinodaApp::headless();
            let before = app.doc().unwrap().doc.workbook().clone();
            app.ai.review = Some(result(&app));
            let mut h = Harness::builder()
                .with_size(egui::vec2(360.0, 320.0))
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            h.ctx
                .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
            h.run_steps(3);
            assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
            let button = h.get_by_role_and_label(
                egui::accesskit::Role::Button,
                if apply {
                    "Apply AI Result"
                } else {
                    "Discard AI Result"
                },
            );
            assert!(h.ctx.content_rect().contains_rect(button.rect()));
            button.click();
            h.run_steps(2);
            assert!(h.state().ai.review.is_none());
            let doc = h.state_mut().doc_mut().unwrap();
            if apply {
                assert_ne!(doc.doc.workbook(), &before);
                assert!(doc.doc.undo());
            }
            assert_eq!(doc.doc.workbook(), &before);
        }
    }

    #[test]
    fn ai_review_rejects_changed_sources_and_settings_at_apply() {
        for change in [
            "revision",
            "sheet",
            "title",
            "closed",
            "disabled",
            "provider",
            "endpoint",
            "key",
            "model",
            "temperature",
            "viewport",
            "format",
        ] {
            let mut app = ThinodaApp::headless();
            app.settings.ai.credentials_ready = true;
            let mut review = result(&app);
            match change {
                "revision" => {
                    app.doc_mut()
                        .unwrap()
                        .doc
                        .edit_sheet("Local edit", |sheet| sheet.set_title(sheet.root, "Changed"))
                        .unwrap();
                }
                "sheet" => {
                    let doc = app.doc_mut().unwrap();
                    doc.doc.duplicate_sheet(0).unwrap();
                    doc.doc.set_active(1);
                }
                "title" => {
                    let doc = app.doc_mut().unwrap();
                    let root = doc.doc.sheet().root;
                    doc.view
                        .begin_edit_with(doc.doc.sheet(), root, "Local title draft");
                }
                "closed" => app.docs.clear(),
                "disabled" => app.settings.ai.enabled = false,
                "provider" => {
                    app.settings.ai.ollama_base_url = app.settings.ai.base_url.clone();
                    app.settings.ai.ollama_model = app.settings.ai.model.clone();
                    app.settings.ai.provider = thinoda_platform::settings::AiProvider::Ollama;
                }
                "endpoint" => app.settings.ai.base_url.push_str("/changed"),
                "key" => app.settings.ai.api_key = "changed-test-key".into(),
                "model" => app.settings.ai.model = "changed-model".into(),
                "temperature" => app.settings.ai.temperature += 0.1,
                "viewport" => app.current_viewport = egui::ViewportId::from_hash_of("other"),
                "format" => review.result.kind = OutputKind::Map,
                _ => unreachable!(),
            }
            let before: Vec<_> = app
                .docs
                .iter()
                .map(|doc| (doc.doc.workbook().clone(), doc.doc.state_id()))
                .collect();
            assert!(
                app.apply_ai(&review.target, &review.result).is_err(),
                "{change}"
            );
            let after: Vec<_> = app
                .docs
                .iter()
                .map(|doc| (doc.doc.workbook().clone(), doc.doc.state_id()))
                .collect();
            assert_eq!(before, after, "{change}");
        }
    }

    #[test]
    fn ai_review_returns_from_closed_child_without_losing_output() {
        let mut app = ThinodaApp::headless();
        let child = egui::ViewportId::from_hash_of("ai-source-window");
        let mut review = result(&app);
        review.target.viewport = child;
        app.ai.review = Some(review);
        app.ai.prompt = Some("Unsaved prompt".into());
        app.ai.prompt_viewport = Some(child);
        app.return_ai_viewport(child);
        assert_eq!(
            app.ai.review.as_ref().unwrap().target.viewport,
            egui::ViewportId::ROOT
        );
        assert_eq!(app.ai.prompt.as_deref(), Some("Unsaved prompt"));
        assert_eq!(app.ai.prompt_viewport, Some(egui::ViewportId::ROOT));
    }
}
