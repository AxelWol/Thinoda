//! Bounded, source-first Markdown projections for user-visible map text.
//!
//! This module deliberately stores no rendered state. Callers keep the original
//! string and optional [`MarkupSyntax`] metadata; parsing is a disposable view.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const FORMAT_GFM_V1: &str = "gfm-v1";
pub const MAX_SOURCE_CHARS: usize = 10_000;
pub const MAX_EVENTS: usize = 4_096;
pub const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MarkupProfile {
    Inline,
    Label,
    Notes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkupSyntax {
    pub format: String,
    pub profile: MarkupProfile,
}

impl MarkupSyntax {
    pub fn gfm(profile: MarkupProfile) -> Self {
        Self {
            format: FORMAT_GFM_V1.to_owned(),
            profile,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.format != FORMAT_GFM_V1 {
            return Err("unsupported markup format");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticKind {
    Unsupported,
    Limit,
    MathSyntax,
    MathUnsupportedCommand,
    MissingGlyph,
    UnsafeLink,
    ForeignMathSyntax,
    ConversionLoss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupDiagnostic {
    pub kind: DiagnosticKind,
    pub span: Range<usize>,
    pub message_key: &'static str,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MarkupTextStyle {
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    pub code: bool,
    pub math: bool,
    pub display_math: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkupRun {
    pub text: String,
    pub style: MarkupTextStyle,
    /// UTF-8 byte range in the authored source. Offsets refer to the unmodified
    /// source even when the pre-scan neutralizes unsupported syntax.
    pub source: Range<usize>,
    /// Present only for an allow-listed, inert destination.
    pub safe_link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkupDoc {
    pub runs: Vec<MarkupRun>,
    pub diagnostics: Vec<MarkupDiagnostic>,
    pub literal_fallback: bool,
}

impl MarkupDoc {
    pub fn visible_text(&self) -> String {
        self.runs
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>()
            .trim_end_matches('\n')
            .to_owned()
    }

    /// Search defaults to source in the caller. This projection is available
    /// for an explicit visible-text search option.
    pub fn search_text(&self) -> String {
        self.visible_text()
    }

    pub fn shape(
        &self,
        measure: &dyn crate::layout::TextMeasure,
        font_size: f32,
        max_width: f32,
    ) -> crate::layout::MarkupLayout {
        let runs: Vec<_> = self
            .runs
            .iter()
            .map(|run| crate::layout::MarkupShapeRun {
                text: run.text.clone(),
                style: run.style,
                link: run.safe_link.clone(),
            })
            .collect();
        crate::layout::shape_markup_runs(measure, &runs, font_size, max_width)
    }
}

#[derive(Debug, Clone)]
struct PreScan {
    parser_source: String,
    unsupported: Vec<Range<usize>>,
}

/// Parse the safe GFM subset shared by user-visible content surfaces.
///
/// Unsupported block constructs and syntax the CommonMark parser consumes
/// without events fall back to the exact source for the whole field. This is
/// intentionally conservative: no source marker disappears and no HTML or
/// destination is executed.
pub fn parse(source: &str, profile: MarkupProfile) -> MarkupDoc {
    if source.chars().count() > MAX_SOURCE_CHARS {
        return literal_doc(
            source,
            DiagnosticKind::Limit,
            "markup.limit",
            0..source.len(),
        );
    }

    let pre_scan = neutralize_consumed_unsupported(source);
    if !pre_scan.unsupported.is_empty() {
        let _ = Parser::new_ext(&pre_scan.parser_source, options())
            .take(MAX_EVENTS.saturating_add(1))
            .count();
        let spans = pre_scan.unsupported;
        let mut doc = literal_doc(
            source,
            DiagnosticKind::Unsupported,
            "markup.unsupported",
            spans[0].clone(),
        );
        for span in spans.into_iter().skip(1) {
            doc.diagnostics.push(MarkupDiagnostic {
                kind: DiagnosticKind::Unsupported,
                span,
                message_key: "markup.unsupported",
            });
        }
        return doc;
    }

    if has_unsupported_block(source, profile) {
        return literal_doc(
            source,
            DiagnosticKind::Unsupported,
            "markup.unsupported",
            0..source.len(),
        );
    }

    let mut doc = MarkupDoc::default();
    let mut style = MarkupTextStyle::default();
    let mut link: Option<(String, bool)> = None;
    let mut depth = 0usize;
    let mut events = 0usize;

    for (event, range) in Parser::new_ext(&pre_scan.parser_source, options()).into_offset_iter() {
        events += 1;
        if events > MAX_EVENTS {
            return literal_doc(
                source,
                DiagnosticKind::Limit,
                "markup.limit",
                range.start.min(source.len())..source.len(),
            );
        }
        if range.start > range.end
            || range.end > source.len()
            || !source.is_char_boundary(range.start)
            || !source.is_char_boundary(range.end)
        {
            return literal_doc(
                source,
                DiagnosticKind::Limit,
                "markup.limit",
                0..source.len(),
            );
        }
        match event {
            Event::Start(tag) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return literal_doc(
                        source,
                        DiagnosticKind::Limit,
                        "markup.limit",
                        range.start..source.len(),
                    );
                }
                match tag {
                    Tag::Emphasis => style.emphasis = true,
                    Tag::Strong => style.strong = true,
                    Tag::Strikethrough => style.strike = true,
                    Tag::Link { dest_url, .. } => {
                        let destination = dest_url.to_string();
                        let safe = safe_link_destination(&destination);
                        if !safe {
                            doc.diagnostics.push(MarkupDiagnostic {
                                kind: DiagnosticKind::UnsafeLink,
                                span: range,
                                message_key: "markup.unsafe_link",
                            });
                        }
                        link = Some((destination, safe));
                    }
                    Tag::CodeBlock(_)
                    | Tag::Heading { .. }
                    | Tag::List(_)
                    | Tag::BlockQuote(_)
                    | Tag::Table(_)
                    | Tag::FootnoteDefinition(_) => {
                        return literal_doc(
                            source,
                            DiagnosticKind::Unsupported,
                            "markup.unsupported",
                            range.start..range.end,
                        );
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                match tag {
                    TagEnd::Emphasis => style.emphasis = false,
                    TagEnd::Strong => style.strong = false,
                    TagEnd::Strikethrough => style.strike = false,
                    TagEnd::Link => link = None,
                    TagEnd::Paragraph
                        if !doc.runs.is_empty()
                            && !doc.runs.last().is_some_and(|run| run.text.ends_with('\n')) =>
                    {
                        push_run(&mut doc.runs, "\n".to_owned(), style, range.clone(), None);
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Event::Text(text) => {
                push_run(
                    &mut doc.runs,
                    text.to_string(),
                    style,
                    range,
                    link.as_ref()
                        .and_then(|(destination, safe)| safe.then(|| destination.clone())),
                );
            }
            Event::Code(text) => {
                let mut run_style = style;
                run_style.code = true;
                push_run(
                    &mut doc.runs,
                    text.to_string(),
                    run_style,
                    range,
                    link.as_ref()
                        .and_then(|(destination, safe)| safe.then(|| destination.clone())),
                );
            }
            Event::InlineMath(math) => {
                if let Err(fallback) = append_math(&mut doc, source, &math, range, style, false) {
                    return fallback;
                }
            }
            Event::DisplayMath(math) => {
                if let Err(fallback) = append_math(&mut doc, source, &math, range, style, true) {
                    return fallback;
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                push_run(&mut doc.runs, html.to_string(), style, range.clone(), None);
                doc.diagnostics.push(MarkupDiagnostic {
                    kind: DiagnosticKind::Unsupported,
                    span: range,
                    message_key: "markup.raw_html_literal",
                });
            }
            Event::SoftBreak | Event::HardBreak => {
                push_run(&mut doc.runs, "\n".to_owned(), style, range, None);
            }
            Event::Rule => {
                return literal_doc(
                    source,
                    DiagnosticKind::Unsupported,
                    "markup.unsupported",
                    range,
                );
            }
            _ => {}
        }
    }
    doc
}

fn options() -> Options {
    Options::ENABLE_STRIKETHROUGH.union(Options::ENABLE_MATH)
}

fn push_run(
    runs: &mut Vec<MarkupRun>,
    text: String,
    style: MarkupTextStyle,
    source: Range<usize>,
    safe_link: Option<String>,
) {
    if text.is_empty() {
        return;
    }
    if let Some(previous) = runs.last_mut()
        && previous.style == style
        && previous.safe_link == safe_link
        && previous.source.end == source.start
    {
        previous.text.push_str(&text);
        previous.source.end = source.end;
        return;
    }
    runs.push(MarkupRun {
        text,
        style,
        source,
        safe_link,
    });
}

fn literal_doc(
    source: &str,
    kind: DiagnosticKind,
    key: &'static str,
    span: Range<usize>,
) -> MarkupDoc {
    MarkupDoc {
        runs: if source.is_empty() {
            Vec::new()
        } else {
            vec![MarkupRun {
                text: source.to_owned(),
                style: MarkupTextStyle::default(),
                source: 0..source.len(),
                safe_link: None,
            }]
        },
        diagnostics: vec![MarkupDiagnostic {
            kind,
            span,
            message_key: key,
        }],
        literal_fallback: true,
    }
}

fn safe_link_destination(destination: &str) -> bool {
    if destination.chars().any(char::is_control) {
        return false;
    }
    let Some((scheme, rest)) = destination.split_once(':') else {
        return false;
    };
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => rest.starts_with("//") && rest.len() > 2,
        "mailto" => !rest.trim().is_empty(),
        _ => false,
    }
}

fn unsupported_math_command(source: &str) -> bool {
    let mut remaining = source;
    while let Some(slash) = remaining.find('\\') {
        remaining = &remaining[slash + 1..];
        let command: String = remaining
            .chars()
            .take_while(|character| character.is_ascii_alphabetic())
            .collect();
        if !matches!(command.as_str(), "frac" | "sqrt") {
            return true;
        }
        remaining = &remaining[command.len()..];
    }
    false
}

fn append_math(
    doc: &mut MarkupDoc,
    source: &str,
    math: &str,
    range: Range<usize>,
    style: MarkupTextStyle,
    display: bool,
) -> Result<(), MarkupDoc> {
    if let Err(error) = crate::equations::parse_markup(math) {
        let kind = if error == crate::equations::LIMIT_ERROR {
            DiagnosticKind::Limit
        } else if unsupported_math_command(math) {
            DiagnosticKind::MathUnsupportedCommand
        } else {
            DiagnosticKind::MathSyntax
        };
        let message_key = match kind {
            DiagnosticKind::Limit => "markup.math_limit",
            DiagnosticKind::MathUnsupportedCommand => "markup.math_unsupported_command",
            _ => "markup.math_syntax",
        };
        return Err(literal_doc(source, kind, message_key, range));
    }
    let mut math_style = style;
    math_style.math = true;
    math_style.display_math = display;
    push_run(&mut doc.runs, math.to_owned(), math_style, range, None);
    Ok(())
}

/// Pre-scan CommonMark footnote-like constructs, which pulldown-cmark can
/// consume as reference syntax even when footnotes are disabled. Replacements
/// retain exactly the same UTF-8 byte width, so parser ranges map identically
/// back to the source. Newlines and whitespace remain stable.
fn neutralize_consumed_unsupported(source: &str) -> PreScan {
    let mut spans = Vec::new();
    let bytes = source.as_bytes();

    // Definitions are block syntax; mask the full line, not merely the label.
    let mut line_start = 0usize;
    while line_start < bytes.len() {
        let line_end = source[line_start..]
            .find('\n')
            .map_or(bytes.len(), |offset| line_start + offset);
        let content_end = if line_end > line_start && bytes[line_end - 1] == b'\r' {
            line_end - 1
        } else {
            line_end
        };
        let line = &source[line_start..content_end];
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        if indent <= 3 && footnote_label_end(trimmed, true).is_some() {
            let end = if line_end < bytes.len() {
                line_end + 1
            } else {
                line_end
            };
            spans.push(line_start..end);
        }
        line_start = if line_end < bytes.len() {
            line_end + 1
        } else {
            bytes.len()
        };
    }

    // Inline references are masked unless their opening is escaped or occurs
    // within a backtick code span. Unclosed delimiters are left untouched.
    let mut code_ticks = 0usize;
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if bytes[cursor] == b'`' {
            let start = cursor;
            while cursor < bytes.len() && bytes[cursor] == b'`' {
                cursor += 1;
            }
            let ticks = cursor - start;
            if code_ticks == 0 {
                let needle = "`".repeat(ticks);
                if source[cursor..].contains(&needle) {
                    code_ticks = ticks;
                }
            } else if code_ticks == ticks {
                code_ticks = 0;
            }
            continue;
        }
        if code_ticks == 0
            && bytes[cursor] == b'['
            && cursor > 0
            && bytes[cursor - 1] != b'\\'
            && bytes.get(cursor + 1) == Some(&b'^')
            && let Some(relative_end) = source[cursor..].find(']')
        {
            let end = cursor + relative_end + 1;
            if footnote_label_end(&source[cursor..end], false).is_some()
                && !spans
                    .iter()
                    .any(|span| cursor >= span.start && cursor < span.end)
            {
                spans.push(cursor..end);
            }
            cursor = end;
            continue;
        }
        cursor += source[cursor..].chars().next().map_or(1, char::len_utf8);
    }

    spans.sort_by_key(|span| span.start);
    let mut parser_source = source.to_owned();
    for span in &spans {
        let masked: String = source[span.clone()].chars().map(mask_same_width).collect();
        if masked.len() == span.len() {
            parser_source.replace_range(span.clone(), &masked);
        }
    }
    PreScan {
        parser_source,
        unsupported: spans,
    }
}

fn footnote_label_end(source: &str, definition: bool) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.first() != Some(&b'[') || bytes.get(1) != Some(&b'^') {
        return None;
    }
    let close = source.find(']')?;
    if close <= 2 || close > 66 {
        return None;
    }
    let label = &source[2..close];
    if label
        .chars()
        .any(|character| character.is_whitespace() || character == '[' || character == ']')
    {
        return None;
    }
    if definition && bytes.get(close + 1) != Some(&b':') {
        return None;
    }
    Some(close + 1 + usize::from(definition))
}

fn mask_same_width(character: char) -> char {
    match character.len_utf8() {
        1 if character.is_whitespace() => character,
        1 => 'x',
        2 => 'é',
        3 => '界',
        _ => '😀',
    }
}

fn has_unsupported_block(source: &str, profile: MarkupProfile) -> bool {
    if profile != MarkupProfile::Inline {
        return false;
    }
    source.lines().any(|line| {
        let stripped = line.trim_start_matches(' ');
        if line.len() - stripped.len() > 3 {
            return false;
        }
        stripped.starts_with('#')
            || stripped.starts_with('>')
            || stripped.starts_with("```")
            || stripped.starts_with("~~~")
            || stripped.starts_with("- ")
            || stripped.starts_with("* ")
            || stripped.starts_with("+ ")
            || stripped
                .strip_prefix(|character: char| character.is_ascii_digit())
                .is_some_and(|tail| tail.starts_with(". ") || tail.starts_with(") "))
            || is_thematic_break(stripped)
    })
}

fn is_thematic_break(line: &str) -> bool {
    let compact: String = line.chars().filter(|character| *character != ' ').collect();
    compact.len() >= 3
        && (compact.chars().all(|character| character == '-')
            || compact.chars().all(|character| character == '*')
            || compact.chars().all(|character| character == '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_gfm_inline_formatting_and_safe_links_are_projected() {
        let doc = parse(
            "**bold** and *italic* ~~gone~~ `code` [site](https://example.test)",
            MarkupProfile::Inline,
        );
        assert_eq!(doc.visible_text(), "bold and italic gone code site");
        assert!(doc.runs.iter().any(|run| run.style.strong));
        assert!(doc.runs.iter().any(|run| run.style.emphasis));
        assert!(doc.runs.iter().any(|run| run.style.strike));
        assert!(doc.runs.iter().any(|run| run.style.code));
        assert!(
            doc.runs
                .iter()
                .any(|run| run.safe_link.as_deref() == Some("https://example.test"))
        );
    }

    #[test]
    fn unsafe_links_remain_text_and_receive_diagnostic() {
        let doc = parse("[run](javascript:alert(1))", MarkupProfile::Inline);
        assert_eq!(doc.visible_text(), "run");
        assert!(doc.runs.iter().all(|run| run.safe_link.is_none()));
        assert_eq!(doc.diagnostics[0].kind, DiagnosticKind::UnsafeLink);
    }

    #[test]
    fn paragraphs_and_image_alt_text_have_safe_plain_projections() {
        let paragraphs = parse("first paragraph\n\nsecond paragraph", MarkupProfile::Label);
        assert_eq!(
            paragraphs.visible_text(),
            "first paragraph\nsecond paragraph"
        );

        let image = parse(
            "before ![diagram](file:///private/map.png) after",
            MarkupProfile::Label,
        );
        assert_eq!(image.visible_text(), "before diagram after");
        assert!(image.runs.iter().all(|run| run.safe_link.is_none()));
    }

    #[test]
    fn math_subset_is_parsed_and_unsupported_source_is_preserved() {
        let valid = parse("result $\\frac{a}{b}$", MarkupProfile::Inline);
        assert_eq!(valid.visible_text(), "result \\frac{a}{b}");
        assert!(valid.runs.iter().any(|run| run.style.math));

        for (source, expected) in [
            ("equation $\\alpha$", DiagnosticKind::MathUnsupportedCommand),
            ("equation $\\frac{a}$", DiagnosticKind::MathSyntax),
        ] {
            let invalid = parse(source, MarkupProfile::Inline);
            assert!(invalid.literal_fallback);
            assert_eq!(invalid.visible_text(), source);
            assert_eq!(invalid.diagnostics[0].kind, expected);
        }
    }

    #[test]
    fn unsupported_blocks_and_footnote_syntax_fall_back_exactly() {
        for source in [
            "# literal **heading**",
            "> literal quote",
            "- literal list item",
            "text[^note]\n\n[^note]: definition",
        ] {
            let doc = parse(source, MarkupProfile::Inline);
            assert!(doc.literal_fallback, "{source:?}");
            assert_eq!(doc.visible_text(), source);
            assert!(!doc.diagnostics.is_empty());
        }
    }

    #[test]
    fn generated_source_ownership_corpus_has_no_loss_or_duplication() {
        // Fixed-seed corpus: no extra dependency, deterministic across platforms.
        let atoms = [
            "plain",
            "😀",
            "&amp;",
            r"\*escaped\*",
            "**bold**",
            "cost $5 and $10",
            "line\r\nbreak",
        ];
        let mut state = 0x183_u32;
        for _case in 0..256 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let mut pieces = Vec::new();
            for _ in 0..(1 + state as usize % 5) {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                pieces.push(atoms[state as usize % atoms.len()]);
            }
            let source = format!("{} [^unsupported]", pieces.join(" "));
            let doc = parse(&source, MarkupProfile::Inline);
            assert!(doc.literal_fallback);
            assert_eq!(doc.visible_text(), source);
            assert!(doc.runs.iter().all(|run| {
                source.is_char_boundary(run.source.start)
                    && source.is_char_boundary(run.source.end)
                    && run.source.start <= run.source.end
            }));
        }
    }

    #[test]
    fn syntax_metadata_rejects_unknown_format() {
        let unknown = MarkupSyntax {
            format: "future".to_owned(),
            profile: MarkupProfile::Inline,
        };
        assert!(unknown.validate().is_err());
        assert!(MarkupSyntax::gfm(MarkupProfile::Inline).validate().is_ok());
    }
}
