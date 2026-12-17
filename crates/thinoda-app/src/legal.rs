//! Offline legal documents embedded verbatim in the application.

use crate::{app::ThinodaApp, i18n::t};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum LegalDocument {
    #[default]
    License,
    Notices,
    LegalNotice,
}

impl LegalDocument {
    const ALL: [Self; 3] = [Self::License, Self::Notices, Self::LegalNotice];

    fn title(self) -> &'static str {
        match self {
            Self::License => "License",
            Self::Notices => "Third-party notices",
            Self::LegalNotice => "Legal notice",
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::License => include_str!("../../../LICENSE.md"),
            Self::Notices => include_str!("../../../THIRD_PARTY_NOTICES.md"),
            Self::LegalNotice => include_str!("../../../IMPRESSUM.md"),
        }
    }
}

#[derive(Default)]
pub struct LegalState {
    pub open: bool,
    document: LegalDocument,
    markdown: crate::legal_markdown::Markdown,
}

impl ThinodaApp {
    pub(crate) fn legal_dialog(&mut self, ctx: &egui::Context) {
        if !self.dialogs.legal.open {
            return;
        }
        let touch_allowed = thinoda_ui::widgets::touch_activation_allowed(ctx);
        let state = &mut self.dialogs.legal;
        let labels = crate::i18n::dialog_labels();
        let response =
            thinoda_ui::Dialog::new(egui::Id::unique("legal_documents"), t("Legal documents"))
                .icon(thinoda_ui::icons::INFO)
                .labels(&labels)
                .modal(true)
                .close_on_backdrop(true)
                .default_width(720.0)
                .default_height(640.0)
                .min_size(egui::vec2(320.0, 240.0))
                .fit_content_height(false)
                .show_with_footer(
                    ctx,
                    &[t("Close"), t("Copy")],
                    |ui| {
                        let previous = state.document;
                        thinoda_ui::widgets::segmented(
                            ui,
                            &mut state.document,
                            &LegalDocument::ALL.map(|doc| (doc, t(doc.title()))),
                        );
                        if !touch_allowed {
                            state.document = previous;
                        }
                        thinoda_ui::widgets::caption(
                            ui,
                            t("Original legal texts are shown unchanged."),
                        );
                        ui.separator();
                        let document = egui::ScrollArea::horizontal()
                            .id_salt(("legal_document", state.document.title()))
                            .min_scrolled_width(0.0)
                            .show(ui, |ui| state.markdown.show(ui, state.document.text()));
                        if let Some(destination) = document.inner
                            && touch_allowed
                        {
                            match destination.as_str() {
                                "LICENSE.md" => state.document = LegalDocument::License,
                                "THIRD_PARTY_NOTICES.md" => state.document = LegalDocument::Notices,
                                "IMPRESSUM.md" => state.document = LegalDocument::LegalNotice,
                                url if url.starts_with("https://")
                                    || url.starts_with("http://")
                                    || url.starts_with("mailto:") =>
                                {
                                    ctx.open_url(egui::OpenUrl::new_tab(url));
                                }
                                _ => {
                                    log::warn!(
                                        "Unsupported bundled legal-document link: {destination}"
                                    );
                                    self.toasts.warning(t("Not possible here"));
                                }
                            }
                        }
                        if previous != state.document {
                            ui.scroll_to_rect(
                                egui::Rect::from_pos(ui.min_rect().min),
                                Some(egui::Align::Min),
                            );
                        }
                        crate::ui::reveal_changed_focus(ui);
                        state.document
                    },
                    |ui, document| {
                        let close = thinoda_ui::widgets::secondary_button(ui, t("Close")).clicked();
                        if thinoda_ui::widgets::secondary_button(ui, t("Copy")).clicked()
                            && touch_allowed
                        {
                            ctx.copy_text(document.text().to_owned());
                        }
                        close
                    },
                );
        if (response.close_requested || response.inner == Some(true)) && touch_allowed {
            state.open = false;
            // Do not let the same Escape dismiss the About window on the next frame.
            ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_complete_legal_documents_without_paraphrasing() {
        assert!(
            LegalDocument::License
                .text()
                .contains("EUROPEAN UNION PUBLIC LICENCE v. 1.2")
        );
        assert!(LegalDocument::License.text().contains("Article"));
        assert!(LegalDocument::Notices.text().contains("## Rust crates"));
        assert!(
            LegalDocument::LegalNotice
                .text()
                .contains("axelwolters@hotmail.com")
        );
        for document in LegalDocument::ALL {
            assert!(document.text().len() > 1_000);
        }
    }
}
