//! P1a feasibility probes for issue #183.
//!
//! These tests intentionally exercise pulldown-cmark directly. They are a spike,
//! not the production markup parser or a promise that a surface supports a
//! construct.

use pulldown_cmark::{Event, Options, Parser, Tag};

fn events(source: &str, options: Options) -> Vec<(Event<'_>, std::ops::Range<usize>)> {
    Parser::new_ext(source, options)
        .into_offset_iter()
        .collect()
}

fn emitted_text(source: &str, options: Options) -> String {
    events(source, options)
        .into_iter()
        .filter_map(|(event, _)| match event {
            Event::Text(text)
            | Event::Code(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => Some(text.to_string()),
            Event::SoftBreak | Event::HardBreak => Some("\n".to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn disabled_tables_stay_literal_but_footnote_like_references_are_consumed() {
    let source = "| a | b |\r\n| - | - |\r\n| c | d |\r\n\r\nnote[^1]\r\n\r\n[^1]: footnote";
    let parsed = events(source, Options::empty());

    assert!(!parsed.iter().any(|(event, _)| matches!(
        event,
        Event::Start(
            Tag::Table(_)
                | Tag::TableHead
                | Tag::TableRow
                | Tag::TableCell
                | Tag::FootnoteDefinition(_)
        )
    )));
    let visible = emitted_text(source, Options::empty());
    assert!(visible.contains("| a | b |"));
    // Despite footnotes being disabled, the reference-like syntax is consumed
    // by the parser and omitted from visible events. A production fallback
    // must recover such source before it delegates to pulldown-cmark.
    assert!(!visible.contains("[^1]"));
    assert!(!visible.contains("[^1]: footnote"));
}

#[test]
fn source_ranges_are_utf8_boundaries_for_crlf_entities_escapes_and_non_bmp_text() {
    let source = "😀 &amp; \\*x\\*\r\n> nested **bold**\r\n";
    for (_, range) in events(source, Options::empty()) {
        assert!(source.is_char_boundary(range.start), "{range:?}");
        assert!(source.is_char_boundary(range.end), "{range:?}");
        assert!(range.start <= range.end);
        assert!(range.end <= source.len());
    }

    let visible = emitted_text(source, Options::empty());
    assert!(visible.contains("😀 & *x*"));
    assert!(visible.contains("bold"));
}

#[test]
fn disabled_math_keeps_dollar_delimiters_literal_and_currency_stays_text() {
    let source = "cost $5 and $10; formula $x$";
    let literal = events(source, Options::empty());
    assert!(
        !literal
            .iter()
            .any(|(event, _)| matches!(event, Event::InlineMath(_) | Event::DisplayMath(_)))
    );
    assert!(emitted_text(source, Options::empty()).contains("$x$"));

    let math = events(source, Options::ENABLE_MATH);
    assert!(
        math.iter()
            .any(|(event, _)| matches!(event, Event::InlineMath(value) if value.as_ref() == "x"))
    );
    assert!(emitted_text(source, Options::ENABLE_MATH).contains("cost $5 and $10; formula x"));
}

#[test]
fn nested_unsupported_containers_can_be_located_as_source_ranges() {
    let source = "# heading with **nested emphasis**\r\n";
    let parsed = events(source, Options::ENABLE_STRIKETHROUGH);

    let heading_marker = source.find('#').unwrap();
    assert!(parsed.iter().any(|(event, range)| {
        matches!(event, Event::Start(Tag::Heading { .. }))
            && range.start <= heading_marker
            && range.end > heading_marker
    }));
    assert!(
        parsed.iter().any(
            |(event, _)| matches!(event, Event::Text(text) if text.contains("nested emphasis"))
        )
    );
}
