//! Lossless versioned note sources and bounded, non-mutating Markdown projections.

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

/// Versioned source syntax. Unknown versions are rejected rather than reinterpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteFormat {
    #[serde(rename = "markdown-v1")]
    MarkdownV1,
    /// Opt-in successor of `markdown-v1` that additionally interprets `$…$`
    /// and `$$…$$` as math. Existing `markdown-v1` notes never change meaning.
    #[serde(rename = "markdown-v2")]
    MarkdownV2,
}

/// Legacy strings remain literal; explicit formatting uses a versioned envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum NoteContent {
    Plain(String),
    Formatted { format: NoteFormat, source: String },
}

impl NoteContent {
    pub fn markdown(source: String) -> Self {
        Self::Formatted {
            format: NoteFormat::MarkdownV1,
            source,
        }
    }

    /// A Markdown note whose `$…$` spans are math (explicit opt-in, D16).
    pub fn markdown_v2(source: String) -> Self {
        Self::Formatted {
            format: NoteFormat::MarkdownV2,
            source,
        }
    }

    pub fn is_markdown(&self) -> bool {
        matches!(self, Self::Formatted { .. })
    }

    pub fn format(&self) -> Option<NoteFormat> {
        match self {
            Self::Plain(_) => None,
            Self::Formatted { format, .. } => Some(*format),
        }
    }

    /// Whether this note opted into `markdown-v2` math.
    pub fn is_markdown_v2(&self) -> bool {
        self.format() == Some(NoteFormat::MarkdownV2)
    }

    /// Editing the source never silently changes its declared syntax.
    pub fn with_source(&self, source: String) -> Self {
        match self {
            Self::Plain(_) => Self::Plain(source),
            Self::Formatted { format, .. } => Self::Formatted {
                format: *format,
                source,
            },
        }
    }
}

impl From<String> for NoteContent {
    fn from(source: String) -> Self {
        Self::Plain(source)
    }
}

impl From<&str> for NoteContent {
    fn from(source: &str) -> Self {
        Self::Plain(source.to_owned())
    }
}

impl std::ops::Deref for NoteContent {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Plain(source) | Self::Formatted { source, .. } => source,
        }
    }
}

impl std::fmt::Display for NoteContent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self)
    }
}

pub fn has_formatted_notes(book: &crate::Workbook) -> bool {
    book.sheets.iter().any(|sheet| {
        sheet
            .topics
            .values()
            .any(|topic| topic.notes.as_ref().is_some_and(NoteContent::is_markdown))
    })
}

/// Whether a sheet contains `markdown-v2` notes (native format 58 and later).
pub fn sheet_has_markdown_v2_notes(sheet: &crate::Sheet) -> bool {
    sheet.topics.values().any(|topic| {
        topic
            .notes
            .as_ref()
            .is_some_and(NoteContent::is_markdown_v2)
    })
}

pub const MAX_PROJECTION_BYTES: usize = 16 * 1024;
pub const MAX_PROJECTION_EVENTS: usize = 2048;
pub const MAX_PROJECTION_DEPTH: usize = 32;

const OPTIONS: pulldown_cmark::Options = pulldown_cmark::Options::ENABLE_TABLES
    .union(pulldown_cmark::Options::ENABLE_STRIKETHROUGH)
    .union(pulldown_cmark::Options::ENABLE_TASKLISTS)
    .union(pulldown_cmark::Options::ENABLE_FOOTNOTES);
const V2_OPTIONS: pulldown_cmark::Options = OPTIONS.union(pulldown_cmark::Options::ENABLE_MATH);

/// Plain projection honouring the note's declared format: `markdown-v2` keeps
/// math source as text, `markdown-v1` and plain notes behave exactly as before.
pub fn note_plain_text_projection(note: &NoteContent) -> Option<String> {
    match note {
        NoteContent::Plain(source) => Some(source.clone()),
        NoteContent::Formatted {
            format: NoteFormat::MarkdownV1,
            source,
        } => plain_text_projection(source),
        NoteContent::Formatted {
            format: NoteFormat::MarkdownV2,
            source,
        } => projection_with(source, V2_OPTIONS),
    }
}

/// Returns visible note text for search/copy, or `None` when a safe bounded
/// projection is unavailable. The original source is never altered.
pub fn plain_text_projection(source: &str) -> Option<String> {
    projection_with(source, OPTIONS)
}

fn projection_with(source: &str, options: pulldown_cmark::Options) -> Option<String> {
    check_projection_bounds(source)?;

    let mut output = String::new();
    let newline = |output: &mut String| {
        while output.ends_with('\t') {
            output.pop();
        }
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
    };
    for event in Parser::new_ext(source, options) {
        match event {
            Event::Text(text)
            | Event::Code(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => output.push_str(&text),
            Event::SoftBreak | Event::HardBreak => output.push('\n'),
            Event::Start(
                Tag::Paragraph
                | Tag::Heading { .. }
                | Tag::Item
                | Tag::CodeBlock(_)
                | Tag::BlockQuote(_),
            ) => newline(&mut output),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_)
                | TagEnd::TableRow
                | TagEnd::TableHead
                | TagEnd::Table,
            )
            | Event::Rule => newline(&mut output),
            Event::End(TagEnd::TableCell) => output.push('\t'),
            Event::TaskListMarker(checked) => {
                output.push_str(if checked { "[x] " } else { "[ ] " });
            }
            Event::FootnoteReference(name) => {
                output.push('[');
                output.push_str(&name);
                output.push(']');
            }
            Event::Start(Tag::FootnoteDefinition(name)) => {
                newline(&mut output);
                output.push('[');
                output.push_str(&name);
                output.push_str("] ");
            }
            _ => {}
        }
    }
    Some(output.trim_end_matches(['\n', '\t']).to_owned())
}

fn check_projection_bounds(source: &str) -> Option<()> {
    if source.len() > MAX_PROJECTION_BYTES {
        return None;
    }
    let mut depth = 0usize;
    for (count, event) in Parser::new_ext(source, OPTIONS).enumerate() {
        if count >= MAX_PROJECTION_EVENTS {
            return None;
        }
        match event {
            Event::Start(_) => {
                depth += 1;
                if depth > MAX_PROJECTION_DEPTH {
                    return None;
                }
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }

    Some(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteExportError {
    Limit,
    Unsupported,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoteRunStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRun {
    pub text: String,
    pub style: NoteRunStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteListPosition {
    pub list: usize,
    pub depth: usize,
    /// Continuation paragraphs retain indentation, but never repeat the marker.
    pub marker: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteParagraph {
    pub runs: Vec<NoteRun>,
    pub list: Option<NoteListPosition>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteDocument {
    pub paragraphs: Vec<NoteParagraph>,
    /// One independent counter per list; `None` represents an unordered list.
    pub lists: Vec<Option<u32>>,
}

/// Derives the bounded Word-compatible subset without altering the stored source.
/// Links, images, HTML and unsupported blocks fail explicitly, never flatten silently.
pub fn formatted_document(source: &str) -> Result<NoteDocument, NoteExportError> {
    check_projection_bounds(source).ok_or(NoteExportError::Limit)?;
    if source
        .chars()
        .any(|c| c < ' ' && !matches!(c, '\t' | '\r' | '\n'))
        || source.contains(['\u{fffe}', '\u{ffff}'])
    {
        return Err(NoteExportError::Unsupported);
    }
    let mut document = NoteDocument::default();
    let mut paragraph: Option<NoteParagraph> = None;
    let mut lists: Vec<(usize, bool)> = Vec::new();
    let mut style = NoteRunStyle::default();
    let mut emphasis = 0usize;
    let mut strong = 0usize;
    let mut strike = 0usize;

    fn begin(paragraph: &mut Option<NoteParagraph>, lists: &mut [(usize, bool)]) {
        if paragraph.is_none() {
            let depth = lists.len();
            let list = lists.last_mut().map(|(list, pending)| {
                let position = NoteListPosition {
                    list: *list,
                    depth,
                    marker: *pending,
                };
                *pending = false;
                position
            });
            *paragraph = Some(NoteParagraph {
                runs: Vec::new(),
                list,
            });
        }
    }
    fn finish(document: &mut NoteDocument, paragraph: &mut Option<NoteParagraph>) {
        if let Some(paragraph) = paragraph.take() {
            document.paragraphs.push(paragraph);
        }
    }

    for event in Parser::new_ext(source, OPTIONS) {
        match event {
            Event::Start(Tag::Paragraph) => {
                finish(&mut document, &mut paragraph);
                begin(&mut paragraph, &mut lists);
            }
            Event::End(TagEnd::Paragraph) => finish(&mut document, &mut paragraph),
            Event::Start(Tag::List(start)) => {
                if lists.last().is_some_and(|(_, pending)| *pending) {
                    begin(&mut paragraph, &mut lists);
                }
                finish(&mut document, &mut paragraph);
                if lists.len() >= 9 {
                    return Err(NoteExportError::Limit);
                }
                let start = start
                    .map(|start| {
                        u32::try_from(start)
                            .ok()
                            .filter(|value| *value <= i32::MAX as u32)
                            .ok_or(NoteExportError::Limit)
                    })
                    .transpose()?;
                let id = document.lists.len();
                document.lists.push(start);
                lists.push((id, false));
            }
            Event::End(TagEnd::List(_)) => {
                finish(&mut document, &mut paragraph);
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                finish(&mut document, &mut paragraph);
                if let Some((_, pending)) = lists.last_mut() {
                    *pending = true;
                }
            }
            Event::End(TagEnd::Item) => {
                if lists.last().is_some_and(|(_, pending)| *pending) {
                    begin(&mut paragraph, &mut lists);
                }
                finish(&mut document, &mut paragraph);
            }
            Event::Start(Tag::Emphasis) => emphasis += 1,
            Event::End(TagEnd::Emphasis) => emphasis -= 1,
            Event::Start(Tag::Strong) => strong += 1,
            Event::End(TagEnd::Strong) => strong -= 1,
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike -= 1,
            event @ (Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak) => {
                begin(&mut paragraph, &mut lists);
                style.bold = strong > 0;
                style.italic = emphasis > 0;
                style.strike = strike > 0;
                style.code = matches!(event, Event::Code(_));
                let text = match event {
                    Event::Text(text) | Event::Code(text) => text.into_string(),
                    Event::SoftBreak => " ".into(),
                    Event::HardBreak => "\n".into(),
                    _ => unreachable!(),
                };
                paragraph
                    .as_mut()
                    .unwrap()
                    .runs
                    .push(NoteRun { text, style });
            }
            _ => return Err(NoteExportError::Unsupported),
        }
    }
    finish(&mut document, &mut paragraph);
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatted_document_retains_nested_styles_unicode_and_literal_code() {
        let document = formatted_document(
            "Plain **bold *café*** ~~old~~ `*literal*`\nnext  \nlast &amp; &lt;tag&gt;",
        )
        .unwrap();
        assert_eq!(document.paragraphs.len(), 1);
        assert!(document.lists.is_empty());
        let runs = &document.paragraphs[0].runs;
        assert!(
            runs.iter()
                .any(|run| run.text == "bold " && run.style.bold && !run.style.italic)
        );
        assert!(
            runs.iter()
                .any(|run| run.text == "café" && run.style.bold && run.style.italic)
        );
        assert!(runs.iter().any(|run| run.text == "old" && run.style.strike));
        assert!(
            runs.iter()
                .any(|run| run.text == "*literal*" && run.style.code && !run.style.italic)
        );
        assert_eq!(
            runs.iter().map(|run| run.text.as_str()).collect::<String>(),
            "Plain bold café old *literal* next\nlast & <tag>"
        );
    }

    #[test]
    fn formatted_document_tracks_tight_loose_nested_lists_and_restarts() {
        let document = formatted_document("3. **First**\n\n   Second paragraph\n\n   - 日本語\n   - Nested\n\n4. Last\n\nOutside\n\n7. Restart").unwrap();
        assert_eq!(document.lists, vec![Some(3), None, Some(7)]);
        let paragraphs = &document.paragraphs;
        let positions: Vec<_> = paragraphs.iter().map(|p| p.list).collect();
        assert_eq!(
            positions,
            vec![
                Some(NoteListPosition {
                    list: 0,
                    depth: 1,
                    marker: true
                }),
                Some(NoteListPosition {
                    list: 0,
                    depth: 1,
                    marker: false
                }),
                Some(NoteListPosition {
                    list: 1,
                    depth: 2,
                    marker: true
                }),
                Some(NoteListPosition {
                    list: 1,
                    depth: 2,
                    marker: true
                }),
                Some(NoteListPosition {
                    list: 0,
                    depth: 1,
                    marker: true
                }),
                None,
                Some(NoteListPosition {
                    list: 2,
                    depth: 1,
                    marker: true
                }),
            ]
        );
        let empty = formatted_document("-\n-\n").unwrap();
        assert_eq!(empty.paragraphs.len(), 2);
        assert!(
            empty
                .paragraphs
                .iter()
                .all(|p| p.list.unwrap().marker && p.runs.is_empty())
        );
    }

    #[test]
    fn formatted_document_rejects_unsupported_content_without_a_partial_result() {
        for source in [
            "Valid **prefix**\n\n[link](https://example.invalid)",
            "![alt](file:///private.png)",
            "<script>inert</script>",
            "# heading",
            "> quotation",
            "---",
            "```rust\ncode\n```",
            "| A | B |\n| - | - |\n| 1 | 2 |",
            "- [x] task",
            "A[^1]\n\n[^1]: footnote",
            "invalid \u{1} control",
            "invalid \u{fffe}",
        ] {
            assert_eq!(
                formatted_document(source),
                Err(NoteExportError::Unsupported),
                "{source:?}"
            );
        }
        assert!(formatted_document(r"\*literal\* &lt;tag&gt;").is_ok());
    }

    #[test]
    fn formatted_document_enforces_exact_shared_bounds_and_list_depth() {
        assert!(formatted_document(&"x".repeat(MAX_PROJECTION_BYTES)).is_ok());
        for source in [
            "x".repeat(MAX_PROJECTION_BYTES + 1),
            "*a* ".repeat(MAX_PROJECTION_EVENTS),
            "> ".repeat(MAX_PROJECTION_DEPTH + 1),
            (0..10)
                .map(|depth| format!("{}- item\n", "  ".repeat(depth)))
                .collect(),
        ] {
            assert_eq!(formatted_document(&source), Err(NoteExportError::Limit));
        }
        assert!(
            formatted_document(
                &(0..9)
                    .map(|depth| format!("{}- item\n", "  ".repeat(depth)))
                    .collect::<String>()
            )
            .is_ok()
        );
    }

    #[test]
    fn legacy_notes_stay_strings_and_formatted_sources_are_versioned() {
        let source = "**literal**\r\n\n日本語 <tag> [label](file:///private)";
        let legacy: NoteContent =
            serde_json::from_str(&serde_json::to_string(source).unwrap()).unwrap();
        assert_eq!(legacy, NoteContent::Plain(source.into()));
        assert_eq!(serde_json::to_value(&legacy).unwrap(), source);
        let formatted = NoteContent::markdown(source.into());
        assert_eq!(
            serde_json::to_value(&formatted).unwrap(),
            serde_json::json!({"format": "markdown-v1", "source": source})
        );
        assert_eq!(
            serde_json::from_value::<NoteContent>(serde_json::to_value(&formatted).unwrap())
                .unwrap(),
            formatted
        );
        for invalid in [
            serde_json::json!({"format": "markdown-v3", "source": source}),
            serde_json::json!({"format": "markdown-v1"}),
            serde_json::json!({"format": "markdown-v1", "source": source, "unknown": true}),
        ] {
            assert!(serde_json::from_value::<NoteContent>(invalid).is_err());
        }
    }

    #[test]
    fn markdown_v2_is_explicit_preserved_on_edit_and_projects_math_as_source() {
        let v2 = NoteContent::markdown_v2("Area $\\pi r^2$ **big**".into());
        assert_eq!(
            serde_json::to_value(&v2).unwrap(),
            serde_json::json!({"format": "markdown-v2", "source": "Area $\\pi r^2$ **big**"})
        );
        assert_eq!(
            serde_json::from_value::<NoteContent>(serde_json::to_value(&v2).unwrap()).unwrap(),
            v2
        );
        assert!(v2.is_markdown() && v2.is_markdown_v2());
        assert!(v2.with_source("x".into()).is_markdown_v2());
        assert_eq!(
            note_plain_text_projection(&v2).as_deref(),
            Some("Area \\pi r^2 big")
        );
        // v1 never reinterprets dollars.
        let v1 = NoteContent::markdown("Cost $5 and $6".into());
        assert_eq!(
            note_plain_text_projection(&v1).as_deref(),
            Some("Cost $5 and $6")
        );

        let mut doc = crate::Document::new(crate::Workbook::default());
        let root = doc.sheet().root;
        assert!(!doc.sheet().has_text_markup());
        doc.edit_sheet("Plain", |sheet| sheet.set_notes(root, Some("$x$".into())))
            .unwrap();
        assert!(
            doc.edit_sheet("Upgrade plain", |sheet| {
                sheet.set_note_format(root, NoteFormat::MarkdownV2)
            })
            .is_err()
        );
        doc.edit_sheet("Format", |sheet| {
            sheet.set_markdown_notes(root, Some("$x$".into()))
        })
        .unwrap();
        doc.edit_sheet("Enable math", |sheet| {
            sheet.set_note_format(root, NoteFormat::MarkdownV2)
        })
        .unwrap();
        assert!(doc.sheet().has_text_markup());
        doc.edit_sheet("Edit", |sheet| {
            sheet.set_markdown_notes(root, Some("$y$".into()))
        })
        .unwrap();
        assert!(
            doc.sheet()
                .root_topic()
                .notes
                .as_ref()
                .unwrap()
                .is_markdown_v2()
        );
        assert!(doc.undo() && doc.undo());
        assert!(!doc.sheet().has_text_markup());
        assert!(doc.redo());
        assert!(doc.sheet().has_text_markup());
    }

    #[test]
    fn editing_deleting_undo_and_clipboard_preserve_explicit_format() {
        let mut doc = crate::Document::new(crate::Workbook::default());
        let root = doc.sheet().root;
        doc.edit_sheet("Plain note", |sheet| {
            sheet.set_notes(root, Some("**literal**".into()))
        })
        .unwrap();
        assert!(
            !doc.sheet()
                .root_topic()
                .notes
                .as_ref()
                .unwrap()
                .is_markdown()
        );
        doc.edit_sheet("Format note", |sheet| {
            sheet.set_markdown_notes(root, Some("**café**".into()))
        })
        .unwrap();
        doc.edit_sheet("Edit source", |sheet| {
            sheet.set_notes(root, Some("*日本語*".into()))
        })
        .unwrap();
        let sheet = doc.sheet().clone();
        let encoded = crate::clipboard::encode_sheet(&sheet).unwrap();
        assert!(encoded.starts_with("THINODA-SHEET-3\n"));
        assert_eq!(crate::clipboard::decode_sheet(&encoded).unwrap(), sheet);
        assert_eq!(
            crate::clipboard::decode_sheet(&encoded.replacen('\n', "\r\n", 1)).unwrap(),
            sheet
        );
        assert!(
            crate::clipboard::decode_sheet(&encoded.replacen(
                "THINODA-SHEET-3",
                "THINODA-SHEET-2",
                1
            ))
            .is_err()
        );
        let outline = crate::outline::to_outline(&sheet, root);
        assert_eq!(
            crate::outline::sheet_from_outline("Copy", &outline)
                .root_topic()
                .notes,
            sheet.root_topic().notes
        );
        let payload = crate::clipboard::copy_topics(&sheet, &[root])
            .unwrap()
            .unwrap();
        assert_eq!(
            payload.subtrees[0]
                .topics
                .iter()
                .find(|topic| topic.id == root)
                .unwrap()
                .notes,
            sheet.root_topic().notes
        );
        let mut destination = crate::Sheet::new("Destination", "Root");
        let pasted = destination
            .paste(destination.root, &payload.subtrees)
            .unwrap();
        assert_eq!(
            destination.topic(pasted[0]).unwrap().notes,
            sheet.root_topic().notes
        );
        doc.edit_sheet("Delete note", |sheet| sheet.set_notes(root, None))
            .unwrap();
        assert!(doc.sheet().root_topic().notes.is_none());
        doc.undo();
        assert_eq!(doc.sheet().root_topic().notes, sheet.root_topic().notes);
        doc.undo();
        assert_eq!(doc.sheet().root_topic().notes.as_deref(), Some("**café**"));
        doc.undo();
        assert_eq!(doc.sheet().root_topic().notes, Some("**literal**".into()));
        doc.redo();
        assert!(
            doc.sheet()
                .root_topic()
                .notes
                .as_ref()
                .unwrap()
                .is_markdown()
        );
    }

    #[test]
    fn projection_keeps_visible_unicode_code_lists_and_table_boundaries() {
        assert_eq!(
            plain_text_projection("# Café\n\n**Bold** and *日本語* `a*b`\n\n- One\n- Two\n\n[Label](https://example.invalid/private) ![Alt](file:///private.png)\n\n```text\ncode\nline\n```").as_deref(),
            Some("Café\nBold and 日本語 a*b\nOne\nTwo\nLabel Alt\ncode\nline")
        );
        assert_eq!(
            plain_text_projection("- [x] Done\n- [ ] Pending\n\n| A | B |\n| - | - |\n| 1 | 2 |")
                .as_deref(),
            Some("[x] Done\n[ ] Pending\nA\tB\n1\t2")
        );
        assert_eq!(
            plain_text_projection("first  \nsecond\nthird").as_deref(),
            Some("first\nsecond\nthird")
        );
    }

    #[test]
    fn bounds_reject_projection_without_truncating_or_mutating_source() {
        assert!(plain_text_projection(&"x".repeat(MAX_PROJECTION_BYTES)).is_some());
        assert!(plain_text_projection(&"x".repeat(MAX_PROJECTION_BYTES + 1)).is_none());
        assert!(plain_text_projection(&"> ".repeat(MAX_PROJECTION_DEPTH + 1)).is_none());
        assert!(plain_text_projection(&"*a* ".repeat(MAX_PROJECTION_EVENTS)).is_none());
        let source =
            "<script>literal only</script>\n\n$not rendered math$\n\n<!-- literal comment -->";
        assert_eq!(
            plain_text_projection(source).as_deref(),
            Some("<script>literal only</script>\n$not rendered math$\n<!-- literal comment -->")
        );
        assert_eq!(plain_text_projection(""), Some(String::new()));
    }
}
