//! User-facing strings for opt-in Markdown text in titles and board labels.

pub(crate) const CONVERT: &str = "Convert formatting to Markdown";
pub(crate) const CONVERT_HINT: &str = "Rewrites bold, italic and strikethrough as Markdown source and turns on Markdown for this text.";
pub(crate) const CONVERT_LOSS: &str =
    "Some formatting has no Markdown equivalent and was removed. Undo restores it.";
pub(crate) const HELP_EDITING: &str = "Markdown text (preview): turn on Markdown in the Styles context menu. While editing, Ctrl+B, Ctrl+I, Ctrl+D, Ctrl+E and Ctrl+M wrap the selection in bold, italic, strikethrough, code or $math$ markers.";
pub(crate) const HELP_LIMITS: &str = "Markdown text supports emphasis, strikethrough, code, link text and $...$ math with the notes equation syntax. Other LaTeX commands stay literal. Search and Replace work on the source text.";
pub(crate) const NOTE_MATH_ENABLE: &str = "Enable $math$ in note";
pub(crate) const NOTE_MATH_ENABLE_HINT: &str = "Treats $...$ in this Markdown note as math. Older Thinoda versions cannot open the file afterwards.";
pub(crate) const NOTE_MATH_DISABLE: &str = "Disable $math$ in note";
pub(crate) const NOTE_MATH_DISABLE_HINT: &str =
    "Shows $...$ in this Markdown note as ordinary text again.";

#[cfg(test)]
pub(crate) const KEYS: &[&str] = &[
    CONVERT,
    CONVERT_HINT,
    CONVERT_LOSS,
    HELP_EDITING,
    HELP_LIMITS,
    NOTE_MATH_ENABLE,
    NOTE_MATH_ENABLE_HINT,
    NOTE_MATH_DISABLE,
    NOTE_MATH_DISABLE_HINT,
];

#[cfg(test)]
mod tests {
    #[test]
    fn markup_messages_exist_in_every_translation_catalog() {
        for language in crate::i18n::Lang::ALL {
            if language == crate::i18n::Lang::En {
                continue;
            }
            for key in super::KEYS {
                assert_ne!(
                    crate::i18n::t_in(language, key),
                    *key,
                    "{language:?}: {key}"
                );
            }
        }
    }
}
