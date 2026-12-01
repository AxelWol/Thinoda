# Issue #183 P1a feasibility spike

Status: **blocked; no production markup behavior is implemented.** This report
records the P1a probes run before production changes. It does not replace or
modify the approved plan in `MARKUP-ISSUE-183.md`.

## Parser literal-fallback probe

The test-only probe in
`crates/thinoda-core/tests/markup_p1a_feasibility.rs` exercises pulldown-cmark
0.13 with extension flags disabled.

| Case | Result | Evidence |
|---|---|---|
| Table syntax with tables disabled | Pass: pipe-delimited source remains emitted as text and no table events are produced. | `disabled_tables_stay_literal_but_footnote_like_references_are_consumed` |
| Footnote-like reference syntax with footnotes disabled | **Fail against the literal-fallback contract:** pulldown-cmark consumes `note[^1]` and `[^1]: footnote` as reference syntax, so the reference markers are not present in emitted text. | Same test |
| CRLF, entities, escapes and non-BMP source ranges | Pass for UTF-8-boundary-safe event ranges and expected visible text in this corpus. This does not prove complete source ownership. | `source_ranges_are_utf8_boundaries_for_crlf_entities_escapes_and_non_bmp_text` |
| Nested unsupported container | Partial: the heading start event identifies the marker and nested emphasis content is emitted. A complete container source range and lossless subtree restoration have not been proven. | `nested_unsupported_containers_can_be_located_as_source_ranges` |
| Disabled math and currency delimiters | Pass for the tested case: math is literal when disabled; with math enabled `$5 and $10` stays ordinary text and `$x$` is recognized as inline math. | `disabled_math_keeps_dollar_delimiters_literal_and_currency_stays_text` |

Conclusion: configuring parser extensions alone cannot guarantee literal
fallback. A production parser needs a bounded source pre-scan/source-ownership
strategy for syntax that pulldown-cmark consumes even when the corresponding
extension is disabled. The required generated source-ownership property test
has not been implemented; this spike is not sufficient to freeze §5.

## Shaping-contract prototype

**Not passed / not run.** The current `TextMeasure` interface measures a string
at a width; it does not retain shaped mixed-style runs, line breaks, baselines,
or link hit rectangles. No prototype or canvas/export parity fixture was added.
P1a's shaping contract is therefore not established, and P3 must not begin.

## Math-font and layout spike

**Not passed / not run.** The existing notes equation engine is limited to
glyphs, groups, fractions and scripts. The bundled export font database
contains Ubuntu and Hack fallbacks, not a MATH-table font. No native, web, or
SVG proof was run for stretchy delimiters, radicals, operator limits, or
`\mathbb`/`\mathcal` coverage. The expanded math subset and font decision are
not frozen; P2 must not begin.

## Phase disposition

P1a is **blocked**, not accepted. The parser probe found a concrete source-loss
case, and the shaping and font spikes remain unproven. Consequently P1–P8 were
not started. In particular, no syntax metadata, persisted fields, editor
behavior, export mapping, or `markdown-v2` notes format is being claimed.
Resume only after the P1a gate is resolved with a source-ownership approach and
written shaping/math spike dispositions (including an explicit supported-subset
cut where the required proofs cannot be made).

## Check run

`rtk cargo test -p thinoda-core --test markup_p1a_feasibility` — 4 passed.
