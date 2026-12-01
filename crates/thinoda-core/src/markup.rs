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

    /// Visible text plus equivalent [`crate::InlineText`] runs for targets that
    /// only support styled text runs (PPTX text, board-label exports).
    ///
    /// Math keeps its linear source in italics (frozen fallback), inline code
    /// uses a monospace family and safe links are underlined. The returned
    /// formatting always validates against the returned text.
    pub fn styled_projection(&self) -> (String, crate::InlineText) {
        let text = self.visible_text();
        let total = text.chars().count() as u32;
        let mut inline = crate::InlineText::default();
        let mut offset = 0u32;
        for run in &self.runs {
            let length = run.text.chars().count() as u32;
            let start = offset.min(total);
            let end = (offset + length).min(total);
            offset += length;
            if start >= end {
                continue;
            }
            let style = &run.style;
            let mut inline_style = crate::InlineTextStyle::default();
            if style.strong {
                inline_style.bold = Some(true);
            }
            if style.emphasis || style.math {
                inline_style.italic = Some(true);
            }
            if style.strike {
                inline_style.strikethrough = Some(true);
            }
            if run.safe_link.is_some() {
                inline_style.underline = Some(true);
            }
            if style.code {
                inline_style.font_family = Some("Consolas".into());
            }
            if inline_style.is_empty() {
                continue;
            }
            if inline.runs.len() >= crate::rich_text::MAX_INLINE_TEXT_RUNS {
                break;
            }
            match inline.runs.last_mut() {
                Some(previous) if previous.end == start && previous.style == inline_style => {
                    previous.end = end;
                }
                _ => inline.runs.push(crate::InlineTextRun {
                    start,
                    end,
                    style: inline_style,
                }),
            }
        }
        if text.chars().count() > crate::rich_text::MAX_INLINE_TEXT_CHARS {
            inline = crate::InlineText::default();
        }
        (text, inline)
    }

    /// Inert HTML projection for clipboard interchange. All text and
    /// attribute values are escaped, links appear only for allow-listed
    /// destinations, and supported math becomes Presentation MathML with a
    /// TeX annotation (other math stays escaped source in `<code>`).
    pub fn html_projection(&self) -> String {
        let mut html = String::new();
        for run in &self.runs {
            let style = &run.style;
            if style.math {
                match crate::mathml::export_presentation(&run.text) {
                    Ok(mathml) if !style.display_math => html.push_str(&mathml),
                    Ok(mathml) => {
                        html.push_str("<div>");
                        html.push_str(&mathml);
                        html.push_str("</div>");
                    }
                    Err(_) => {
                        html.push_str("<code>");
                        escape_html_into(&mut html, &run.text);
                        html.push_str("</code>");
                    }
                }
                continue;
            }
            let mut close = Vec::new();
            if let Some(link) = &run.safe_link {
                html.push_str("<a href=\"");
                escape_html_into(&mut html, link);
                html.push_str("\">");
                close.push("</a>");
            }
            for (enabled, open, end) in [
                (style.strong, "<strong>", "</strong>"),
                (style.emphasis, "<em>", "</em>"),
                (style.strike, "<s>", "</s>"),
                (style.code, "<code>", "</code>"),
            ] {
                if enabled {
                    html.push_str(open);
                    close.push(end);
                }
            }
            escape_html_into(&mut html, &run.text);
            for end in close.into_iter().rev() {
                html.push_str(end);
            }
        }
        // Like `visible_text`, drop the parser's trailing paragraph break.
        while let Some(stripped) = html.strip_suffix("<br>") {
            html.truncate(stripped.len());
        }
        html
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

fn escape_html_into(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("<br>"),
            _ => out.push(ch),
        }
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
    parse_with(source, profile, true)
}

fn parse_with(source: &str, profile: MarkupProfile, check_math: bool) -> MarkupDoc {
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
                if let Err(fallback) =
                    append_math(&mut doc, source, &math, range, style, false, check_math)
                {
                    return fallback;
                }
            }
            Event::DisplayMath(math) => {
                if let Err(fallback) =
                    append_math(&mut doc, source, &math, range, style, true, check_math)
                {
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
    check: bool,
) -> Result<(), MarkupDoc> {
    if check && let Err(error) = crate::equations::parse_markup(math) {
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

/// Source-editing affordances shared by the title editor shortcuts and the
/// markup context commands. Every wrap is plain text inserted into the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkupWrap {
    Strong,
    Emphasis,
    Strike,
    Code,
    Math,
}

impl MarkupWrap {
    pub fn marker(self) -> &'static str {
        match self {
            Self::Strong => "**",
            Self::Emphasis => "*",
            Self::Strike => "~~",
            Self::Code => "`",
            Self::Math => "$",
        }
    }
}

/// Wraps (or unwraps, when already wrapped) a Unicode-scalar selection in
/// `text`. Returns the edited source and the new selection, also in scalars.
/// An empty selection inserts a marker pair with the cursor between them.
pub fn wrap_selection(
    text: &str,
    selection: Range<usize>,
    wrap: MarkupWrap,
) -> (String, Range<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let start = selection.start.min(selection.end).min(chars.len());
    let end = selection.start.max(selection.end).min(chars.len());
    let marker: Vec<char> = wrap.marker().chars().collect();
    let width = marker.len();
    let selected = &chars[start..end];
    // Selection includes the markers: strip them.
    if selected.len() >= width * 2
        && selected[..width] == marker[..]
        && selected[selected.len() - width..] == marker[..]
    {
        let mut output: Vec<char> = chars[..start].to_vec();
        output.extend_from_slice(&selected[width..selected.len() - width]);
        output.extend_from_slice(&chars[end..]);
        return (
            output.into_iter().collect(),
            start..end.saturating_sub(width * 2),
        );
    }
    // Markers surround the selection: strip them.
    if start >= width
        && end + width <= chars.len()
        && chars[start - width..start] == marker[..]
        && chars[end..end + width] == marker[..]
        && (wrap != MarkupWrap::Emphasis
            || (start < 2 || chars[start - 2] != '*') && chars.get(end + 1) != Some(&'*'))
    {
        let mut output: Vec<char> = chars[..start - width].to_vec();
        output.extend_from_slice(selected);
        output.extend_from_slice(&chars[end + width..]);
        return (output.into_iter().collect(), start - width..end - width);
    }
    let mut output: Vec<char> = chars[..start].to_vec();
    output.extend_from_slice(&marker);
    output.extend_from_slice(selected);
    output.extend_from_slice(&marker);
    output.extend_from_slice(&chars[end..]);
    (output.into_iter().collect(), start + width..end + width)
}

/// Converts plain text plus [`crate::InlineText`] formatting into GFM source.
///
/// Bold, italic and strikethrough are mapped; underline, colors, fonts,
/// sizes, baselines and list paragraphs have no GFM equivalent (D2) and are
/// reported as loss. Markdown punctuation in the text is escaped so the
/// visible projection equals the original text.
pub fn convert_inline_text(text: &str, formatting: &crate::InlineText) -> (String, bool) {
    let chars: Vec<char> = text.chars().collect();
    let mut lossy = !formatting.paragraphs.is_empty();
    let mut output = String::with_capacity(text.len() + 8);
    let mut cursor = 0usize;
    let mut line_start = true;
    let push_plain = escape_plain_into;
    for run in &formatting.runs {
        let start = (run.start as usize).min(chars.len());
        let end = (run.end as usize).min(chars.len());
        if start < cursor || start >= end {
            continue;
        }
        push_plain(&mut output, &chars[cursor..start], &mut line_start);
        let style = &run.style;
        lossy |= style.underline.is_some()
            || style.font_family.is_some()
            || style.font_size.is_some()
            || style.color.is_some()
            || style.baseline.is_some();
        let mut open = String::new();
        if style.bold == Some(true) {
            open.push_str("**");
        }
        if style.italic == Some(true) {
            open.push('*');
        }
        if style.strikethrough == Some(true) {
            open.push_str("~~");
        }
        lossy |= style.bold == Some(false)
            || style.italic == Some(false)
            || style.strikethrough == Some(false);
        let segment = &chars[start..end];
        let lead = segment.iter().take_while(|c| c.is_whitespace()).count();
        let trail = segment[lead..]
            .iter()
            .rev()
            .take_while(|c| c.is_whitespace())
            .count();
        let core = &segment[lead..segment.len() - trail];
        if open.is_empty() || core.is_empty() || core.contains(&'\n') {
            lossy |= !open.is_empty() && !core.is_empty();
            push_plain(&mut output, segment, &mut line_start);
        } else {
            push_plain(&mut output, &segment[..lead], &mut line_start);
            output.push_str(&open);
            line_start = false;
            push_plain(&mut output, core, &mut line_start);
            output.extend(open.chars().rev());
            push_plain(
                &mut output,
                &segment[segment.len() - trail..],
                &mut line_start,
            );
        }
        cursor = end;
    }
    push_plain(
        &mut output,
        &chars[cursor.min(chars.len())..],
        &mut line_start,
    );
    (output, lossy)
}

/// A draw.io label lowered from markup (§11.1, D21).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawioLabel {
    /// Visible text; math appears as `\(…\)` or `$$…$$` TeX source.
    pub text: String,
    /// Non-math emphasis, strike, code and link styling as inline runs.
    pub formatting: crate::InlineText,
    /// Whether the label contains a math segment.
    pub has_math: bool,
    /// Whether a non-math part would be read as a draw.io math delimiter.
    pub plain_has_delimiters: bool,
}

/// Whether `text` contains a sequence draw.io interprets on a `math=1` page:
/// `$$`, `\(`, `\)` or an AsciiMath backtick.
pub fn has_drawio_math_delimiters(text: &str) -> bool {
    text.contains("$$") || text.contains("\\(") || text.contains("\\)") || text.contains('`')
}

/// Lowers a markup label to its draw.io form. Math outside the bounded
/// Thinoda engine keeps its TeX, so draw.io's MathJax may still render it.
pub fn drawio_label(source: &str, profile: MarkupProfile) -> DrawioLabel {
    let mut doc = parse_with(source, profile, false);
    let mut has_math = false;
    let mut plain = String::new();
    for run in &mut doc.runs {
        if run.style.math {
            has_math = true;
            run.text = if run.style.display_math {
                format!("$${}$$", run.text)
            } else {
                format!("\\({}\\)", run.text)
            };
            run.style.math = false;
            run.style.display_math = false;
            plain.push('\0');
        } else {
            plain.push_str(&run.text);
        }
    }
    let plain_has_delimiters = has_drawio_math_delimiters(&plain);
    let (text, formatting) = doc.styled_projection();
    DrawioLabel {
        text,
        formatting,
        has_math,
        plain_has_delimiters,
    }
}

/// Markup source recovered from a draw.io `math=1` label (§11.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawioMathImport {
    /// Markup source when the label holds at least one LaTeX segment. Text
    /// outside math is escaped so it keeps its literal meaning.
    pub source: Option<String>,
    /// The label uses backtick AsciiMath, which stays literal (D6).
    pub ascii_math: bool,
    /// A LaTeX segment is outside the bounded equation subset and stays
    /// literal text with its delimiters.
    pub unsupported_tex: bool,
}

/// Maps `$$…$$` to display math and `\(…\)` to inline math, escaping the
/// surrounding text. Segments that cannot be expressed (empty, multi-line,
/// containing `$` or outside the equation subset) stay literal text.
pub fn from_drawio_math_label(text: &str) -> DrawioMathImport {
    let mut output = String::with_capacity(text.len() + 8);
    let mut line_start = true;
    let mut has_latex = false;
    let mut ascii_math = false;
    let mut unsupported_tex = false;
    let mut rest = text;
    let push_plain = |output: &mut String, plain: &str, line_start: &mut bool| {
        let chars: Vec<char> = plain.chars().collect();
        escape_plain_into(output, &chars, line_start);
    };
    while !rest.is_empty() {
        let next = [("$$", "$$", true), ("\\(", "\\)", false)]
            .into_iter()
            .filter_map(|(open, close, display)| {
                let start = rest.find(open)?;
                let body = &rest[start + open.len()..];
                let end = body.find(close)?;
                Some((start, open.len(), &body[..end], close.len(), display))
            })
            .min_by_key(|candidate| candidate.0);
        let Some((start, open_len, math, close_len, display)) = next else {
            break;
        };
        let trimmed = math.trim();
        let expressible = !trimmed.is_empty() && !trimmed.contains(['$', '\n', '\r']);
        let supported = expressible && crate::equations::parse_markup(trimmed).is_ok();
        unsupported_tex |= expressible && !supported;
        push_plain(&mut output, &rest[..start], &mut line_start);
        let consumed = start + open_len + math.len() + close_len;
        if supported {
            has_latex = true;
            let delimiter = if display { "$$" } else { "$" };
            output.push_str(delimiter);
            output.push_str(trimmed);
            output.push_str(delimiter);
            line_start = false;
        } else {
            push_plain(&mut output, &rest[start..consumed], &mut line_start);
        }
        rest = &rest[consumed..];
    }
    ascii_math |= text
        .split('`')
        .skip(1)
        .step_by(2)
        .zip(text.split('`').skip(2))
        .any(|(inner, _)| !inner.trim().is_empty());
    push_plain(&mut output, rest, &mut line_start);
    DrawioMathImport {
        source: has_latex.then_some(output),
        ascii_math,
        unsupported_tex,
    }
}

/// Appends `chars` as literal Markdown text. Only ASCII punctuation is
/// backslash-escapable, so an ordered-list marker keeps its digits and
/// escapes the following `.` or `)`.
fn escape_plain_into(output: &mut String, chars: &[char], line_start: &mut bool) {
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if *line_start && character.is_ascii_digit() {
            let digits = chars[index..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            output.extend(&chars[index..index + digits]);
            index += digits;
            if let Some(&marker @ ('.' | ')')) = chars.get(index) {
                output.push('\\');
                output.push(marker);
                index += 1;
            }
            *line_start = false;
            continue;
        }
        if needs_escape(character, *line_start) {
            output.push('\\');
        }
        output.push(character);
        *line_start = character == '\n' || (*line_start && character == ' ');
        index += 1;
    }
}

fn needs_escape(character: char, line_start: bool) -> bool {
    matches!(
        character,
        '\\' | '*' | '_' | '~' | '`' | '$' | '[' | ']' | '<' | '>' | '!' | '|'
    ) || (line_start && matches!(character, '#' | '-' | '+' | '='))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_projection_escapes_text_links_and_emits_mathml() {
        let doc = parse(
            "**<script>alert(1)</script>** & \"q\" [x](https://e.test/?a=1&b=\"2\") [y](javascript:alert(1)) $a+b$",
            MarkupProfile::Inline,
        );
        let html = doc.html_projection();
        assert!(!html.contains("<script"), "{html}");
        assert!(html.contains("<strong>&lt;script&gt;"), "{html}");
        assert!(html.contains("&amp; &quot;q&quot;"), "{html}");
        assert!(!html.contains("href=\"javascript"), "{html}");
        assert!(!html.contains("href=\"https://e.test/?a=1&b"), "{html}");
        assert!(html.contains("<math"), "{html}");
        assert!(
            !html.contains("onerror") && !html.contains("<img"),
            "{html}"
        );
    }

    #[test]
    fn styled_projection_maps_runs_to_validated_inline_styles() {
        let doc = parse("a **b** *c* ~~d~~ `e` $a+b$", MarkupProfile::Inline);
        let (text, inline) = doc.styled_projection();
        assert_eq!(text, doc.visible_text());
        inline.validate(&text).unwrap();
        let styled = |style: fn(&crate::InlineTextStyle) -> bool| -> String {
            let chars: Vec<char> = text.chars().collect();
            inline
                .runs
                .iter()
                .filter(|run| style(&run.style))
                .map(|run| {
                    chars[run.start as usize..run.end as usize]
                        .iter()
                        .collect::<String>()
                })
                .collect()
        };
        assert_eq!(
            styled(|s| s.bold == Some(true)),
            "b",
            "{text:?} {inline:?} {doc:?}"
        );
        assert_eq!(styled(|s| s.strikethrough == Some(true)), "d");
        assert_eq!(styled(|s| s.font_family.is_some()), "e");
        assert!(styled(|s| s.italic == Some(true)).starts_with('c'));
        assert!(styled(|s| s.italic == Some(true)).contains("a+b"));
    }

    #[test]
    fn drawio_math_labels_map_to_markup_and_back() {
        let import = from_drawio_math_label("Area *x* = \\(r^{2}\\) and $$\\frac{a}{b}$$ costs $5");
        let source = import.source.unwrap();
        assert!(!import.ascii_math);
        let doc = parse(&source, MarkupProfile::Label);
        assert!(!doc.literal_fallback, "{source} {:?}", doc.diagnostics);
        assert_eq!(doc.runs.iter().filter(|run| run.style.math).count(), 2);
        assert!(doc.visible_text().starts_with("Area *x* = "), "{source}");
        assert!(doc.visible_text().ends_with(" costs $5"), "{source}");
        let lowered = drawio_label(&source, MarkupProfile::Label);
        assert_eq!(
            lowered.text,
            "Area *x* = \\(r^{2}\\) and $$\\frac{a}{b}$$ costs $5"
        );
        assert!(lowered.has_math && !lowered.plain_has_delimiters);
        assert!(
            lowered.formatting.runs.is_empty(),
            "{:?}",
            lowered.formatting
        );
        assert_eq!(
            from_drawio_math_label(&lowered.text).source.as_deref(),
            Some(source.as_str())
        );
    }

    #[test]
    fn drawio_math_import_keeps_ascii_math_unsupported_tex_and_plain_text() {
        assert_eq!(
            from_drawio_math_label("$5 and $6"),
            DrawioMathImport::default()
        );
        let ascii = from_drawio_math_label("`sum_(i=1)^n i`");
        assert!(ascii.ascii_math && ascii.source.is_none());
        let unsupported = from_drawio_math_label("\\(\\alpha\\)");
        assert!(unsupported.unsupported_tex && unsupported.source.is_none());
        let mixed = from_drawio_math_label("\\(\\alpha\\) and \\(x\\)");
        assert!(mixed.unsupported_tex);
        let mixed = mixed.source.unwrap();
        let doc = parse(&mixed, MarkupProfile::Label);
        assert_eq!(doc.visible_text(), "\\(\\alpha\\) and x");
        assert_eq!(
            drawio_label(&mixed, MarkupProfile::Label).text,
            "\\(\\alpha\\) and \\(x\\)"
        );
        // Hand-written TeX outside the subset still reaches draw.io's MathJax.
        let doc = parse("$\\alpha$", MarkupProfile::Label);
        assert!(
            doc.diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::MathUnsupportedCommand)
        );
        assert_eq!(
            drawio_label("$\\alpha$", MarkupProfile::Label).text,
            "\\(\\alpha\\)"
        );
        let multi = from_drawio_math_label("\\(a\nb\\) and \\(c\\)")
            .source
            .unwrap();
        assert_eq!(
            parse(&multi, MarkupProfile::Label)
                .runs
                .iter()
                .filter(|r| r.style.math)
                .count(),
            1
        );
        assert!(drawio_label("a \\$\\$ b", MarkupProfile::Label).plain_has_delimiters);
    }

    #[test]
    fn drawio_math_import_escaping_preserves_visible_text() {
        for plain in [
            "# h",
            "1. x",
            "- y",
            "a_b*c*[d](e) <f> `g`",
            "\\\\ ~~s~~ | !",
        ] {
            let label = format!("{plain} \\(x\\)");
            let source = from_drawio_math_label(&label).source.unwrap();
            let doc = parse(&source, MarkupProfile::Label);
            assert_eq!(doc.visible_text(), format!("{plain} x"), "{source}");
        }
    }

    #[test]
    fn wrap_selection_inserts_and_toggles_source_markers() {
        let (text, selection) = wrap_selection("make bold", 5..9, MarkupWrap::Strong);
        assert_eq!(text, "make **bold**");
        assert_eq!(selection, 7..11);
        let (text, selection) = wrap_selection(&text, selection, MarkupWrap::Strong);
        assert_eq!(text, "make bold");
        assert_eq!(selection, 5..9);
        let (text, selection) = wrap_selection("x", 1..1, MarkupWrap::Math);
        assert_eq!(text, "x$$");
        assert_eq!(selection, 2..2);
        let (text, _) = wrap_selection("a `b` c", 2..5, MarkupWrap::Code);
        assert_eq!(text, "a b c");
        let (text, _) = wrap_selection("née 😀", 4..5, MarkupWrap::Emphasis);
        assert_eq!(text, "née *😀*");
    }

    #[test]
    fn plain_board_label_edits_keep_markup_syntax_but_rich_edits_clear_it() {
        let mut object = crate::CanvasObject::shape(
            crate::ShapeKind::Rectangle,
            crate::Rect::from_min_size(crate::Vec2::ZERO, crate::Vec2::new(100.0, 60.0)),
        );
        object.label_syntax = Some(MarkupSyntax::gfm(MarkupProfile::Label));
        object.set_label_with_rich_text("**a**", None).unwrap();
        assert!(object.label_syntax.is_some());
        let mut rich = crate::InlineText::default();
        rich.update_range("plain", 0..5, |style| style.bold = Some(true))
            .unwrap();
        object
            .set_label_with_rich_text("plain", Some(rich))
            .unwrap();
        assert!(object.label_syntax.is_none());
    }

    #[test]
    fn inline_text_conversion_maps_gfm_styles_and_reports_loss() {
        let text = "Bold and *raw* $5 - italic";
        let mut formatting = crate::InlineText::default();
        formatting
            .update_range(text, 0..4, |style| style.bold = Some(true))
            .unwrap();
        formatting
            .update_range(text, 20..26, |style| style.italic = Some(true))
            .unwrap();
        let (source, lossy) = convert_inline_text(text, &formatting);
        assert!(!lossy);
        assert_eq!(source, "**Bold** and \\*raw\\* \\$5 - *italic*");
        let doc = parse(&source, MarkupProfile::Inline);
        assert!(!doc.literal_fallback, "{:?}", doc.diagnostics);
        assert_eq!(doc.visible_text(), text);
        assert!(
            doc.runs
                .iter()
                .any(|run| run.style.strong && run.text == "Bold")
        );
        assert!(
            doc.runs
                .iter()
                .any(|run| run.style.emphasis && run.text == "italic")
        );

        let mut underline = crate::InlineText::default();
        underline
            .update_range("under", 0..5, |style| style.underline = Some(true))
            .unwrap();
        assert_eq!(
            convert_inline_text("under", &underline),
            ("under".into(), true)
        );
        let (source, _) = convert_inline_text("- 1. # list", &crate::InlineText::default());
        let doc = parse(&source, MarkupProfile::Inline);
        assert!(!doc.literal_fallback);
        assert_eq!(doc.visible_text(), "- 1. # list");
    }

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
