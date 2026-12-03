_Last updated: 2026-12-01 10:30:52 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Markup for map and board text — concept, plan and QA contract (issue #183)

Status: **concept and plan only (branch state).** Nothing described as "target",
"planned" or "phase" below is implemented or released. Current shipped behavior is
described only in §2 and in the user README. This document must not be cited as
evidence that GitHub Markdown, LaTeX or MathML rendering exists in Thinoda.

Issue #183 asks for GitHub Markdown, MathML and LaTeX in "all text which can be
added to objects and shapes on boards and maps", plus tests, documentation,
README and built-in help updates, and a rubber-duck review of concept and plan.
This document is the contract that later implementation slices must satisfy. It
intentionally narrows "full" support into explicit, bounded, testable profiles,
because Thinoda's existing guarantees (lossless source, inert rendering, offline
operation, versioned persistence, draw.io/XMind compatibility) outrank breadth.

Contents: 1 goals · 2 current-state evidence · 3 external references ·
4 architecture · 5 syntax profiles · 6 text surfaces · 7 math · 8 persistence ·
9 rendering, layout and limits · 10 editing · 11 interchange and export ·
12 security · 13 accessibility and localization · 14 diagnostics · 15 phased plan ·
16 QA gates · 17 decision gates · 18 rubber-duck review record.

## 1. Goals and non-goals

Goals

- G1. One shared, bounded markup interpreter in `thinoda-core`, used identically by
  native, web, visual export and search projections. No per-surface parsers.
- G2. Source-first storage: the exact authored text is the persisted truth. Rendering
  is a non-mutating projection; opening, previewing, measuring or exporting never
  rewrites source.
- G3. Opt-in per field. Legacy and plain text stay literal forever; Thinoda never
  infers markup from text that happens to contain `*`, `$` or `<`.
- G4. A documented GFM subset and a documented LaTeX math subset, each with
  explicit "unsupported" lists and visible, non-destructive diagnostics.
- G5. MathML as an **interchange** format (import/export/clipboard projection),
  mapped to and from the same bounded math model — not a second authoring engine.
- G6. Inert rendering: no HTML execution, no network fetch, no file access, no
  external fonts, no script engine, no TeX execution.
- G7. Geometry stays deterministic and shared: canvas, export and layout agree on
  the measured size of marked-up text within documented tolerances.
- G8. Interop never regresses draw.io and XMind fidelity and improves it where a
  mapping is proven by fixtures. The project goal is full compatibility with
  draw.io and XMind; this plan does **not** claim to reach it for markup. Each
  construct is classified in a compatibility matrix (§11.4) as supported,
  preserved losslessly but not rendered, or lossy with disclosure. Owner
  acceptance of this narrowed scope is decision gate D19.

Non-goals (explicitly out of scope for #183; may become separate issues)

- Raw HTML rendering, HTML blocks, inline HTML styling, `<details>`, iframes.
- Remote images, image URLs, or any network-backed Markdown resource.
- Full TeX/LaTeX (macros definitions `\newcommand`, `\def`, packages, environments
  beyond the listed ones, TikZ, chemistry `\ce`, `\href`, `\url`, `\includegraphics`).
- Full MathML 4 / Content MathML / presentation MathML outside the MathML Core
  elements listed in §7.4.
- AsciiMath authoring (import-time recognition only; see §11.1 and D6).
- A WYSIWYG Markdown editor; the editor edits source with live preview (§10).
- Mermaid, PlantUML, syntax highlighting of code blocks, emoji shortcodes,
  `@mentions`, `#123` issue references, GitHub alerts styling beyond a plain
  blockquote fallback (D9).

## 2. Current-state evidence (main at 93b4de29)

All paths are repository-relative; line numbers refer to this checkout.

### 2.1 Text data model

| Surface | Current representation | Evidence |
|---|---|---|
| Topic title | plain `String`, no runs | `crates/thinoda-core/src/model.rs:331` |
| Topic labels (tags) | trimmed/deduplicated strings | `crates/thinoda-core/src/edit.rs:28-35` |
| Topic notes | `NoteContent::Plain(String)` or versioned `Formatted { format: markdown-v1, source }`; unknown fields/versions rejected | `crates/thinoda-core/src/notes.rs:6-41` |
| Notes equation | one trailing ```` ```thinoda-math-v1 ```` fence inside `markdown-v1` notes; 512 bytes / 128 nodes / depth 8; 4096×2048 geometry cap | `crates/thinoda-core/src/equations.rs:1-15` |
| Board object / stencil label | `CanvasObject.label: String` + optional `label_rich_text: Option<Arc<InlineText>>` | `crates/thinoda-core/src/board.rs:730,775` |
| Connector extra labels | `text: String` + optional `rich_text` | `crates/thinoda-core/src/board.rs:1994-2038` |
| Floating sticky/text card | `String` + optional `InlineText`; formatted text only on floating sticky/text cards | `crates/thinoda-core/src/rich_text.rs:13-14`, `board.rs:3593` |
| Table cells | plain strings | `crates/thinoda-core/src/scene_table.rs:43` |
| Relationship, boundary, summary, slide text | plain strings | `crates/thinoda-core/src/model.rs:438,480,557,582` |
| Alt text | plain `String`, distinct from visible label | `crates/thinoda-core/src/board.rs:745-746` |

`InlineText` (`crates/thinoda-core/src/rich_text.rs:7-110`) is a run/paragraph
style model: bold, italic, underline, strike, font family/size, color, baseline
(sub/superscript) and bulleted/numbered paragraphs. Offsets are Unicode scalar
values. Limits: 10,000 chars, 1,024 runs, 1,024 paragraph styles, font size 6–256.
It has **no link, code, heading, table or math concept**.

### 2.2 Markdown and math already present

- `pulldown-cmark 0.13` (`Cargo.toml:74`, `default-features = false`) is already a
  workspace dependency used by notes projections (`crates/thinoda-core/src/notes.rs:3`)
  and the offline preview widget (`crates/thinoda-app/src/legal_markdown.rs:1-9`),
  with tables, strikethrough, task lists and footnotes enabled. `ENABLE_MATH` is not
  enabled anywhere.
- Notes preview/projection limits: 16 KiB / 2,048 events / depth 32, never truncating
  stored source (`docs/ARCHITECTURE.md:173-177`).
- The notes equation engine is a custom bounded grammar (glyphs, groups, `\frac`,
  `^{}`, `_{}`) laid out to glyph positions plus vector rules, rendered in the Notes
  inspector and appended as a separate "Notes equations" section in SVG/PDF/PNG/JPEG,
  presentation and PPTX exports (`README.md:477-506`, `docs/ARCHITECTURE.md:178-214`).
  It is explicitly "not general LaTeX" and there is "no map/Outliner-row equation".

### 2.3 Layout, rendering and editing

- Core layout is toolkit-independent; it takes a `TextMeasure` backend
  (`crates/thinoda-core/src/layout.rs:17-30`). Canvas uses egui galley metrics
  (`crates/thinoda-canvas/src/measure.rs`); export pre-measures topic titles with
  usvg/fontdb (`crates/thinoda-io/src/render/text.rs:17-103`) but board labels use
  `ApproxMeasure` (`render/text.rs:105-122`). **Canvas and export share the layout
  algorithm but not a single measurement engine** — a pre-existing tolerance that
  markup will amplify (headings, code font, math boxes).
- Canvas text is painted with egui `LayoutJob`/galleys, one `TextFormat` per run
  (`crates/thinoda-canvas/src/label_text.rs:75-177`); labels have a 7 px minimum
  screen font size (`crates/thinoda-canvas/src/render.rs:34-35`).
- Topic titles and board labels are edited with single-row-presentation
  `TextEdit::multiline` editors with IME composition tracking
  (`crates/thinoda-canvas/src/view.rs:336-362,4689-4713`,
  `crates/thinoda-canvas/src/board_input.rs:8861-8890`). Board labels have a
  WYSIWYG formatting toolbar backed by `RichTextDraft`
  (`crates/thinoda-core/src/rich_text_draft.rs`).
- Export text is SVG `<text>` with bundled Ubuntu/Hack fallbacks
  (`crates/thinoda-io/src/fonts.rs:6-59`); web cannot enumerate system fonts
  (`docs/WEB.md:100`). **No math font is bundled.**

### 2.4 Persistence, clipboard, recovery

- Native format version is 56 (`crates/thinoda-io/src/board_export.rs:15`); readers
  reject newer versions and reject content that needs a newer version than declared
  (`crates/thinoda-io/src/formats.rs:41-68`).
- Board clipboard and topic clipboard are versioned (`crates/thinoda-core/src/clipboard/board.rs:368-382,610-614`,
  `crates/thinoda-core/src/clipboard/topic.rs:66-84`); formatted notes require sheet
  clipboard v3 (`crates/thinoda-core/src/clipboard.rs:527`).
- Recovery stores workbook snapshots through the same serde model
  (`crates/thinoda-platform/src/recovery.rs:26-48`), so any new persisted field is
  automatically in recovery and must be covered by recovery tests.
- System clipboard HTML carries only an opaque Thinoda payload; external HTML is not
  parsed as rich text (`crates/thinoda-app/src/board_clipboard.rs:960-1012`).

### 2.5 Interchange

- draw.io: HTML labels are reduced to inert text plus bounded inline styles
  (`crates/thinoda-io/src/drawio/label_html.rs:1-64,265-350`). The `math` model
  attribute is **reserved** (`crates/thinoda-core/src/drawio_passthrough.rs:55`), so it
  is neither interpreted nor passed through on import (`crates/thinoda-io/src/drawio.rs:5771`),
  and export hard-codes `math="0"` (`crates/thinoda-io/src/drawio.rs:8522`). A draw.io
  diagram with typeset math therefore round-trips its delimiters as literal text but
  silently loses its typesetting switch. This is a **pre-existing compatibility gap**
  that Phase 6 must fix and Phase 1 should at least diagnose (§11.1).
- XMind: titles plain; `attributedTitle` only as fallback with formatting-loss
  warning (`crates/thinoda-io/src/xmind.rs:3313-3343`); notes plain, `realHTML`
  reduced to text with warning (`xmind.rs:3095-3224`); no equation/LaTeX mapping.
- Markdown/OPML/CSV/FreeMind/Office/MindManager: notes-only Markdown conversions;
  titles are plain (`crates/thinoda-io/src/formats.rs:561-626`,
  `crates/thinoda-io/src/freemind_notes.rs:215-562`, `crates/thinoda-io/src/office.rs:599-640`).

### 2.6 Safety, accessibility, localization

- URLs may be opened only for `http(s):` and non-empty `mailto:` without control
  characters (`crates/thinoda-platform/src/system.rs:7-14`).
- Images come only from local pickers/drops; no URL fetch path
  (`crates/thinoda-app/src/images.rs:1`).
- AccessKit is enabled natively; the web backend currently discards AccessKit
  updates and canvas text has no semantic nodes (`docs/WEB-STARTUP.md:346-365`).
- UI strings are in-code tables for 10 locales (`crates/thinoda-app/src/i18n.rs:18-73`).
- Built-in help is authored as Rust string constants (`crates/thinoda-app/src/help.rs:12-30`).

## 3. External references (primary sources)

| Source | What it fixes for this design |
|---|---|
| GitHub Flavored Markdown Spec 0.29-gfm (https://github.github.com/gfm/) | GFM is a strict superset of CommonMark; extensions are tables, task lists, strikethrough, extended autolinks and disallowed raw HTML; GitHub additionally sanitizes after conversion. |
| CommonMark Spec (https://spec.commonmark.org/) | Base block/inline grammar and conformance examples (spec test corpus). |
| GitHub Docs, "Writing mathematical expressions" (https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/writing-mathematical-expressions) | GitHub math: inline `$…$` and ``$`…`$``, display `$$…$$` and fenced ```` ```math ````; rendered by MathJax; `\$` escapes inside math. |
| pulldown-cmark `Options` (https://docs.rs/pulldown-cmark/latest/pulldown_cmark/struct.Options.html) | Available flags include tables, footnotes, strikethrough, task lists, `ENABLE_MATH` (`InlineMath`/`DisplayMath` events), `ENABLE_GFM` (alert blockquotes). No GFM extended-autolink flag exists, so `www.` / bare URL autolinks would need a bounded post-pass or must be listed unsupported (D3). |
| W3C MathML Core, CR Snapshot 24 June 2025 (https://www.w3.org/TR/mathml-core/) | Browser-implementable subset of presentation MathML; defines the element set Thinoda may import/export. |
| draw.io manual, "Use mathematical typesetting" (https://www.drawio.com/docs/manual/text/math-typesetting/) | `math=1` diagram switch; LaTeX in `$$…$$`, inline LaTeX in `\(…\)`, AsciiMath in backticks; MathJax rendering; copying yields delimited source. |
| XMind Academy, "Insert LaTeX Equation" (https://xmind.com/academy/insert-latex-equation-xmind-tutorial) and XMind equation FAQ (https://xmind.app/faq/question/equation/) | XMind supports LaTeX equations in topics and notes, edited as LaTeX source. **On-disk representation is not documented publicly** → fixture research required (D7). |
| math-core (https://docs.rs/math-core, https://github.com/tmke8/math-core) | Rust LaTeX→MathML Core converter; candidate for MathML *export* projection only, subject to D5 dependency review. |
| latex-rust (https://docs.rs/latex-rust) | Claims pure-Rust LaTeX layout with SVG/egui output; recent and unproven — candidate only, evaluated in the Phase 2 spike against the in-house engine (D5). |

## 4. Architecture

```mermaid
flowchart LR
  subgraph core[thinoda-core]
    S[MarkupSource\nformat + profile + source] --> P[bounded parser\npulldown-cmark + math lexer]
    P --> D[MarkupDoc\nbounded block/inline tree]
    D --> M[math::Expr\nextended equations engine]
    D --> L[markup layout\nMarkupShaper + MathMeasure]
    D --> X[projections\nplain · search · alt text · html-inert · mathml]
  end
  L --> C[thinoda-canvas paint\negui galleys of positioned runs + vector rules]
  L --> E[thinoda-io export\nSVG text + paths, PPTX]
  X --> I[thinoda-io interchange\ndraw.io · XMind · md · OPML]
```

Principles:

1. **Syntax metadata** generalizes the proven `NoteContent` versioning pattern
   (`notes.rs:13-19`): an optional `MarkupSyntax { "format": "gfm-v1",
   "profile": "<profile>" }` next to the existing plain text field, which stays
   the single source string (§8, D12). `MarkupSource` below denotes the pair
   (text, syntax). Absence of the metadata means plain, literal text. Unknown
   formats/profiles are rejected on load (strict serde), never reinterpreted.
2. **`MarkupDoc`** is a *derived, never persisted* bounded tree produced by one
   function `parse(source, profile, limits) -> Result<MarkupDoc, Diagnostics>`. It is
   cached by `(source hash, profile, limits version)`. Persisting only the source
   keeps hashes and round-trips exact (cf. repository rule on exact JSON round-trip).
3. **Profiles** restrict the grammar per surface (§5), so the same parser serves a
   one-line title and a multi-paragraph card without separate implementations.
4. **Math** is a node kind inside `MarkupDoc` whose payload is the source substring;
   parsing it yields `math::Expr` from an extended `thinoda-core::equations`
   engine (§7). The existing notes `thinoda-math-v1` block becomes a consumer of the
   same engine, preserving its file format.
5. **Layout** is core-owned: `layout_markup(doc, style, width, &dyn MarkupShaper,
   &dyn MathMeasure) -> MarkupLayout` returning positioned runs, rules, boxes,
   and an overall size used by map layout and board label fitting. Canvas and export
   paint the same `MarkupLayout`; they differ only in measurement backend (§9.2).
6. **Projections** (plain visible text, search text, accessible text, inert HTML,
   MathML, draw.io label, XMind fields) are pure functions of `MarkupDoc`, never of
   rendered pixels.

### 4.1 Relationship to `InlineText`

A field may hold **either** `InlineText` (WYSIWYG runs) **or** `MarkupSource`,
never both. Rationale: two sources of truth for bold/italic would make offsets,
undo and interchange ambiguous. Conversions are explicit commands:

- *Convert formatting to Markdown*: maps bold/italic/strike/list paragraphs to
  syntax; underline, color, font family/size and baseline have no GFM equivalent
  and are listed as losses in a confirmation (D2 decides whether to allow a
  restricted inline-HTML-free extension such as `<u>`—default: no).
- *Convert Markdown to formatting*: allowed only when the doc uses the
  `InlineText`-representable subset; otherwise refused with the blocking constructs
  listed.
- *Show as plain text*: removes the syntax metadata; source text is retained verbatim.

Surface-wide style (`LabelStyle`, topic style font/size/color) still applies to
markup as the base style; markup only adds relative emphasis and structure.

**Foreign mixed content (D20).** Imported draw.io HTML labels can carry both
rich formatting (color, underline, font runs — today mapped to `InlineText` by
`crates/thinoda-io/src/drawio/label_html.rs`) and math delimiters. Exclusivity
must not silently drop one of them. Import policy: if a label can be expressed
as `InlineText` alone (no math) it stays `InlineText`; if it can be expressed as
markup alone (no non-GFM styling) it becomes markup; otherwise the label keeps
its existing `InlineText` import, math delimiters stay literal, the original
label value is retained for lossless re-export (passthrough), and a
`ConversionLoss` import warning is issued. Editing such a label invalidates the
passthrough only after an explicit confirmation.

## 5. Syntax profiles (contract)

Every construct not listed as supported is **displayed literally** (the source
characters are shown as text) and produces an `Unsupported` diagnostic (§14). It
is never dropped, executed or partially rendered in a way that hides content.

| Construct (GFM spec §) | `inline` profile | `label` profile | `notes` profile |
|---|---|---|---|
| Paragraphs, soft/hard breaks (4.8, 6.12-6.13) | single paragraph; hard break allowed | yes | yes |
| Emphasis, strong (6.4) | yes | yes | yes |
| Strikethrough `~~` (6.5) | yes | yes | yes |
| Code span (6.3) | yes (monospace) | yes | yes |
| Backslash escapes, entities (6.1-6.2) | yes | yes | yes |
| Links `[t](url)`, autolinks `<url>` (6.6, 6.8) | yes, inert (§12) | yes | yes |
| Extended autolinks `www.` / bare URL (6.9) | D3 (default: unsupported, literal) | D3 | D3 |
| Images `![alt](…)` (6.7) | alt text placeholder only | alt text placeholder only | existing notes behavior (not fetched) |
| ATX/Setext headings (4.2-4.3) | literal | levels 1–3 as relative size | yes |
| Thematic break (4.1) | literal | yes | yes |
| Block quote (5.1) | literal | yes, depth ≤ 4 | yes |
| Bullet/ordered lists (5.2, 5.4) | literal | yes, depth ≤ 4 | yes |
| Task lists (5.3) | literal | yes, read-only boxes (toggle = D8) | yes |
| Fenced/indented code blocks (4.4-4.5) | literal | yes, monospace, no highlighting | yes |
| Tables (4.10) | literal | D4 (default: phase 7+ only) | yes (existing preview) |
| Footnotes (pulldown extension) | literal | literal | existing preview |
| Raw HTML inline/block (4.6, 6.10) | **literal text** | **literal text** | **literal text** |
| Link reference definitions (4.7) | yes (bounded count) | yes | yes |
| Inline math `$…$`, ``$`…`$`` | yes | yes | yes |
| Display math `$$…$$`, ```` ```math ```` | as inline-display box | yes | yes |
| GitHub alerts `> [!NOTE]` | literal | plain blockquote fallback (D9) | plain blockquote fallback |
| Front matter, wikilinks, heading attributes, definition lists, super/subscript extensions | literal | literal | literal |

Profile assignment is per surface (§6). **Existing `markdown-v1` notes keep
their exact current interpretation and limits** (no math; 16 KiB / 2,048 events /
depth 32, `crates/thinoda-core/src/notes.rs:84` enables no math option). Math in
notes requires a new opt-in note format version (working name `markdown-v2`,
selected per note by an explicit command, D16); `markdown-v1` documents never
change meaning on open. The `notes` column describes `markdown-v2`.

Dollar handling: `$` starts math only when the field is markup-enabled **and**
the profile allows math, and only under pulldown-cmark's `ENABLE_MATH` rules
(opening `$` not followed by whitespace, closing `$` not preceded by whitespace
and not followed by a digit). Currency such as `$5 and $10` therefore stays text;
a corpus of currency, escaped `\$`, `$` inside code spans and delimiter-like text
is a P1 gate. `ENABLE_MATH` exists in the locked pulldown-cmark 0.13.4 without
default features (verified).

Parser configuration: `pulldown-cmark` with exactly the flags implied by the
profile (`ENABLE_STRIKETHROUGH`, `ENABLE_TASKLISTS`, `ENABLE_TABLES` when allowed,
`ENABLE_MATH`). **Literal fallback is not a simple event post-pass**, because
disabled extensions do not produce identifiable events (their content is still
interpreted as ordinary Markdown), event ranges nest and overlap (a link's start
and end carry the same outer range), and reference definitions produce no
visible events. The fallback contract is therefore:

1. Source ownership: every source byte belongs to exactly one visible output
   (rendered node, literal text, or consumed syntax marker); a property test
   asserts no duplication and no omission of visible characters.
2. An unsupported **container** (e.g. a heading in `inline`) is suppressed as a
   whole subtree and emitted as its full literal source range.
3. "Unsupported" in §5 means one of two precisely listed things: *recognized and
   diagnosed* (constructs pulldown reports with the profile's flags, e.g.
   headings, lists, HTML) or *left literal by construction* (constructs whose
   extension flag is off, e.g. footnotes in `label`; no diagnostic is promised).
4. After a limit is hit, the rest of the field is one literal text run.

P1 starts with a feasibility spike (P1a) that proves this contract on nested
constructs, disabled tables/footnotes, entities, escapes, CRLF and non-BMP
Unicode before the profile table is frozen; if a construct cannot be made
literal reliably, it moves to the "left literal by construction" list or the
profile flag is enabled instead.

## 6. Text surfaces

| Surface | Markup? | Profile | Notes |
|---|---|---|---|
| Topic title (map, board topics, Outliner row) | yes, opt-in | `inline` | single paragraph keeps map layout predictable; display math allowed as inline box |
| Topic notes | `markdown-v1` unchanged; opt-in `markdown-v2` | `notes` | math only in `markdown-v2` (D16); keep `thinoda-math-v1` fence working (§7.5) |
| Floating sticky/text card | yes, opt-in | `label` | mutually exclusive with `InlineText` (§4.1) |
| Shape / container label, editable stencil object label | yes, opt-in | `label` | the object's label accessor (`board.rs` `CanvasObject::set_label`), not a literal shared field |
| Definition-owned stencil text (stencil text operations, `stencil.rs`, `stencil_object.rs` painted text) | **no** in #183 | — | owned by versioned stencil definitions and their hashes; would need per-slot authoring design |
| Connector label and extra connector labels | yes, opt-in | `inline` | |
| Table cells (scene tables) | Phase 7, opt-in | `inline` | cell measurement interacts with column sizing; deferred |
| Relationship labels, boundary/summary titles | Phase 7, opt-in | `inline` | |
| Callouts | as topic titles | `inline` | |
| Presentation slide titles, Pitch text | not in #183 | — | separate presentation renderer; listed as unsupported surface |
| Alt text, hyperlinks, labels/tags, object data, FIM, Sankey, Gantt/task fields | **never** | — | must stay plain: they are identifiers, metadata or accessibility text |
| UI strings, help, i18n | never in documents | — | help may *describe* syntax; it is not rendered from user markup |

"All text" in the issue is therefore interpreted as all **user-visible content
text on map topics and board objects/shapes/connectors**, not metadata fields.
This interpretation is decision gate D1.

## 7. Math

### 7.1 Authoring language

LaTeX math source is the only authored math language. MathML is accepted on
import/paste and produced on export, through conversion to and from the same
`math::Expr`. Rationale: one model, one renderer, one limit set; MathML input that
does not map to the supported subset is preserved verbatim as source text with a
diagnostic, never half-rendered.

### 7.2 Supported LaTeX subset (target for Phase 2)

Extends the existing engine (`crates/thinoda-core/src/equations.rs`), which today
covers glyphs, groups, `\frac`, `^{}`, `_{}`:

- Letters, digits, ASCII operators, `\,` `\;` `\quad` `\qquad` spacing.
- Greek letters (`\alpha`…`\omega`, `\Gamma`…`\Omega`), common symbols
  (`\pm \times \div \cdot \leq \geq \neq \approx \equiv \infty \partial \nabla
  \in \notin \subset \subseteq \cup \cap \forall \exists \to \Rightarrow
  \leftarrow \rightarrow \leftrightarrow \ldots \cdots`).
- `\frac`, `\dfrac`, `\tfrac`, `\sqrt{}`, `\sqrt[n]{}`, `^`, `_` (braced and single
  token), `\sum \prod \int \oint \lim` with limits, `\left…\right` for `( ) [ ] \{ \} | \langle \rangle`.
- `\mathrm \mathbf \mathit \mathbb \mathcal \text{}` (text inside `\text` is plain).
- Accents `\hat \bar \vec \dot \ddot \tilde \overline \underline`.
- Function names `\sin \cos \tan \log \ln \exp \min \max \det`.
- Environments: `matrix pmatrix bmatrix vmatrix cases aligned` with ≤ 16×16 cells.

Unsupported (rendered as source with a diagnostic): macro definitions, `\color`,
`\href`, `\url`, `\includegraphics`, `\tag`, `\label`/`\ref`, `\ce`, arbitrary
environments, `\verb`, `\def`, `\newcommand`, TikZ, any command not on the list.

### 7.3 Limits (initial values; tuned with benchmarks, never removed)

| Limit | Value | Rationale |
|---|---|---|
| Math source bytes per expression | 2,048 | 4× current notes limit |
| Math expressions per field | 64 | bounds layout cost |
| Parser nodes per expression | 1,024 | |
| Nesting depth | 16 | |
| Matrix cells | 256 (16×16) | |
| Laid-out size | 4096 × 2048 pt | existing equation cap |

These are **interpretation** limits. Exceeding one renders the whole expression
as literal source and emits `Limit`; it never truncates source. Storage limits
are separate (§9.3).

### 7.4 MathML Core mapping (interchange only)

Import accepts presentation elements `math mrow mi mn mo mtext mspace msub msup
msubsup mfrac msqrt mroot munder mover munderover mtable mtr mtd mstyle(only
displaystyle/scriptlevel) semantics/annotation(application/x-tex)`. If an
`annotation encoding="application/x-tex"` is present, its TeX is preferred as
source when it parses within the subset. Any other element, attribute affecting
layout, `href`, `style`, event handler attributes, or `<maction>` make the import
fall back to "keep as plain text with diagnostic". XML parsing reuses the
bounded, DTD/entity-free XML reader of the IO crate, but with **math-specific
pre-allocation limits** checked before building any tree: ≤ 16 KiB input,
depth ≤ 32, ≤ 2,048 elements, ≤ 8 attributes per element, numeric attributes
bounded, only the MathML namespace (or no namespace inside `<math>`); only
predefined XML entities and numeric character references are accepted.

Preservation levels are distinct and stated per path:

- *Exact TeX preservation*: Thinoda-authored math exported with a TeX
  annotation round-trips its TeX source exactly when the consumer keeps it.
- *Exact foreign preservation*: imported MathML that Thinoda converts is **not**
  re-exported byte-identically unless the original markup is retained as
  passthrough; where lossless interchange is promised (clipboard round-trip,
  draw.io re-export of an unedited label) the original is retained.
- *Semantic equivalence*: MathML → `Expr` → TeX may change structure (e.g.
  `mrow` grouping); this is canonicalization, documented as such.
- Conflict policy: if presentation MathML and its TeX annotation disagree,
  the presentation tree wins for display, the annotation is kept verbatim, and a
  `ConversionLoss` diagnostic is emitted.

### 7.5 Notes equations compatibility

The `thinoda-math-v1` fence keeps its current syntax, limits and export appendix
semantics, selected independently of the new grammar (the legacy fence keeps
its own 512-byte / 128-node / depth-8 limits). Phase 2 may re-implement it on
the extended engine only if a regression gate asserts byte-identical source,
identical accept/reject decisions, and laid-out geometry within 0.5 pt per box
for the existing equation test corpus (`crates/thinoda-io/tests/equations.rs`,
`crates/thinoda-app/tests/equations.rs`). Inline `$…$` in `markdown-v2` notes
is renderable in preview but is not added to the export "Notes equations"
appendix unless D10 decides otherwise.

### 7.6 Fonts

A math font with an OpenType `MATH` table is needed for proper glyph coverage and
stretchy delimiters on native, web and export. Candidates: STIX Two Math or Latin
Modern Math (both SIL OFL). Cost: binary/wasm size (D11). Without it the engine
falls back to bundled text fonts and vector-drawn radicals/fraction rules (current
approach), and symbols outside the bundled coverage render as tofu → diagnostic
`MissingGlyph`.

Bundling a `MATH`-table font does not itself implement `MATH`-table layout
(stretchy delimiters, radical extension, script and limit placement). The P2 spike
must prove, on native, web and SVG export, representative cases: stretched
`\left(`/`\right)` and radicals, `\sum` limits in display and inline style,
sub/superscript placement, and `\mathbb`/`\mathcal` coverage. If the spike fails,
§7.2 is cut to a **guaranteed subset** (the existing constructs plus Greek,
symbols, `\sqrt`, accents and function names, with fixed-size delimiters) and
the rest stays literal with `MathUnsupportedCommand`.

## 8. Persistence and compatibility

- **Storage shape (D12, decided before P1 APIs).** Proposed: the existing plain
  `String` field stays the **single source string**, and the new optional field
  carries only syntax metadata, e.g. `title_syntax: Option<MarkupSyntax>` with
  `MarkupSyntax { format: "gfm-v1", profile }` (no second copy of the text). Old
  code paths (search, plain export, accessibility) degrade to readable source.
  This removes the "envelope source == plain field" invariant of the first draft,
  which would have duplicated text and been broken by existing mutators that
  write the plain field directly: `Sheet::set_title`
  (`crates/thinoda-core/src/edit.rs:574`), `CanvasObject::set_label`
  (`crates/thinoda-core/src/board.rs:856`), the temporary title projection during
  canvas layout (`crates/thinoda-canvas/src/view.rs:1843`) and find/replace
  (`crates/thinoda-core/src/search.rs:442`). Remaining obligation: every mutator
  that replaces the text decides explicitly whether syntax metadata survives
  (edit: yes; conversion to `InlineText`: removed atomically). Tests cover every
  mutator, conversion, copy/paste, recovery and the temporary edit projection,
  not only deserialization.
- Validation rejects syntax metadata together with `*_rich_text` on the same field.
- **Persistence matrix** (each row: writer selects the lowest version that can
  carry the data; older readers reject it with `NewerVersion`/equivalent rather
  than silently dropping it; files without markup serialize byte-identically to
  today; downgrade by editing the version number is rejected by validation):

  | Container | Mechanism today | Required for #183 |
  |---|---|---|
  | Native `.thinoda` | `board_export.rs:15` version 56, gates in `formats.rs:41-68` | next free version (currently 57) + `has_text_markup()` gate |
  | Board clipboard | versioned, `clipboard/board.rs:368-382,610-614` | new version + gate |
  | Topic clipboard | versioned, `clipboard/topic.rs:66-84` | new version + gate |
  | Sheet clipboard | v3 carries formatted notes, `clipboard.rs:527` | new version + gate |
  | Recovery | feature-selected versioned envelopes incl. pending-ink variants, `crates/thinoda-platform/src/recovery.rs:142`, legacy-reader tests near `:2357` | new envelope version(s) for with/without pending ink; legacy-reader rejection tests |
  | XMind private snapshot | feature-selected snapshot versions, `crates/thinoda-io/src/xmind.rs:1473` | new snapshot version selected only when markup is present |
  | XMind public projection | separately versioned, `xmind.rs:1177`; regeneration decides trust of private data | historical projections unchanged; projection of markup titles = visible text, versioned if it changes |
  | Templates / built-in stencils | shipped content | never ship markup in #183 |

- Recovery: committed field values are recovered. In-progress editor text is
  **not** a workbook value today; #183 does not promise draft recovery unless D18
  decides to add it (then with its own tests).
- Undo: enabling/disabling markup and source edits are ordinary workbook
  transactions; conversion commands (§4.1) are single undo steps.
- Search and replace (D17): search matches the **source** by default (today's
  behavior, `search.rs:295`) and optionally the visible projection; replace
  operates on source only. Visible-text replace would need a source map and is
  out of scope for #183. The same rule applies to card, shape and extra connector
  labels.
- Templates and built-in stencils never ship markup in #183 (avoids silently
  bumping the version of new documents).

## 9. Rendering, layout and resource limits

### 9.1 Pipeline

1. `parse` (cached) → `MarkupDoc` or diagnostics.
2. `layout_markup` with the surface width → `MarkupLayout` (runs with style,
   bullet/number markers, block indents, rules, code block backgrounds, math glyph
   boxes, link spans) and total size.
3. Map layout / board label fitting consume only the total size and baselines.
4. Painters: canvas paints the already positioned runs (egui galleys per run/line, no re-wrapping) and vector shapes;
   export converts to SVG `<text>`/`<tspan>` and `<path>`/`<rect>`; PPTX to text
   runs plus freeform shapes (matching the existing equation export pattern).

### 9.2 Measurement tolerance

Because canvas (egui), export titles (usvg/fontdb) and export labels
(`ApproxMeasure`) measure differently today (§2.3), and because the current
`TextMeasure` trait (`crates/thinoda-core/src/layout.rs:17`) returns only the
size of one plain string, markup layout needs a **new shaping contract** before
any painter work (first slice of P3):

- a `MarkupShaper` backend interface that shapes a styled paragraph (mixed runs
  and inline math boxes) at a given width and returns lines, positioned glyph
  runs, break positions, ascent/descent/baseline and link hit rectangles;
  measuring runs separately and summing widths is explicitly forbidden because it
  cannot wrap mixed-style paragraphs correctly;
- painters consume the **retained positioned result** and never re-wrap (canvas
  must not hand an unconstrained `LayoutJob` back to egui for wrapping);
- map layout calls the same shaper for markup-enabled topics, so node sizes,
  connectors and the canvas agree; `ExportText` (`render/text.rs:125`) gains a
  real shaping path for arbitrary runs instead of precomputed measurement keys;
- board label export moves from `ApproxMeasure` to fontdb for markup labels;
- fixed-size cards define overflow (clip with an overflow marker; never resize
  silently);
- cache keys include source hash, profile, style hash, font identity, exact
  effective width (or a width bucket only when the bucket provably yields the
  same line breaks) and edit/render mode;
- QA tolerance: rendered text never overflows its owner's frame in either
  backend for the golden corpus, and canvas vs. export total size differs ≤ 4 %
  or 2 pt per dimension, with identical line counts.

### 9.3 Resource limits and performance

| Limit | Kind | Value |
|---|---|---|
| Source per field | **storage** (existing setters enforce it, e.g. `board.rs:2592`) | 10,000 Unicode scalars (matches `MAX_INLINE_TEXT_CHARS`); typing past it is refused by the editor with the existing length message, exactly as for plain text today |
| Parser events per field | interpretation | 4,096 |
| Block nesting | interpretation | 8 (list/quote depth 4 visible) |
| Link reference definitions | interpretation | 64 |
| Laid-out runs per field | layout | 2,048 |
| Interpreted markup per document | aggregate | fields beyond 4 MiB of interpreted source per sheet render as plain text with one document-level `Limit` diagnostic |
| Cache | aggregate | per-document LRU with a byte budget (initially 16 MiB native, 8 MiB web), not just an entry count |
| Parse+layout budget | performance | ≤ 1 ms median for a 1 KB field; ≤ 16 ms p99 for first paint of the 500-topic fixture; measured in release builds on the reference machine recorded in `docs/benchmarks`, cold and warm cache reported separately |

Exceeding an interpretation or layout limit renders the affected subtree (or the
rest of the field) as literal text with a `Limit` diagnostic; it never truncates
stored text. Storage limits are the only limits that refuse input, and they are
unchanged from today. Zoomed-out LOD may draw a simplified bar for unreadable
text, as today.

## 10. Editing UX

- A field is in **rendered** mode when not being edited and in **source** mode while
  editing. Source mode reuses the existing `TextEdit` editors. Reuse does not by
  itself guarantee unchanged IME/undo behavior: toolbar insertion, conversions,
  the equation dialog and mode switches are new transaction paths, and parser
  spans are UTF-8 byte offsets while `InlineText` offsets are Unicode scalars.
  Required tests: toolbar action during active IME composition (must commit or
  cancel composition first, never corrupt it), emoji/non-BMP selections, selection
  replacement, focus loss, cancel vs. commit, dialog insertion, undo grouping,
  and diagnostic caret jumps after edits (stale spans are discarded, not applied).
- Live preview: board labels/cards show a side preview or in-place render after
  commit (D13). Topic titles render on commit.
- Toolbar actions on a markup-enabled field insert syntax (bold, italic, code, link,
  inline math, list) and reuse the notes formatting helpers
  (selection-preserving, refuse transformations that change unrelated content).
- An **Equation** dialog (extension of the existing notes equation editor) inserts
  or edits `$…$` at the caret with live preview and diagnostics.
- Commands: *Enable Markdown for this text*, *Show as plain text*, *Convert
  formatting to Markdown*, *Convert Markdown to formatting* (§4.1). All are
  multi-selection aware and undoable; refusal messages name the blocking constructs.
- Keyboard: no new global shortcuts in #183 without the shortcut-conflict checker;
  existing Bold/Italic shortcuts insert syntax when the field is markup-enabled.
- Links in rendered mode open only with Ctrl/Cmd+click or via context menu, never on
  plain click (plain click selects the object).

## 11. Interchange and export

### 11.1 draw.io

- Import: read `math` on `mxGraphModel`. If `math=1`, labels are scanned for
  `$$…$$`, `\(…\)` and backtick AsciiMath. Labels with no delimiters stay plain
  and literal (no markup metadata). For a label with supported LaTeX segments the
  label becomes markup-enabled **only if** all surrounding non-math text can be
  escaped so that it keeps its literal meaning (`*`, `_`, `[`, `` ` ``, `#`, `<`,
  leading `-`/`1.` are backslash-escaped; the escaping is proven by a property
  test: visible projection == original visible draw.io text). Unsupported LaTeX →
  kept as literal source with diagnostic; AsciiMath → literal text plus a
  `ForeignMathSyntax` warning (D6); mixed with rich HTML formatting → §4.1 D20
  policy. The original `math` value is preserved (remove `math` from
  `RESERVED_MODEL_ATTRIBUTES` or record it explicitly); with `math=0`, delimiters
  are never interpreted.
- Phase 1 quick fix candidate: emit an import warning when `math=1` is present so
  the loss is no longer silent (needs coordinator approval since it touches
  `drawio.rs`).
- Export (D21): `math` is a **diagram-wide** switch in draw.io, so setting
  `math="1"` for one formula would make draw.io interpret `$$…$$`, `\(…\)` and
  backticks in every other label, including labels that are plain in Thinoda.
  Policy: export `math="1"` only if the page/diagram contains math nodes **and**
  no plain label contains a delimiter sequence; otherwise either (a) export math
  as literal source with `math="0"` and a `ConversionLoss` warning, or (b) export
  with `math="1"` after the user confirms the listed affected labels. `html=0` is
  **not** assumed to opt a label out of math, and HTML entity escaping of `$` is
  not assumed to suppress interpretation; both must be proven against real
  draw.io rendering before being used. Imported pages with different `math`
  values keep their own values.
- Export of emphasis/lists/links/code uses `html=1` label HTML through the
  existing span writer.

### 11.2 XMind

- Import: titles stay plain unless D7 research proves a documented equation/markup
  representation in `content.json` (fixtures from current XMind required). Notes
  `realHTML` mapping is unchanged.
- Export: markup-enabled titles write their **visible plain text** to `title`
  (XMind has no Markdown titles), with exact source preserved in Thinoda's private
  workbook snapshot, like notes equations today. Loss is disclosed through the
  existing format-loss consent.

### 11.3 Other formats

| Format | Behavior |
|---|---|
| `.thinoda` | exact source, versioned (§8) |
| Markdown export/import | topic title markup written verbatim (title line escapes only where necessary); import keeps titles plain unless the user opts into "Import titles as Markdown" (D14) |
| OPML/CSV/MindManager/FreeMind/Office | visible plain text + existing format-loss consent; math as source text |
| SVG/PDF/PNG/JPEG/print | rendered vector text and math (Phase 5), no appendix needed for title/label math |
| PPTX | text runs + freeform math shapes; OMML editable equations = D15 |
| HTML clipboard projection | inert sanitized HTML subset plus MathML (`<math>` with annotation) for paste into other apps |
| Plain clipboard | exact source |

Before P6 completes, every export path that cannot yet represent markup either
writes visible plain text through the **existing format-loss consent** (listing
markup/math as lost) or refuses; this applies from the first phase that persists
markup (P4), not only after P8.

### 11.4 Compatibility matrix (target classification, to be confirmed by fixtures)

| Construct | draw.io | XMind | `.thinoda` |
|---|---|---|---|
| Emphasis/strike/code/links in labels | supported via `html=1` | visible text, loss disclosed | exact |
| Lists/quotes/headings in labels | supported via `html=1` (fixture-proven) | visible text, loss disclosed | exact |
| LaTeX math | supported via `math=1` under D21 policy | preserved in private snapshot; public = source text unless D7 proves a mapping | exact |
| AsciiMath (import) | preserved literal + warning | n/a | n/a |
| MathML | n/a (draw.io uses TeX/AsciiMath) | n/a | interchange via clipboard/export only |
| Rich HTML + math in one draw.io label | passthrough, §4.1 D20 | n/a | passthrough |

## 12. Security model

- No raw HTML is ever interpreted; it is text.
- Links: only `http:`, `https:`, `mailto:` are clickable (reuse `is_openable_url`);
  others (`javascript:`, `file:`, `data:`, relative) render as non-clickable text with
  a diagnostic. Anti-spoofing: an accessible, keyboard- and touch-reachable *Inspect
  link* action (context menu) shows the effective destination before opening; the
  hover tooltip is a convenience, not the control. Link text or hosts containing
  bidi controls, invisible characters or mixed-script confusables get an
  `UnsafeLink` warning and the inspect step is mandatory. Stored source is never
  normalized for this.
- Images: never fetched; alt text placeholder. Future embedded-resource images
  require a separate design.
- No external fonts, no network, no process execution, no TeX engine, no JS engine.
- All parsers bounded (§7.3, §9.3); fuzz targets for markup parse, math parse,
  MathML import and draw.io math label import.
- Imported markup is subject to the same limits; oversize content stays plain.
- Clipboard HTML export escapes all text; pasted external HTML/MathML is only parsed
  by the bounded MathML importer when explicitly requested (Paste special).

## 13. Accessibility and localization

- Accessible name of a markup field = plain visible projection; math nodes
  contribute a localized spoken form derived from the expression tree (e.g.
  "fraction a over b", translated per locale with interpolation, never by string
  concatenation) with LaTeX source as fallback. Native: this requires **new
  semantic nodes** (link and math children) in the AccessKit tree, verified by
  node-level tests, not just a changed name string. Web: the existing AccessKit
  gap (§2.6) applies; the accessible alternative is the source view plus the
  plain projection in the Format panel, and the limitation is documented and
  signed off in P8 rather than silently inherited.
- Contrast: code backgrounds, link color and rule colors derive from theme tokens and
  are checked against the existing theme contrast rules in light/dark themes.
- Focus/keyboard: links reachable through the context menu; no hover-only actions.
- Localization: syntax is not localized. Diagnostics, commands, help paragraphs and
  dialogs are added to all 10 locale tables. Help documents the syntax with
  examples that are identical across languages.
- Bidi/RTL and complex shaping are limited by egui; listed as a known limitation,
  not newly promised.

## 14. Diagnostics

Structured `MarkupDiagnostic { kind, span, message_key }`, kinds: `Unsupported`,
`Limit`, `MathSyntax`, `MathUnsupportedCommand`, `MissingGlyph`, `UnsafeLink`,
`ForeignMathSyntax`, `ConversionLoss`. Shown in the editor (inline list with
caret jump), in the Format panel for selected objects, and in import/export
reports. Never modal while typing; never blocks save. Search does not index
diagnostics.

## 15. Phased implementation plan

Each phase is a separately reviewable PR slice with its own QA gate (§16), a
written critique and explicit-pathspec commits. A phase may not start before the
gates of its prerequisites pass. Decision gates (§17) marked "before P#" block that
phase.

| Phase | Scope | Main crates | Prerequisites | Decisions required before start |
|---|---|---|---|---|
| P0 | This contract; issue comment; coordinator integration; owner acceptance of scope | docs | — | — |
| P1a | Feasibility spikes, no shipped behavior: parser literal-fallback contract (§5), shaping contract prototype (§9.2), math-font/`MATH` layout spike (§7.6) | core (spike branches only) | P0 | D1, D19 |
| P1 | Syntax metadata types, profiles, bounded parser with literal fallback, `MarkupDoc`, plain/search/accessible projections, diagnostics; no UI, no persisted field yet. Optional: draw.io `math=1` import warning. | thinoda-core (+ io warning) | P1a | D2, D3, D4, D9, D12, D16, D17 |
| P2 | Extended math engine (§7.2 or guaranteed subset), MathML Core import/export mapping. Legacy `thinoda-math-v1` keeps its own parser/limits unless the §7.5 regression gate passes; **no change to shipped `markdown-v1` notes behavior** | thinoda-core, thinoda-io | P1 | D5, D11 |
| P3 | `MarkupShaper` contract and backends, core `layout_markup`, map-layout integration, measurement unification for labels in export, canvas painting of the retained layout (read-only, debug fixtures only; nothing user-creatable) | core, canvas, io | P1, P2 | — |
| P4 | Persisted fields + full persistence matrix (§8: native, three clipboards, recovery incl. pending-ink envelopes, XMind private snapshot); loss consent/refusal for every not-yet-supported export path (§11.3); undo, validation; enable commands; source/render editing; toolbar; equation dialog; `markdown-v2` notes opt-in; user-facing preview limitations in help | core, io, app, canvas, platform | P3 | D8, D13, D18, D20 |
| P5 | Visual exports: SVG/PDF/PNG/JPEG/print/PPTX; HTML+MathML clipboard projection | io, app | P4 | D10, D15 |
| P6 | Interchange: draw.io math round-trip and HTML labels (D21 policy), XMind title policy, Markdown/OPML/others with loss consent | io | P4 | D6, D7, D14, D21 |
| P7 | Secondary surfaces: table cells, relationship/boundary/summary labels | core, canvas, io | P4–P6 | — |
| P8 | Docs (README, ARCHITECTURE, user guides), full built-in help (`help.rs`), i18n completeness for 10 locales, accessibility pass and web limitation sign-off, benchmark report, fuzz soak; release notes | all | P4–P7 | — |

Rollout: from P4 on, authoring ships behind a settings/feature flag
("Markdown & math in map text (preview)") until P8 completes. The flag only hides
*enabling* commands; documents that already contain markup (own files, imports)
still load, render and are protected by the P4 loss-consent/refusal rules, so a
flag can never cause silent loss or unreadable files. Each preview capability
ships with its user-facing limitation text in the same phase.

## 16. QA gates

Commands follow repository conventions (`rtk` prefix; app tests single-threaded
because of the shared locale).

### Common gates for every implementation phase

- `rtk cargo fmt --all -- --check`, `rtk cargo clippy --workspace --all-targets -- -D warnings`.
- Targeted tests for touched crates first. Full suite: `rtk cargo test --workspace --exclude thinoda-app`
  plus `rtk cargo test -p thinoda-app -- --test-threads=1` (lib **and** integration
  tests serially, because of the process-wide locale), instead of a parallel
  workspace run followed by a lib-only rerun.
- Web build when canvas/app/core public types change: `cd crates/thinoda-web` then
  `trunk build --release` (docs/WEB.md "Build and run locally").
- Fuzz targets are registered in the existing cargo-fuzz project, run on nightly
  with explicit `-max_len`, `-timeout` and `-rss_limit_mb`, and their corpora are
  committed; smoke ≥ 10 min per target in P1/P2, soak ≥ 1 h in P8.
- No change to shipped templates/stencils; no new network or process APIs.
- Critique written into the PR; commits with explicit pathspecs.
- Every gate names its fixtures/artifacts; schema validity, structural checks,
  visual snapshots and real-consumer checks (draw.io, XMind, PowerPoint) are
  reported separately and never substituted for one another.

### Phase-specific gates

| Phase | Gate (all must pass) |
|---|---|
| P1a | Written spike report per spike with pass/fail against the stated contract; profile table, shaping interface and math subset frozen or cut accordingly; no shipped code. |
| P1 | CommonMark spec examples for every supported construct of each profile produce the expected `MarkupDoc`; source-ownership property test (no duplicated or omitted visible characters) over generated and spec inputs; nested-unsupported, disabled-extension, entity/escape, CRLF and non-BMP corpora; currency/`$` corpus stays literal; raw HTML corpus is never parsed as HTML; limits tests at limit and limit+1; fuzz smoke; plain/search projections stable. |
| P2 | Every listed LaTeX command has a golden layout test; every unsupported command yields `MathUnsupportedCommand` with correct span; MathML import/export round-trip for the supported element set with annotation; MathML pre-allocation limit and entity tests; conflicting annotation policy tests; existing notes equation tests unchanged and green; `markdown-v1` notes corpus renders identically; byte-identical `thinoda-math-v1` sources; fuzz targets for LaTeX and MathML. |
| P3 | Golden layout snapshots (egui_kittest) for each construct at 3 zoom levels, light/dark; export SVG snapshots; canvas/export tolerance and identical line counts (§9.2) on the golden corpus; map layout with markup topics stable across reloads; no text overflows owner frame; benchmark budgets (§9.3) recorded in `docs/benchmarks`. |
| P4 | Every row of the §8 persistence matrix: writer selection, old-reader rejection, downgrade rejection, byte-identical output for files without markup; recovery with and without pending ink; XMind private snapshot version selection; every text mutator preserves or removes syntax metadata as specified; search/replace operates on source; undo/redo for enable, edit, convert; mutual exclusivity with `InlineText` enforced; IME/non-BMP/toolbar/dialog tests (§10); floating-card-only rules preserved; every not-yet-supported export path shows loss consent or refuses. |
| P5 | Export snapshot tests per format; PPTX passes the existing OpenXML schema validation **and** the open-without-repair check used by `crates/thinoda-io/tests/presentation_vectors.rs` where available (manual PowerPoint check recorded separately); print path parity; clipboard HTML is escaped (XSS corpus) and MathML well-formed. |
| P6 | draw.io fixtures: `math=1` with `$$`, `\(`, AsciiMath, html=1 + math, html=1 with literal/entity-encoded `$`, delimiter-free labels, currency, mixed rich HTML + math, multiple pages with different `math`; import→export→import idempotence; `math` attribute preserved; D21 export policy; **real draw.io rendering check** of exported fixtures recorded as artifacts; XMind fixtures per D7; Markdown/OPML round-trip tests; format-loss consent tests. |
| P7 | Table column sizing with markup; relationship/boundary label layout; same persistence matrix gates as P4 for new fields. |
| P8 | README/help/i18n strings present for all 10 locales (existing i18n completeness tests), including spoken-math and parameterized diagnostics; AccessKit semantic-node tests (native); web accessibility limitation documented and signed off; fuzz soak ≥ 1 h per target without crash; documentation conformance review against this contract; feature flag removal decision recorded. |

## 17. Decision gates (unresolved)

| ID | Question | Default proposed | Blocks |
|---|---|---|---|
| D1 | Interpretation of "all text": content text only (§6) vs. also metadata/presentation text | content text only | P1a |
| D2 | Allow non-GFM syntax for underline/color to make `InlineText`→Markdown lossless? | no; disclose loss | P1 |
| D3 | GFM extended autolinks (`www.`, bare URLs) | unsupported (literal) in #183 | P1 |
| D4 | Tables in `label` profile and table-cell markup | tables literal in `label`; table-cell markup in P7 | P1 |
| D5 | Math engine: extend in-house `equations.rs` vs. adopt a crate (latex-rust, math-core for MathML output) | extend in-house; spike crates for MathML export only | P2 |
| D6 | AsciiMath support on draw.io import | preserve literal + warning | P6 |
| D7 | XMind on-disk equation/markup format | research with real XMind fixtures before mapping | P6 |
| D8 | Task list checkboxes toggleable on canvas? | read-only | P4 |
| D9 | GitHub alert blockquotes styling | plain blockquote | P1 |
| D10 | Inline notes math in export "Notes equations" appendix? | no | P5 |
| D11 | Bundle a MATH-table font (size budget, license) | decide with P1a spike data (wasm size, layout proof) | P2 |
| D12 | Storage shape | single plain source field + optional syntax metadata (§8) | P1 |
| D13 | Editing preview style for labels/cards (in-place vs. side preview) | render on commit; side preview for cards | P4 |
| D14 | Markdown import: titles as markup opt-in | opt-in checkbox, default off | P6 |
| D15 | PPTX editable equations (OMML) vs. shapes | shapes in #183 | P5 |
| D16 | Notes math opt-in: new note format version (`markdown-v2`) vs. per-note flag | `markdown-v2`, explicit per-note command; `markdown-v1` unchanged | P1 |
| D17 | Search and replace semantics (source vs. visible text) | search source (visible optional); replace source only | P1 |
| D18 | Durable recovery of uncommitted editor drafts | no (matches current "apply before durable" rule in docs/WEB.md) | P4 |
| D19 | Owner acceptance of the narrowed scope and the §11.4 compatibility matrix as the #183 definition of done | accept; remaining items become follow-up issues | P1a |
| D20 | Foreign mixed rich HTML + math labels (draw.io) | keep `InlineText`, literal math, passthrough original (§4.1) | P4 |
| D21 | draw.io diagram-wide `math` export policy | `math="1"` only when safe; otherwise literal + warning or explicit confirmation (§11.1) | P6 |

## 18. Rubber-duck review record

An independent rubber-duck critique of the first draft (concept and plan) was run
before publication; it inspected the code cited in §2 but executed nothing. All
findings were accepted; resolutions are applied in this revision.

| # | Severity | Finding (first draft) | Resolution |
|---|---|---|---|
| 1 | blocking | D12 "plain field == envelope source" duplicated text and could be broken by existing mutators (`edit.rs:574`, `board.rs:856`, `view.rs:1843`, `search.rs:442`) | Single source string + syntax-only metadata; per-mutator obligations and tests; D12 moved before P1 (§8) |
| 2 | blocking | Recovery and XMind treated as inheriting serde; they have independent feature-selected versions and a versioned public projection | Persistence matrix with writer selection, reader rejection, downgrade and byte-identity rules (§8, P4 gate) |
| 3 | blocking | Adding math to existing `markdown-v1` notes would change the meaning of old documents; notes limits were misdescribed | `markdown-v1` frozen; math only in opt-in `markdown-v2` (D16); currency corpus gate (§5, §6) |
| 4 | blocking | Literal fallback as an event post-pass is not implementable (disabled extensions emit no events, ranges overlap, reference definitions invisible) | Source-ownership contract, subtree suppression, two classes of "unsupported", P1a feasibility spike (§5) |
| 5 | blocking | `TextMeasure` measures plain strings only; per-run summing cannot wrap mixed paragraphs; painters could re-wrap | `MarkupShaper` contract, retained positioned layout, map-layout integration, cache-key rules (§9.2) |
| 6 | blocking | draw.io `math` is diagram-wide; exporting one formula changes other labels; `html=0` is not a math opt-out; import could invent formatting | D21 export policy, escaping property test, real draw.io rendering checks (§11.1, P6) |
| 7 | blocking | Mixed draw.io rich HTML + math conflicts with `InlineText` exclusivity | D20 import/passthrough policy (§4.1) |
| 8 | blocking | "Never blocks saving" contradicted the 10,000-scalar storage limit; no aggregate or MathML pre-allocation bounds | Storage vs. interpretation vs. layout limits separated; aggregate and cache byte budgets; MathML pre-allocation limits (§7.3, §7.4, §9.3) |
| 9 | major | Stencil text claimed to share the label field | Definition-owned stencil text excluded from #183 (§6) |
| 10 | major | Search projections without replace semantics | D17: search source (visible optional), replace on source only (§8) |
| 11 | major | `TextEdit` reuse assumed to keep IME/undo unchanged; "draft" recovery unspecified | Explicit IME/non-BMP/toolbar tests (§10); D18 drafts not durable (§8) |
| 12 | major | Decisions scheduled after their consumers (D4, D9, D12, D11); P2 changed notes before the flag | Decisions moved before first dependent phase; P1a spikes added; P2 must not change shipped notes (§15, §17) |
| 13 | major | Flag-only fencing let users create content that exports silently flatten | Loss consent/refusal on every unsupported export from P4; limitations shipped with each preview (§11.3, §15) |
| 14 | major | Math font spike lacked acceptance; "equal-or-better rendering" unmeasurable | Concrete spike proofs and fallback guaranteed subset (§7.6); 0.5 pt legacy geometry gate (§7.5) |
| 15 | major | MathML "lossless round-trip" overclaimed | Exact-TeX vs. exact-foreign vs. semantic-equivalence levels; conflict policy (§7.4) |
| 16 | major | Link anti-spoofing hover-only; AccessKit "name change" understated; web gap not addressed; spoken math not localized | Accessible inspect-link action, confusable/bidi warnings (§12); semantic nodes, web sign-off, localized spoken math (§13) |
| 17 | minor | QA commands not reproducible (parallel workspace run, Trunk cwd, fuzz settings, PPTX schema ≠ opens, perf undefined) | Corrected commands and separated check types (§16); benchmark conditions (§9.3) |
| 18 | minor | "Full compatibility" implied; §18 claimed resolutions before they existed | G8 reworded, compatibility matrix §11.4, D19 owner acceptance; this record filled with actual resolutions |

Verified by the review (no change needed): native format version 56; notes
envelope and limits; equation limits; `ENABLE_MATH` present in pulldown-cmark
0.13.4 without default features; draw.io `math` loss on import/export; export
measurement mismatch; 10 locales; opaque Thinoda clipboard HTML; P3 read-only
rendering is not a persistence-ordering error.

Residual risks after revision: P1a spikes may shrink the syntax or math subset;
D7 (XMind equations) may stay unmapped; real draw.io behavior for D21 must be
observed rather than inferred; web accessibility remains a documented limitation.
