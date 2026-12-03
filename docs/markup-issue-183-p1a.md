_Last updated: 2026-12-01 20:51:42 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Issue #183 P1a feasibility spike

Status: **accepted with explicit cuts.** This report records the P1a probes and
the implementation dispositions agreed for the continuation of issue #183. It
does not replace or modify the approved plan in `MARKUP-ISSUE-183.md`.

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
fallback. The production parser will first run a bounded source pre-scan for
footnote references and definitions and any other syntax discovered by the
generated source-ownership corpus. It masks the recognized unsupported source
with same-byte-width UTF-8 characters before parsing, then uses the unchanged
source offsets to restore literal source and map diagnostics. This preserves
offsets without trusting overlapping or missing parser events. The generated
source-ownership corpus is a required P1 test; a failure blocks the profile
using that syntax.

## Shaping-contract prototype

The existing string-only `TextMeasure` cannot satisfy the full retained shaping
contract on its own. The explicit cut is to implement a bounded run-based
measurement API that returns stable line breaks, baselines and link rectangles,
while keeping `TextMeasure` as a compatibility wrapper for all current callers.
Canvas and SVG/PDF will consume the same positioned result for the implemented
subset, with a parity fixture. Complex-script shaping and exact font parity
remain outside this preview and must not be claimed. The API and parity fixture
are required before P3 is considered complete.

## Math-font and layout spike

The repository has no bundled MATH-table font, and no font spike established
stretchy delimiters, operator limits, or `\mathbb`/`\mathcal` coverage. No new
MATH font will be bundled for this issue. The supported subset is cut to the
existing notes engine's proven grammar: glyphs, groups, `\frac`, and braced
scripts. P2 may add a simple vector radical only if its bounded layout and
regression tests pass; all other commands, including `\sqrt` if that proof
fails, render as literal source with a diagnostic. Display/inline sizing uses
the existing glyph measurement path. No general LaTeX or MATH-table behavior is
claimed.

## Phase disposition

P1a is **accepted with cuts**, not passed at the original breadth. The
footnote-like source-loss finding is assigned to the P1 pre-scan and
source-ownership property tests. The shaping subset and math subset are frozen
as above. P1 must prove the fallback; P3 must implement and test the retained
run-based shaper; P2 must enforce the restricted math grammar and preserve the
legacy equation behavior. Failure at any of those gates means the affected
syntax remains literal with a diagnostic and is not promoted as supported.

## Check run

`rtk cargo test -p thinoda-core --test markup_p1a_feasibility` — 4 passed.
`rtk cargo fmt --all -- --check` — passed.
`rtk cargo clippy --workspace --all-targets -- -D warnings` — passed.

## P2 implementation disposition

The markup-math grammar is restricted to the legacy engine's glyph, group,
fraction and braced-script language, with a separately bounded source budget
and a simple square-root glyph plus vector overbar. The legacy
`thinoda-math-v1` parser and its 512-byte / 128-node / depth-8 limits remain
unchanged. Commands outside this subset are literal source with a structured
diagnostic. MathML import/export is restricted to the same expression tree,
rejects unknown elements, attributes, DTDs and custom entities, and applies
pre-allocation limits. A conflicting TeX annotation loses to presentation
MathML and is reported. The parser/layout path is covered by core tests; it is
not yet connected to a canvas or export painter.

## P3 implementation status

The core exposes a retained run shaper with line baselines and link hit
rectangles. The canvas has a test-only painter proving it consumes positioned
runs without a second wrap pass. Both `EguiMeasure` and the SVG/PDF export
`ExportText` backend call the same core run-shaping function. A wrapped mixed
style fixture at 14 pt and 224 pt width is compared in each backend against the
shared `ApproxMeasure` layout: both produce the same two lines
(`alpha bravo charlie delta echo ` / `foxtrot golf hotel india juliet`) and
baselines within 2 pt. Exact egui galley-to-fontdb glyph bounds cannot be
compared in a headless cross-crate test, so this verifies the shared positioned
layout and line breaks rather than pixel-level font parity.

P3 now uses the shared shaper for topic-title geometry and production canvas
painting when syntax metadata is present. The canvas consumes positioned runs
without a second wrap pass; source containing math is conservatively painted as
literal source until the equation painter exists. A focused core test proves
that marked-up title geometry measures visible runs without rewriting source,
and the canvas painter fixture covers retained-run painting. This does not yet
cover all board-object labels (shape labels and primary connector labels now
paint retained runs; connector extra labels remain plain), SVG/PDF/PPTX visual
export, math-glyph painting, overflow behavior, or the plan's full 4%/2 pt
geometry tolerances. It is not general font parity.

## P4 persistence status

The source-first model now has optional syntax-only metadata on topic titles and
primary board-object labels. Validation checks the supported profile and
prevents combining markup with the mutually exclusive inline-formatting
metadata. Plain source mutators preserve syntax metadata; explicit rich-text
setters clear it. Native serialization selects format 58 and rejects markup
metadata in older native archives. Internal board clipboard payloads use the
assigned version 47; sheet and topic clipboard paths refuse markup rather than
silently dropping metadata. Non-native IO exports are also refused until their
renderers can consume retained markup runs.

Recovery round-trips the optional metadata through the existing legacy and
feature-selected workbook envelopes, both with and without pending ink; no
recovery version is changed. XMind retains the exact workbook in its existing
private snapshot, exports the unrendered title source publicly, and reports that
projection as a format loss. Topic and sheet clipboards continue to refuse
markup because no new versions were assigned. Other non-native exporters refuse
until their renderers support the retained markup layout.

P4 remains partial. A context-menu toggle now opts selected topic titles or
board-object labels into their `inline`/`label` syntax profiles and back to
literal plain text. The change is undoable, preserves the exact source, refuses
the toggle for locked board objects and for fields using mutually exclusive
inline formatting, and has focused app tests. This is only metadata control:
the authoring control is behind the `Markdown preview` settings flag (default
off), while already-authored supported topic markup continues to render when
the flag is off. There is not yet a source/preview editor or complete field
coverage. Additional connector labels and notes are not modeled, and unsupported
export paths continue to refuse or disclose loss.

### P4 completion (later commits)

- Undo/redo: enable/disable, source edits and the new **Convert formatting to
  Markdown** command each form one undoable edit (`edit_sheet`); app tests cover
  them. Conversion reports a toast when `InlineText` styling has no Markdown
  equivalent (font, colour, size overrides).
- Search/replace operate on source text (D17); replacing preserves syntax.
- Mutators: plain source edits keep syntax for titles, cards and board labels;
  rich-text setters clear it only when they actually store rich text. This
  fixed a defect where board-label commits dropped `label_syntax`.
- Mutual exclusivity with `InlineText` is enforced by validation and the
  toggle; conversion is the explicit bridge.
- Editing: markup fields use the plain source editor with Ctrl+B/I/E/M/D
  wrapping shortcuts. **Cut:** no clickable toolbar (a click would take focus
  and commit the inline editor); no separate equation-insert dialog — Ctrl+M
  wraps the selection as `$…$`, and unsupported LaTeX stays literal.
- Notes: `markdown-v2` is an explicit, undoable per-note opt-in from the notes
  inspector (D16). Existing `markdown-v1` notes never change meaning; edits keep
  the declared format. v2 notes are gated by native format 58, refused by the
  sheet/topic clipboards, preserved by the XMind private snapshot (reported as
  `MarkupExportedAsSource`) and do not block visual exports (notes are not
  drawn). **Cut:** the notes preview shows v2 math as source text; no notes
  math appendix in exports (D10).
- Help text and all 10 locale catalogs carry the new strings.

## P5 visual export status

The SVG renderer now emits positioned text runs for supported, non-math topic
title markup, using the retained core layout and escaping run text and font
families. SVG-backed PNG, JPEG, WebP, GIF, and PDF exports share this path.
Unsupported math remains literal in the model and visual export is refused;
markup on board objects is also refused rather than silently flattened.

Verification: `cargo test -p thinoda-io` passed (897 passed, 10 ignored) after
the initial P5 implementation; a focused format-signature test then passed for
SVG, PNG, JPEG, WebP, GIF, and PDF. Formatting and workspace Clippy passed for
the initial change; formatting and thinoda-io Clippy passed after the added
format coverage. The commits are `78cbab5` and `b7216d4`.

P5 is **partial**, not complete. This slice does not yet paint math glyphs,
render board-object markup, implement the PPTX text-run/freeform path, provide
an HTML+MathML clipboard projection, or prove print parity. It has no visual
snapshot or manual consumer validation. Supported visual exports cover topic
title runs only; unsupported content is guarded by refusal.

### P5 completion (later commits)

- `eb2cd19`: topic-title math is painted from the bounded equation engine in
  the shared core layout, the canvas, and SVG (and therefore PNG/JPEG/WebP/
  GIF/PDF). Math outside the frozen subset stays literal source with a
  diagnostic; export no longer refuses it.
- `7afc970`: board shape and connector primary labels with valid label syntax
  export their visible projection as styled runs (bold, italic, strike,
  underline for safe links, monospace code) through the shared label layout
  in SVG, raster, PDF and PowerPoint. PowerPoint topic titles with markup
  become editable text runs.
- HTML+MathML clipboard projection: board copies that contain markup append
  an inert `data-thinoda-markup-projection` section after the Thinoda marker.
  Text and attributes are escaped, links appear only for allow-listed
  destinations, and supported math becomes Presentation MathML with a TeX
  annotation. The section is dropped when it would exceed the HTML bound our
  own paste path accepts; the topic clipboard still refuses markup (P4).
- Print parity: printing rasterizes the same `render::svg` output as SVG
  export, so markup prints exactly like it exports; a test prints a markup
  board.

Cuts recorded for P5:

- Board-object label math and PowerPoint math are exported as italic linear
  source, not as math glyphs or PowerPoint equation shapes (D15 cut to
  source). There is no separate loss prompt because the source is kept
  verbatim and visible.
- Extra (secondary) connector labels never carry markup, so they are
  unaffected.
- No visual snapshot suite or manual consumer validation (Word/Outlook paste,
  PowerPoint rendering) was run.

## P6 interchange status

- XMind title policy (D7): XMind titles and markdown-v2 notes are written as
  their exact source text, so XMind shows literal markup; a private Thinoda
  snapshot keeps the syntax metadata so a Thinoda round trip restores it. The
  export discloses `MarkupExportedAsSource` before writing.
- Markdown, OPML, plain text, CSV, FreeMind, XMind Mark, MindManager (both
  variants), TextBundle, Word and Excel no longer refuse markup. They emit the
  exact source text after the shared loss preflight shows "Markup formatting
  exported as literal source text"; the low-level app save path fails closed
  without that consent.
- Markdown import of title markup (D14) keeps the default: imported titles
  stay plain text. No opt-in importer switch was added (cut; the default
  behavior is the contract default).
- draw.io (all variants) now accepts markup; see "P6 draw.io math" below. The
  owner approved the `math=1` work later in the session.
- FIM refuses markup, because it cannot carry provenance for the syntax
  metadata.

### P6 draw.io math (owner-approved)

- **Import (§11.1).** A page with `math="1"` sets the new optional
  `DrawioPagePassthrough.math` flag (skip-if-false; it raises the native
  requirement to format 58, never a new version). Unformatted object labels and
  topic titles whose `$$…$$` / `\(…\)` segments parse in the frozen equation
  subset become markup math (`$$…$$` / `$…$`, other text escaped so its visible
  text is unchanged) with `label`/`inline` syntax metadata; they are not kept
  as literal labels. The import confirmation shows "draw.io LaTeX math labels
  were imported as Markdown math…" and lists up to 8 page/label pairs; cell ids
  are logged (`log::warn!`).
- **Kept literal (with warning "Some draw.io math stayed literal text…").**
  AsciiMath (backtick) segments, TeX outside the frozen subset (e.g.
  `\alpha`, unbraced `r^2`; supported segments in the same label still
  convert), formatted HTML labels (D20), labels whose converted source would
  fall back, and additional connector labels (no syntax field). Currency
  `$5` and labels without delimiters never change; `math="0"` pages never
  interpret delimiters. Multiple pages keep independent flags.
- **Export (D21).** Markup labels are lowered: emphasis/strike/code/link become
  HTML runs (map topics now also export their rich runs), math becomes
  `\(…\)`/`$$…$$`. An imported math page keeps `math="1"` (idempotent round
  trip, tested). Other pages get `math="1"` only when they contain markup math
  and no plain label, zone name or extra connector label contains `$$`, `\(`,
  `\)` or a backtick; otherwise `math="0"` and the preflight discloses
  `DrawioMathLiteral` ("Math written as LaTeX text because other draw.io labels
  contain math delimiters").
- **Fixtures/tests.** `drawio/tests.rs`: LaTeX conversion with literal and
  entity-encoded `$`, currency and plain labels; AsciiMath, unsupported TeX and
  rich-HTML literal cases; `math="0"`; per-page flags; import→export→import
  idempotence; D21 both branches; native round trip of the flag. Core unit
  tests cover segment mapping and escaping.
- **Gaps.** Rendering in real draw.io (MathJax) was not run. A plain label
  with delimiters added later to an imported math page is interpreted by
  draw.io as math (the page flag is kept for idempotence). Extra connector
  labels stay literal. The html=0 / entity opt-out heuristics of draw.io are
  not emulated beyond entity decoding.

## P7 secondary surfaces status

- **Relationship and boundary labels.** `Relationship.title_syntax` and
  `Boundary.title_syntax` (optional, `Inline` profile only, validated in
  `Sheet::validate` and by `set_relationship_title_syntax` /
  `set_boundary_title_syntax`) join `Sheet::has_text_markup`, so they inherit
  the P4 persistence matrix unchanged: native format 58, board clipboard 47,
  XMind source + private snapshot (round-trip tested), source-with-consent text
  formats (`MarkupExportedAsSource` counts labels), draw.io lowering to plain
  text/TeX, and FIM refusal.
  Canvas, SVG/raster/PDF/print and PPTX paint the visible projection
  (`display_title`, escaped) at the existing single-line label metrics; the
  label is plain-styled (no bold/italic runs) because relationship/boundary
  labels have no rich-run renderer. Math in these labels shows its linear source.
- **Editing.** The relationship panel has an undoable "Markdown" toggle. The app
  has no boundary-title editor at all, so boundary markup is reachable only
  through files/clipboard (gap; no new UI added in #183).
- **Table cells (D4).** Scene-table cells are canvas objects, so cell markup uses
  the object `label` profile and existing object label toggle/rendering (the
  contract proposed `inline`; `label` is kept for consistency with every other
  board object). Column/row tracks are explicit sizes and are not text-measured,
  so markup never changes column sizing (tested); overflow clips as for plain
  labels.
- **Summary labels.** Summaries are ordinary topics and already carry P4 title
  markup.

## P8 status and conformance review

- **Documentation.** README, `docs/ARCHITECTURE.md`, the user guide and the
  in-app help gained narrow markup sections (preview limits, frozen math
  subset, literal fallback, interchange behavior).
- **Localization.** Every new UI, warning and loss string has entries for all
  10 locales (DE table, `locales.txt`, `pt-BR.txt`); the existing completeness
  tests pass.
- **Accessibility.** AccessKit exposes the visible projection (not the source)
  for markup topics and board labels; tests in `board_tests.rs` and
  `outliner_toolbar.rs`.
- **Benchmark.** `docs/benchmarks/markup-issue-183.md` from
  `crates/thinoda-core/tests/markup_bench.rs` (parse/projection/shaping on
  large documents). No egui first-paint benchmark (gap).
- **Fuzzing.** `fuzz/fuzz_targets/markup.rs` was added. libFuzzer does not link
  on Windows MSVC here, so the portable smoke test
  `crates/thinoda-core/tests/markup_fuzz_smoke.rs` (bounded random inputs:
  no panics, projection invariants) runs in the normal test suite. The ≥1 h
  soak was **not run**.
- **Opt-in.** Markup is opt-in per field (syntax metadata); there is no
  compile-time feature flag. Plain-text documents keep their old format version.
- **Web/wasm.** Not verified in this session.

### Conformance against `MARKUP-ISSUE-183.md`

Met: bounded parser and projections (P1), frozen math subset with literal
fallback and diagnostics (P2), run shaping parity (P3), persistence matrix with
format 58 / board clipboard 47 only (P4), visual exports and print parity (P5),
interchange with loss consent including draw.io math (P6), secondary surfaces
(P7), docs/i18n/AccessKit/benchmark/fuzz smoke (P8).

Known gaps (recorded, not blocking):

- No golden visual snapshot tests for rendered markup; parity is asserted on
  shaped runs and exported text.
- Relationship/boundary labels render plain-styled; no boundary-title editor.
- Board-object math and PPTX math are written as source text (with consent).
- Table cells use the `label` profile instead of the proposed `inline` (D4).
- Markdown title import (D14) has no opt-in switch.
- draw.io: real rendering check not run; extra connector labels stay literal;
  imported math pages keep `math="1"` after edits.
- No egui first-paint benchmark; fuzz soak and web/wasm checks not run.
