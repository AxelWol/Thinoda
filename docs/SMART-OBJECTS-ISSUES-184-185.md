_Last updated: 2026-12-02 08:15:43 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Smart Objects (#184) and data-bound Timeline (#185): contract and plan

Status: **implementation complete.** SO1–SO6 and TL1–TL5 are implemented and
validated; the behavior below is the implementation contract, and unsupported
or degraded behavior remains explicit.

Issues: [#184](https://github.com/AxelWol/Thinoda/issues/184) "Smart Objects"
and [#185](https://github.com/AxelWol/Thinoda/issues/185) "Timeline" (depends on
#184). Project goal: full compatibility with draw.io and XMind projects, files and
features, so interoperability behaviour is part of the contract, not polish.

## 0. Requirements as stated

#184 asks for: a new group of objects for maps and boards, "Smart Objects" with
data binding "like in PowerPoint"; diagram types "like line, stack, circle, etc.";
a dialog with an "Excel-Table-Experience" for adding rows and columns; toggling
title, subtitle, legend, axes and interactive mouse-over value display; research,
tests, docs/README/help updates; concept, plan and Rubber Duck.

#185 asks for: a Smart Object "Interactive / Data-Bound Timeline" whose events
(date/time, display text, description, id, link, ...) are edited in a table, with
selectable event visualizations; same research/test/doc/review obligations.

## 1. Research (sources and what they do and do not establish)

All sources were read on 2026-12-01. They inform vocabulary and user
expectations only. **Thinoda does not claim PowerPoint, Excel, XMind or draw.io
fidelity** for any behaviour below unless a later phase proves it with tests.

| # | Source | Used for |
|---|---|---|
| R1 | Microsoft Support, [Available chart types in Office](https://support.microsoft.com/en-us/office/available-chart-types-in-office-a6187218-807e-4103-9e0a-27cdb19afb90) | Column/bar/line/area each have clustered, stacked and 100% stacked forms; pie shows one series, recommends no negatives and few categories; doughnut can show several series as rings; scatter has two value axes; stacked lines "sum the data", which may be unexpected |
| R2 | Microsoft Support, [Change the data in an existing chart](https://support.microsoft.com/en-us/powerpoint/change-the-data-in-an-existing-chart) and [Update the data in an existing chart](https://support.microsoft.com/en-gb/excel/get-started/update-the-data-in-an-existing-chart) | PowerPoint "Edit Data" opens a worksheet window; changes show in the chart; rows/columns can be switched; series order affects legend and plot |
| R3 | Microsoft Support, [Add or remove titles in a chart](https://support.microsoft.com/en-us/office/excelexp/add-or-remove-titles-in-a-chart) | Chart title and per-axis titles are toggleable; charts without axes (pie, doughnut) have no axis titles |
| R4 | Microsoft Support, [Add or remove data labels in a chart](https://support.microsoft.com/en-us/office/add-or-remove-data-labels-in-a-chart) | Data labels per chart/series/point; position options |
| R5 | Microsoft Q&A, [Hover values in Excel charts](https://learn.microsoft.com/en-au/answers/questions/5030234/hovering-mouse-pointer-over-curve-plot-doesnt-disp) | Excel exposes "Show chart element names on hover" and "Show data point values on hover" as application options (community answer, not a normative spec) |
| R6 | Microsoft Support, [Date systems in Excel](https://support.microsoft.com/en-au/excel/date-systems-in-excel) and [Change the date system...](https://support.microsoft.com/en-us/excel/change-the-date-system-format-or-two-digit-year-interpretation) | Excel stores dates as serial numbers in two date systems (1,462 days apart); pasted serials can shift. Thinoda must not adopt serial dates as its storage model |
| R7 | Microsoft Support, [Add alternative text to a ... chart](https://support.microsoft.com/en-gb/accessibility/office-accessibility/add-alternative-text-to-a-shape-picture-chart-smartart-graphic-or-other-object) and [Write effective alt text](https://support.microsoft.com/en-gb/accessibility/office-accessibility/everything-you-need-to-know-to-write-effective-alt-text) | Alt text applies to the whole chart; good chart alt text conveys the insight, not only the chart type |
| R8 | W3C WAI, [Complex images tutorial](https://www.w3.org/WAI/tutorials/images/complex/) | Charts need a short description plus a long description, typically the data as a table |
| R9 | Microsoft Support, [Create a timeline](https://support.microsoft.com/en-gb/office/graphics-visuals/create-a-timeline) | Office timelines are SmartArt process layouts (Basic Timeline, Circle Accent Timeline) edited as text, **not** data-bound to dates |
| R10 | Xmind, [Xmind Timeline](https://xmind.com/blog/xmind-timeline) (vendor blog, not a format spec) | XMind timelines are a topic *structure*: Vertical, Horizontal, Horizontal (Off-Axis); events are topics ordered by drag and drop, not by date values |
| R11 | IETF [RFC 3339](https://www.rfc-editor.org/rfc/rfc3339) and [RFC 9557](https://www.rfc-editor.org/rfc/rfc9557) | Interchange syntax for date-times with UTC offsets, and the bracketed time-zone-name extension |

Consequences: (a) "line, stack, circle" are user words, resolved in §4.1; (b) a
data-bound timeline is *not* something PowerPoint or XMind provides, so #185 is a
Thinoda feature with explicit interop degradation, not a compatibility port; (c)
hover values are an interactive affordance that static exports cannot carry.

## 2. Current Thinoda architecture this must fit (verified)

| Area | Fact | Citation |
|---|---|---|
| Canvas objects | `CanvasObjectKind` has only `Shape`, `Ink`, `Connector`; `CanvasObject` carries `rect`, `rotation`, `group`, `locked`, `alt_text`, `style`, optional `stencil` | `crates/thinoda-core/src/board.rs:729-760`, `:915-923` |
| Object caps | 20,000 canvas objects per sheet; 10,000 chars board text | `board.rs:21`, `:37` |
| Maps and boards | Every `Sheet` has a `canvas` layer; `SheetRootMode` is `Central` (map) or `Hidden` (board) | `crates/thinoda-core/src/model.rs:678-728`; `board.rs:60-65` |
| Stencils | Versioned JSON packages (schema/DSL v1), SHA-256 pinned definitions, typed clamped parameters, explicit `Limits`, unknown capabilities rejected with diagnostics | `crates/thinoda-core/src/stencil.rs:4-5`, `:62-78`; `stencil_object.rs:23-38`, `:162-180`; `docs/DRAWIO-ARCHITECTURE.md:300-380` |
| Tables | `SceneTable` is a *layout* grid of scene objects (256 tracks, 16,384 slots, merges, stripes); cells hold shapes/labels, not typed values; no spreadsheet editor exists | `crates/thinoda-core/src/scene_table.rs:5-7`, `:20-31`, `:43-60`; `crates/thinoda-app/src/board_table_ui.rs:1-24` |
| Object data | Bounded key/value metadata (32 KiB, 256 properties, 128 tags, 8 KiB links) and link validation; not a record store | `crates/thinoda-core/src/object_data.rs:13-37` |
| Scene commits | Scene mutations commit candidate canvases and roll back on semantic validation failure | `crates/thinoda-core/src/scene_hierarchy.rs:53-64` |
| Data-driven precedent | Sankey: sheet-level semantic data, derived geometry, explicit limits that reject instead of truncating, draw.io `thinodaSankey` extension, export-loss preflight | `crates/thinoda-core/src/sankey.rs:1-20`; `docs/SANKEY.md:199-229`; `crates/thinoda-io/src/drawio.rs:5700`, `:8507` |
| Dates | `schedule.rs` has its own `LocalDate` (years 1-9999), task caps, no time zones; no date/tz crate in the workspace (only `web-time`) | `crates/thinoda-core/src/schedule.rs:10-18`, `:78-92`; `Cargo.toml:69` |
| Persistence | Native format v56, newer versions rejected; board clipboard cap 16 MiB with versioned payloads; recovery separate from autosave | `crates/thinoda-io/src/board_export.rs:15`; `crates/thinoda-core/src/clipboard/board.rs:58-68`; `crates/thinoda-platform/src/lib.rs:21-40` |
| Clipboard transport | `text/plain` readable text + opaque payload in `text/html` | `crates/thinoda-app/src/board_clipboard.rs:1-6` |
| Feature-aware versions | `required_native_version` writes the lowest version able to represent the workbook | `board_export.rs:17-49` |
| XMind private snapshots | Versioned `THINODA-XMIND-*` private snapshots, including pinned/closed stencil closures | `crates/thinoda-io/src/xmind.rs:20-43`, `:1571-1603` |
| Link validation | `ObjectData::validate` checks emptiness, length and control characters only (no scheme policy); `data:page/id,` internal page links | `object_data.rs:21`, `:96-103` |
| Exports | Export formats include SVG/PNG/JPEG/WebP/GIF/PDF, draw.io (+SVG/PNG/HTML), XMind, PowerPoint, Word, Excel, CSV; Excel/CSV are export-only; `ExportLoss` preflight itemises losses; PPTX slides are flattened pictures or editable shapes | `crates/thinoda-io/src/lib.rs:41-68`, `:89-113`; `board_export.rs:265-371`; `presentation.rs:459`, `:652` |
| UI/a11y | egui/eframe 0.37 with AccessKit; canvas hover tooltip shows description/link | `Cargo.toml:53-54`; `crates/thinoda-canvas/src/board_input.rs:2184-2185` |
| i18n / help | Ten locales; help in `crates/thinoda-app/src/help.rs` | `crates/thinoda-app/src/i18n.rs:18-43` |

Binding architectural constraint (repository rule): new shape support uses
versioned JSON definitions and a shared bounded interpreter, never per-shape Rust
variants or renderer branches (`docs/DRAWIO-ARCHITECTURE.md:300-311`). §3 applies
that rule to charts.

## 3. Shared Smart Object architecture (#184, consumed by #185)

### 3.1 Three layers

```mermaid
flowchart LR
  T["DataTable (typed rows/columns, sheet-owned, versioned)"] --> B["Binding (column IDs -> roles)"]
  D["View definition (versioned JSON, pinned by hash)"] --> I["Bounded view interpreter (Rust, generic)"]
  B --> I
  O["Smart object instance (canvas object + options)"] --> B
  O --> D
  I --> S["Derived marks: rect / path / arc / point / text / axis / legend"]
  S --> R["Native + web canvas, SVG/PDF/raster export, draw.io shapes"]
```

1. **`DataTable`** — typed data, independent of any rendering.
2. **View definition** — JSON describing roles, marks, scales, stacking and
   default elements for one chart or timeline variant (e.g. `chart.column`,
   `chart.line`, `chart.pie`, `timeline.horizontal`). Packaged like stencils:
   namespaced ID, `schema`, `dslVersion`, `revision`, `requires` capabilities,
   SHA-256 content hash pinned by each instance. A new variant expressible with
   existing marks/scales is a JSON-only change. A new mark, scale or layout
   primitive is an interpreter capability (`requires`) and version bump.
3. **Instance** — a `CanvasObject` (keeps rect, rotation, group, lock, alt text,
   style) with a new optional `smart: SmartObjectRef` field: `{ table:
   DataTableId, view: {package, definition, hash}, binding, elements, options }`.
   `kind` remains a `Shape` rectangle as the legacy/older-reader fallback,
   mirroring how `stencil` overrides drawing without a new enum variant.
   **`smart` and `stencil` are mutually exclusive**: validation rejects an object
   carrying both (load, paste, import and commit), so no backend can render
   different content for the same object.

**Definition ownership.** Instances never depend on an installed package to
reopen. The workbook owns a deduplicated, hash-keyed closure of every referenced
view definition (and its transitive resources), exactly like embedded stencil
definition closures (native v28, `DRAWIO-ARCHITECTURE.md:351-366`). The same
closure travels in native files, recovery snapshots, board clipboard, the
draw.io extension and the XMind private envelope (§7). A later package update
never rewrites a pinned instance; adopting a new revision is an explicit,
undoable "Update definition" command.

`CanvasObjectKind` gains **no** chart variants. Rust gains one generic module
(proposed `smart_object.rs` + `data_table.rs`) and one interpreter, not per-chart
code paths.

### 3.2 Ownership and identity

- `Sheet.data_tables: BTreeMap<DataTableId, DataTable>` (serde default/skip-empty).
- **v1 ownership is 1:1**: each smart object owns exactly one table; validation
  rejects a table referenced by zero or more than one object at commit. Shared
  tables (one table feeding chart + timeline) are an explicit *unresolved*
  decision (§9 U1); the IDs are designed so sharing can be added without
  migration.
- Deleting the object deletes its table in the same undoable transaction. Undo
  restores object, table, row/column IDs and binding atomically.
- `ColumnId` and `RowId` are opaque, sheet-unique, never reused within a
  document session, and never derived from header text or position. Bindings
  reference `ColumnId`, so rename and reorder never rebind data.
- **Transaction boundary.** `Sheet::commit_scene_canvas`
  (`scene_hierarchy.rs:53-64`) snapshots and restores only `canvas`, and its
  validation runs only through optional `semantic`. Smart Objects therefore need
  a combined candidate of `canvas` **and** `data_tables`, committed or rolled
  back together. Smart-object validation (ownership, bindings, mutual exclusion,
  caps) runs unconditionally, not only when `Sheet.semantic` is present. Failed
  insert, delete, paste or Apply leaves both fields byte-identical to before.
- **Revision.** Each table carries a monotonic `revision`. The instance's
  effective revision is `(object edit revision, table revision, definition
  hash, options hash)`. Render caches and dialog draft conflict detection
  (§5) key on this tuple, so table-only edits are never missed.
- **ID remapping (clipboard/import).** Every ID-bearing field is remapped
  through one table: `DataTableId`, `ColumnId`, `RowId`, binding references,
  per-series overrides (by column or row), and internal page links. Binding
  references that are **unresolved** in the source (for example a deleted bound
  column) are remapped to fresh tombstone IDs that cannot collide with any
  destination ID. A stale reference can never resolve to an unrelated
  destination column.

### 3.3 `DataTable` schema v1

```text
DataTable { id, schema: 1, columns: [Column], rows: [Row], locale_hint? }
Column    { id, name (<=256 chars), kind, format?, unit? }
kind      = Text | Number | Date | DateTime{zone_mode} | Boolean | Link
Row       { id, cells: [Cell] }                 // cells.len() == columns.len()
Cell      = Empty | Text(s) | Number(f64 finite) | Date(LocalDate)
          | DateTime(..) | Boolean(b) | Link(url)
          | Invalid { raw: String, reason: InvalidReason }
```

- `Invalid` preserves the user's raw text whenever input or a type change does
  not fit the column kind. Nothing is coerced to zero, blank or a guessed value.
  Invalid cells are excluded from plotting and counted in diagnostics.
- Numbers are stored locale-independently as finite `f64`; NaN/±inf are
  rejected. **Parsing precedence** for typed or pasted text:
  1. Unambiguous canonical form: optional sign, digits, at most one `.` decimal
     point, optional exponent, and no grouping.
  2. The app locale's decimal and grouping separators, where grouping must be
     well formed (groups of 3).
  3. Text matching both readings with different values (for example `1.234` in
     a comma-decimal locale) is **ambiguous**. Typing shows an interpretation
     preview; a pasted range shows a single per-paste choice, "locale" or
     "canonical", before commit. It is never silently guessed.

  Formatting always uses the locale.
- Dates reuse/extract `schedule::LocalDate` (years 1-9999) rather than adding a
  second civil-date type. Date/time rules are in §6.3 (shared by charts).
- No formulas, references, macros or external links to workbooks in v1
  (non-goal). Text is plain text; rich text in cells is deferred.

### 3.4 Limits (proposed; reject, never truncate)

| Limit | Value | Rationale |
|---|---|---|
| Columns per table | 64 | Grid usability; series cap below |
| Rows per table | 5,000 | Equals `MAX_SCHEDULED_TASKS`; bounded layout |
| Cells per table | 100,000 | Bounded memory/undo snapshots |
| Cell text / name | 4,096 chars | Equals stencil `max_text_chars` |
| Serialized table | 2 MiB | Fits the 16 MiB clipboard cap with headroom |
| Smart objects per sheet | 256 | Derived-scene cache bound |
| Plotted series | 32 | Legend/colour distinguishability |
| Plotted points per object | 20,000 | Paint/hit-test budget |
| Pie/doughnut slices per ring | 64 | Readability; R1 recommends far fewer |
| Timeline events / lanes | 2,000 / 32 | §6.6 |

Rows (5,000) and cells (100,000) are independent caps; both must hold (e.g.
5,000 rows × 20 columns is the largest full-width table).

Edits, pastes, imports and clipboard payloads exceeding a cap fail atomically
with a localized message naming the limit; no partial insertion.

**Two tiers of limits.** The table above lists *editable* limits. Separate
*ingestion* limits (≥ the editable ones, and fixed per reader version) bound
what a reader will even parse: 2 MiB per serialized table, 8 MiB total smart
data per sheet, and the existing 16 MiB clipboard cap. A document from a newer
writer that exceeds this reader's editable limits but not its ingestion limits
is opened read-only for that object, with a diagnostic, and is never cropped.
Content above the ingestion limits is rejected as a load error for that object;
the rest of the file still loads.

**Interpreter work budgets** (trusted, enforced inside the interpreter rather
than by definitions):

| Budget | Limit |
|---|---|
| Expression evaluations per render | 200,000 |
| Ticks per axis | 200 |
| Emitted marks | 50,000 |
| Text runs | 10,000 (total 1 MiB) |
| Hit regions | 25,000 |
| Definition dependency depth | 8 |
| Label-collision iterations | 100,000 |

An *auto* tick unit is chosen so ticks never exceed the cap. A user-fixed tick
unit that would exceed it (for example hourly ticks across 9,999 years) is
rejected at option commit with `tick-budget-exceeded`. A budget exhausted at
render time yields a placeholder with `render-budget-exceeded`, never partial
marks presented as complete.

### 3.5 Diagnostics

Diagnostics come from two pure, bounded, deduplicated functions (max 200 items
plus an overflow count each). Together they feed the grid's diagnostics pane,
the inspector badge and export preflight.

- **Data diagnostics**: `diagnose_data(table, binding, view_def, options)`. They
  depend only on document content and are stable across sizes and themes.
  Codes: `unbound-role`, `missing-column`, `invalid-cell`,
  `negative-in-part-to-whole`, `zero-total`, `percent-stack-negative`,
  `too-many-slices`, `mixed-zone-mode`, `unknown-offset`, `duplicate-event-id`,
  `empty-event-id`, `missing-start`, `missing-title`, `end-before-start`,
  `invalid-end`, `invalid-marker`, `points-clipped` (fixed axis bounds exclude
  values), `events-outside-range`, `value-overflow`, `tick-budget-exceeded`,
  `unsupported-view-capability`, `hash-mismatch`, `limit-exceeded`,
  `unsupported-schema`.
- **Layout diagnostics**: `diagnose_layout(scene_inputs)`. The inputs are those
  of §4.4, including rect, theme, locale and `as_of`. Codes: `label-overflow`,
  `events-clustered`, `render-budget-exceeded`.

A diagnostic never mutates data; fixes are explicit user commands.

### 3.6 Unknown or unsupported data

- Unknown view package/definition or `requires` capability: render a placeholder
  frame with the object title and a diagnostic; retain table, binding and raw
  options unchanged for save (same policy as stencils, `stencil.rs:31-32`).
- Newer `DataTable.schema`, unknown column kinds or unknown fields: a typed
  `DataTable` cannot faithfully hold them. Deserialization therefore goes
  through a two-step envelope: `{ schema, payload: RawJson }`, which is checked
  against ingestion limits first.
  - A known schema whose fields and kinds are all known parses into the typed
    model.
  - Anything else becomes `OpaqueDataTable { schema, raw }`, stored and
    re-serialized byte-for-byte. Its object renders a placeholder with
    `unsupported-schema`, the dialog is disabled, and the object is read-only.
  - Unknown *option* keys on known definitions are retained in an opaque
    `extra` map and written back unchanged.
- Native readers older than the format bump reject the file per the existing
  newer-version policy; no silent downgrade.

## 4. Chart vocabulary and elements (#184)

### 4.1 Resolving "line, stack, circle"

Stacking is a **mode**, not a chart type (R1). Resolution:

| User word | Thinoda v1 meaning | Definitions |
|---|---|---|
| line | Line chart, optional markers; stacking `none`/`stacked`/`percent` | `chart.line` |
| stack | Stacking mode on column, bar, area and line | `stacking` option on `chart.column`, `chart.bar`, `chart.area`, `chart.line` |
| circle | Circular part-to-whole: pie and doughnut | `chart.pie`, `chart.doughnut` |
| etc. | Clustered column, bar, area, XY scatter | `chart.column`, `chart.bar`, `chart.area`, `chart.scatter` |

Assumption recorded: "circle" means pie/doughnut, not radar, bubble or SmartArt
"cycle" (§9 U2). Stacked line is offered but its inspector shows R1's caveat that
values are summed. **Out of v1:** 3-D charts (perspective distorts values),
combo/secondary axis, bubble, radar, waterfall, histogram/box, treemap/sunburst,
stock, maps, trendlines, error bars, logarithmic axes, PowerPoint-native chart
parts. Each is a later JSON definition or capability, not a fork.

### 4.2 Binding roles

| View | Required roles | Optional |
|---|---|---|
| column/bar/line/area | `category` (Text/Date/Number), `values` (1-32 Number columns) | per-series colour |
| pie | `category`, one `value` column | — |
| doughnut | `category`, `values` (1-8 rings) | — |
| scatter | `x` Number/Date, `y` 1-32 Number | per-series label |

"Plot by rows/columns" (R2 switch) is a binding transform stored as
`orientation: series_from_columns | series_from_rows`, not a data rewrite.
Series identity is tagged: `SeriesKey::Column(ColumnId)` or
`SeriesKey::Row(RowId)`.

- *Columns* orientation: the categories are the rows. Their labels come from
  the bound `category` column; if it is unbound, the 1-based row ordinal is
  used. The series are the bound value columns.
- *Rows* orientation: the categories are the bound value columns, labelled by
  column name. The series are the rows, named by their `category` cell and
  ordered by row order unless the user reorders them. Only Number columns are
  eligible; non-Number value columns are excluded with `unbound-role`.
- Colour, label and order overrides are stored per `SeriesKey`. Overrides for
  the inactive orientation are retained, not discarded, so switching back
  restores them.
- The series cap (32) applies after switching. A switch that would exceed it is
  rejected with `limit-exceeded`.
- Series order follows binding order and drives legend and plot (R2).
- Unbound or missing references produce diagnostics and a placeholder plot.
  They are never auto-rebound by name.

**Scatter with Date x.** Date and DateTime x-values use a continuous civil-time
scale: days, or seconds since 0001-01-01T00:00 floating, computed with
epoch-independent integer arithmetic, so that unequal intervals are spaced
proportionally (never categorically). A row lacking a valid x **or** y for a
series is skipped for that series and counted under `invalid-cell`. When every
point shares one x, the domain is padded by ±1 tick unit and the points render
centred. Tick formatting uses the auto calendar units of §6.6.

### 4.3 Element toggles (inspector + persisted options)

| Element | Options | Not applicable |
|---|---|---|
| Title | show, text (plain, ≤256) | — |
| Subtitle | show, text | — |
| Legend | show, position top/right/bottom/left | single-series column/bar/line defaults off |
| Category / X axis | show, title show+text, tick labels, gridlines | pie, doughnut (R3) |
| Value / Y axis | show, title, gridlines, min/max auto or fixed, number format | pie, doughnut |
| Data labels | off / value / category / percent (part-to-whole only) | — |
| Hover values | on/off: tooltip with series, category, formatted value | static exports (§7) |
| Empty cells | gap (default) / zero / connect (line only) | — |

Fixed axis bounds that hide data emit `points-clipped` in the inspector (the
data stays in the table). Toggling an element is one undoable edit.

### 4.4 Rendering contract

The interpreter maps table + binding + view + options + rect + theme + locale +
`as_of` to a bounded `SmartScene` (marks, text runs, hit regions, accessible
summary). It is pure and deterministic. It is cached by the effective revision
(§3.2) plus size, theme, locale and `as_of`, and shared by native, web and all
vector/raster exports. `as_of` (used only by the optional "today" marker, §6.3)
is captured once per interaction frame or export job and passed explicitly; the
interpreter never reads a clock. Colours come from the sheet theme palette;
per-series overrides are stored by `SeriesKey`. Text never exceeds its region
silently: labels are elided with `…`, and the full text stays in tooltip and
accessible output. Non-finite coordinates are an interpreter error.

**Arithmetic (normative; golden-tested).** All sums use `f64` and are checked:
any non-finite intermediate yields `value-overflow` and a placeholder for that
object. It is never clamped.

- *Stacked* (column/bar/area/line): two baselines per category. Positive values
  stack upward from 0 in series order; negative values stack downward from 0 in
  series order. Missing or `Invalid` members contribute nothing, and gaps follow
  the "empty cells" option.
- *100 % stacked*: the denominator per category is the sum of the absolute
  values of the valid members, `Σ|v|`. Each segment is `v / Σ|v|`, drawn on its
  signed side, so the positive and negative extents together span 100 %.
  Negatives raise `percent-stack-negative` because the result is
  easy to misread. A zero denominator (all members zero or missing) draws no
  segment for that category and raises `zero-total`.
- *Pie*: valid values `> 0` form the slices; the denominator is their sum.
  Negative values are excluded (`negative-in-part-to-whole`) and zero values are
  omitted from the arcs but listed in the legend. If no positive value remains,
  a placeholder is shown with `zero-total`.
- *Doughnut*: the pie rule applied independently per ring. Each ring has its own
  denominator.
- *Percent data labels* use the same denominator as the geometry.

## 5. Spreadsheet-like data editing contract (#184)

Select one Smart Object and choose **Edit data…** from the Format Panel’s
**Data** tab, **Data** in the right-click menu, or **Actions** in the floating
selection menu. Chart and timeline settings also live in the Format Panel’s
**Data** tab. The editor is a resizable window with the live preview beside or
below the grid; its body scrolls independently of **Apply** and **Cancel**.

| Capability | Contract |
|---|---|
| Grid | Header row (column name + kind icon), row numbers, frozen header, virtualized rows |
| Selection | Single cell, rectangular ranges, whole row/column; Shift+arrows extend |
| Navigation | Arrows, Tab/Shift+Tab, Enter/Shift+Enter, Home/End, Ctrl+Home/End, PageUp/PageDown |
| Editing | Type to replace, F2/double-click to edit in place, Esc cancels cell edit, Delete clears selection |
| Structure | Insert row above/below, insert column left/right, delete, move up/down/left/right (keyboard + drag) |
| Column kind | Change kind with a conversion preview listing cells that would become `Invalid`; confirm required |
| Clipboard | Copy range as TSV (`text/plain`) + HTML table; paste TSV/HTML table into the range; paste may grow the table within caps; Excel/Sheets/Calc are external sources, not a fidelity claim |
| Binding | Role pickers per view (§4.2), "Switch rows/columns", series order |
| Diagnostics | Pane with §3.5 codes; selecting one focuses the cell |
| Transaction | Dialog edits are a draft with live preview; **Apply** commits one undoable document edit; **Cancel** discards; in-dialog undo/redo is local to the draft |
| Not in v1 | Formulas, fill handle, sort/filter UI (timeline has its own sort command §6.5), cell styling, merged cells, multiple sheets |

Locked objects do not allow editing. Concurrent canvas mutation of the same
object while the dialog is open (e.g. undo) invalidates the draft with an
explicit "object changed" prompt; it never overwrites newer state silently.

## 6. Timeline (#185) — a Smart Object view family

### 6.1 Dependency rule

A timeline is a smart object whose view definition belongs to the `timeline.*`
family. It uses the #184 `DataTable`, binding, diagnostics, dialog, persistence,
clipboard and export paths. **It defines no independent data store or binding
mechanism.** Its only additions are a column-role profile (§6.2), a
deterministic ordering rule (§6.5), and timeline layout capabilities for the
interpreter (§6.6). Date/time semantics (§6.3) are *shared table semantics*
delivered by #184 (SO1) and the continuous time scale by SO2; Timeline consumes
them rather than owning them.

### 6.2 Event column roles

| Role | Kind | Required | Rule |
|---|---|---|---|
| `event_id` | Text | yes | Trimmed, 1-128 chars, unique by exact string per timeline; user-visible and editable; used for import/merge and references |
| `start` | Date or DateTime | yes | §6.3 |
| `end` | same kind/zone mode as `start` | no | Empty = point event; equal = zero-length span shown as point; see row lifecycle below |
| `title` | Text | yes | Display text on the timeline |
| `description` | Text | no | Plain text ≤4,096; shown in popover/focus and accessible output |
| `link` | Link | no | Validated by a new `link_policy` (§6.4); 8 KiB like `object_data` |
| `lane` | Text | no | Category → swimlane and colour |
| `marker` | Text enum | no | `dot`, `diamond`, `flag`, `bar`, `callout`; invalid value → default + diagnostic |

`RowId` remains the internal identity (selection, undo, in-document references).
`event_id` is the user identity. Duplicate/empty IDs render the events but raise
`duplicate-event-id`/`empty-event-id` and block operations that need a unique key
(future import-merge). Insert-from-template generates `E1`, `E2`, … unique IDs.

**Row lifecycle.** Structural errors are rejected at commit; semantic errors are
editable and visible. A row's values are **never** swapped, defaulted or
converted to change the event's meaning.

| Row state | Rendering | Diagnostic |
|---|---|---|
| Empty or `Invalid` `start` | Not positionable: listed in an "Unplaced events" strip/count and in the accessible list and grid | `missing-start` / `invalid-cell` |
| Valid start, `Invalid` end | Point at start with a broken-span error marker (it does not silently become a point event) | `invalid-end` |
| `end < start` | Point at start with a reversed-span error marker; values not swapped | `end-before-start` |
| Empty `title` | Rendered with placeholder text "(untitled)" | `missing-title` |
| Invalid `marker` | Default marker | `invalid-marker` |
| Row exceeding caps | Whole edit rejected (structural) | — |

### 6.3 Date, time and time-zone policy (shared table semantics)

- `Date`: civil date, no zone. Years 1-9999 (proleptic Gregorian, matching
  `LocalDate`). BCE, geological and partial dates (year-only/month-only) are
  deferred (§9 U4).
- `DateTime{zone_mode}` is chosen **per column**:
  - `Floating`: civil date-time without zone ("09:00 wherever it happens");
    displayed as entered, never shifted by the viewer's zone.
  - `Offset`: instant with a fixed UTC offset (RFC 3339); ordered by UTC;
    displayed in the column's display offset (default: as entered).
  - IANA zone names (RFC 9557 brackets) and DST-aware arithmetic are **deferred**
    because the workspace has no time-zone database; adding one is a dependency
    decision (§9 U3). Bracketed names on paste are kept as `Invalid` raw text, not
    dropped or guessed.
- A value whose mode differs from its column becomes `Invalid` (raw kept,
  `mixed-zone-mode`).
- **Accepted DateTime grammar** (v1 subset of RFC 3339):
  `YYYY-MM-DD[T| ]hh:mm[:ss]` plus, for `Offset` columns, `Z` or `±hh:mm`, where
  `|offset| ≤ 23:59`. Fractional seconds and leap seconds (`:60`) are not
  accepted and become `Invalid` with a specific reason; they are never rounded.
- `-00:00` means "UTC, but local offset unknown" (RFC 3339 §4.3). It is stored
  as an *unknown-offset* flag, ordered as UTC, displayed as `-00:00`, and raises
  `unknown-offset`. It is never rewritten to `Z` or `+00:00`.
- Stored form: civil fields plus offset minutes. Ordering uses UTC instants in
  64-bit seconds since 0001-01-01T00:00Z. An offset value whose UTC instant falls
  outside years 1-9999 (for example `0001-01-01T00:30+01:00`) is `Invalid`
  (`out-of-range`).
- Seconds precision.
- Input: the grammar above is always accepted. Locale short formats are accepted
  with a preview of the interpreted value; ambiguous day/month input is shown,
  never silently assumed.
  Excel serial numbers are **not** interpreted as dates (R6 date-system risk);
  pasting a number into a date column yields `Invalid` with a hint.
- "Today" marker: optional, off by default, and per object. Its position comes
  from the explicit `as_of` render input (§4.4).
  - Live canvas: `as_of` is the local clock at frame time.
  - Exports: `as_of` is fixed once at job start, and the preflight states it.
  - Date and Floating columns compare against the viewer's local civil date and
    time. Offset columns compare against the UTC instant.
  - A midnight rollover invalidates the cache via the `as_of` key.

### 6.4 Descriptions and links

Descriptions appear in the focus/details popover, optionally below titles
(toggle), and in accessible output. Links open only by explicit action (popover
button, Ctrl/Cmd+click, keyboard Enter on a focused event), never on hover. Web
opens a new tab with `noopener`.

`ObjectData::validate` (`object_data.rs:96-103`) checks only emptiness, length
and control characters; it does **not** enforce schemes. SO1 therefore adds an
explicit shared `link_policy` module, applied at both input/import and
activation:

- *External*: `http`, `https`, `mailto` only. `javascript:`, `vbscript:`,
  `file:` and other schemes are rejected at input. Rejected values on import are
  kept as `Invalid` raw text, never opened.
- *Internal*: draw.io page links (`data:page/id,…`, `object_data.rs:21`) are a
  distinct `InternalLink` variant, not an external URL.
  They are remapped on paste/import with the ID table (§3.2). An unresolvable
  target is kept, shown as broken and not activatable.

### 6.5 Ordering

Display order is computed, not taken from row order. The comparator applies
these keys in order:

1. Start instant.
   - `Date` columns compare as civil dates.
   - `Floating` columns compare as civil date-times.
   - `Offset` columns compare as UTC instants.
   - Because `start` and `end` share one column kind and mode, one timeline never
     compares across kinds.
2. Point events before spans.
3. Shorter spans before longer ones.
4. Row order, as the final tie-breaker.

Unplaced rows (§6.2) are listed after placed ones in row order. Equal keys never
reorder between renders. Row order is user-controlled; an explicit undoable
"Sort rows by start" command exists in the dialog.

### 6.6 Visualization policy

| Option | Values (v1) | Default |
|---|---|---|
| Orientation | horizontal, vertical | horizontal |
| Layout | single axis, alternating (off-axis, cf. R10), lanes by `lane` | alternating |
| Time scale | proportional, equal spacing (sequence) | proportional |
| Ticks | auto (hour/day/week/month/quarter/year/decade) or fixed unit | auto |
| Marker | from `marker` column; else point = dot, span = bar | — |
| Labels | title, title + date, title + date + description | title + date |
| Elements | title, subtitle, legend (lanes), axis, hover popover | same toggles as §4.3 |

Collisions: labels stack in up to 4 tiers per side. Remaining collisions
collapse into a visible "+N" cluster that expands on focus/details and is listed
in full in accessible output and the grid. Nothing is hidden without an
indicator (`events-clustered` / `label-overflow` diagnostics). Events outside a
user-fixed visible range are counted (`events-outside-range`). Caps: 2,000
events, 32 lanes.

**Sequence (equal spacing) mode.** Equal spacing is a *non-duration*
representation, and it does not draw proportional bars.

- Each distinct start instant gets one slot; tied starts share it, stacked per
  the comparator.
- A span renders as a start marker with a "→ end date" label and a distinct
  bracket glyph, never as a bar whose length implies duration.
- The inspector and the accessible summary state "spacing not proportional to
  time".

**Static exports of clusters.** A static artifact cannot expand "+N".

- Clustered events, and descriptions not shown inline, are emitted into an
  accompanying *event table*: a text block beside the timeline in
  SVG/PDF/Word/PPTX, or an `aria-describedby` table in HTML/SVG.
- Raster formats (PNG/JPEG/WebP/GIF) cannot carry that table. Whenever clusters
  or hidden descriptions exist, the preflight lists the unconditional loss item
  `SmartObjectEventDetailsOmitted`, independent of the hover toggle.

### 6.7 Relationship to existing features

- **Scheduling/Gantt** (`schedule.rs`, `gantt.rs`): timeline has no dependencies,
  calendars, durations-in-workdays or resources and does not read/write
  `SchedulingData`. A future "timeline from tasks" import is out of scope.
- **XMind timeline structure** (R10): an XMind timeline is topics in a layout,
  not data. Imports keep it as topics (no automatic conversion). A later explicit,
  previewed "Convert topics to timeline" command is a candidate, not v1.

## 7. Platform, persistence, clipboard and export behaviour

| Surface | Contract |
|---|---|
| Native & web | Same core model, interpreter and dialog (egui); web dialog docks on narrow viewports; browser clipboard permission failures show a message, never partial paste |
| Native file | Feature-aware version: `required_native_version` (`board_export.rs:45`) returns the new version **only** when a workbook contains smart objects or data tables. Ordinary documents keep their current version. Round-trip is exact (`float_roundtrip` is already enabled). Older readers reject newer files per the existing policy. Lands in **SO1**, before any insertion path exists |
| Recovery | Uses native serialization. Tables and the definition closure are included in snapshots. An *unapplied dialog draft* is not part of the document and is not recovered after a crash; help discloses this |
| Clipboard (board) | Feature-aware payload version (SO1). The payload carries the object, table and view closure. IDs are remapped per §3.2, including unresolved references. Caps are validated atomically. `text/plain` carries the table as TSV |
| Undo memory | Tables shared via `Arc` across snapshots and counted once, like stencil definitions |
| SVG / PDF / PNG / JPEG / WebP / GIF | Static rendering from `SmartScene`. Hover popovers are omitted (`ExportLoss::SmartObjectInteractivityDropped` when hover is enabled). Clusters and hidden descriptions follow §6.6: an event table where the format allows, otherwise `SmartObjectEventDetailsOmitted` unconditionally |
| draw.io (+SVG/PNG/HTML) | Editable grouped shapes and text of the rendered chart, plus a versioned `thinodaSmartObject` extension on the group cell. The extension carries the table, binding, options and definition closure, and is bounded and validated on import like `thinodaSankey`. It records the ordered set of owned child cell IDs and a canonical **public-rendering fingerprint** (a SHA-256 over geometry, value and style of those cells). On import, the smart object is restored only if the cell set and fingerprint match. Otherwise the cells import as plain shapes with a warning, and the semantic data is not reapplied, so edits made in another editor are not overwritten. Loss item: `SmartObjectsFlattenedForOtherEditors` |
| XMind | XMind has no data-bound object, so the public XMind projection loses the data (`SmartObjectsDropped`). The **mandatory** Thinoda round-trip uses the existing private snapshot mechanism (`xmind.rs:20-43`, including `THINODA-XMIND-STENCIL-3` closed stencils, `:1571-1603`). A new versioned `THINODA-XMIND-SMART-1` envelope carries tables, instances and the definition closure, with feature-envelope guards and a public-projection freshness check. A stale projection (edited in XMind) falls back to the public content with a warning |
| PowerPoint | Picture or editable shapes via existing paths; no native `c:chart`/embedded workbook in v1; loss `SmartObjectDataNotEditableInTarget` |
| Word | As existing flattened behaviour plus the same loss item |
| Excel / CSV | Existing outline exports unchanged in v1; "Export table as CSV" from the dialog is a candidate (SO5), with formula-injection neutralisation (`=`, `+`, `-`, `@` prefixes) |

## 8. Accessibility

- Short description: `alt_text` if set; otherwise an auto summary ("Column chart,
  3 series, 12 categories, values 4–98; title …"). Per R7 the inspector prompts
  for insight-bearing alt text and does not claim the auto summary is sufficient.
- Long description (R8): AccessKit exposes a "Data table" node listing the bound
  data and diagnostics; the dialog grid is fully keyboard operable with row/
  column headers announced.
- Keyboard focus can move into a selected chart/timeline (series → points, or
  events in display order). Focus opens a **details** popover with the same
  values, descriptions and link actions.
- The "hover values" toggle controls **pointer hover only**. Keyboard details,
  and the inspector "Show details" action for the selected point or event,
  remain available whatever the toggle state. Disabling hover never removes the
  keyboard route to descriptions or links.
- Colour is never the only channel: legend order matches plot, line markers and
  lane labels differentiate series; theme palettes meet 3:1 non-text contrast
  against the plot background (verified in tests).
- Reduced motion: no animated transitions.

## 9. Unresolved decisions (need owner input; defaults used by this plan)

| ID | Decision | Default assumed |
|---|---|---|
| U1 | Shared tables across several objects | 1:1 ownership in v1 |
| U2 | "circle" = pie/doughnut (not radar/bubble/cycle) | pie + doughnut |
| U3 | Add a time-zone database dependency (size/Wasm impact) for IANA zones | Floating + fixed offset only |
| U4 | Partial and BCE dates for history timelines | Deferred |
| U5 | Smart objects attachable inside topics (map content) vs canvas-only | Canvas layer on map and board sheets |
| U6 | Native PowerPoint chart export (`c:chart` + embedded xlsx) | Out of v1 |
| U7 | Feature flag for staged rollout (no existing runtime feature-flag mechanism was found; this would need a new setting) | No new rollout flag in v1; insertion is enabled after SO6/TL5 acceptance, and documents containing smart objects always open and render |

## 10. Phased plan — #184 Smart Objects

Each phase ends with focused tests, a written critique, and a commit staging only
owned files by explicit pathspec. App tests use
`rtk cargo test -p thinoda-app --lib -- --test-threads=1`.

| Phase | Scope | Exit criteria |
|---|---|---|
| SO0 | This contract + Rubber Duck + issue comments | Reviewed; U1–U7 defaults acknowledged |
| SO1 | `data_table.rs`, `link_policy`, shared date/time semantics (§6.3: `Date`, `DateTime{Floating\|Offset}`, grammar, `-00:00`, range), numeric parsing precedence, limits (editable + ingestion), opaque unknown-schema envelope, data diagnostics, undoable commands (set range, insert/delete/move row/col, change kind with `Invalid` preservation), combined canvas+tables candidate/rollback with unconditional validation, revision tuple, ID remap incl. tombstones, `smart`/`stencil` exclusivity, **feature-aware native + clipboard versioning and definition-closure serialization** | Unit + property tests (round-trip, caps reject atomically, no coercion, rollback leaves both fields identical, ordinary docs keep their version); negative N1–N4, N13–N17 |
| SO2 | View-definition schema + bounded interpreter with work budgets; normative stacking/percent/pie arithmetic; continuous civil-time scale for date axes; orientation-aware series keys; built-in JSON for column/bar/line/area (×stacking), pie, doughnut, scatter (Number/Date x); hashing/pinning; `SmartScene`; layout diagnostics | Golden scene tests per definition incl. signed stacks, zero denominators, overflow, unequal date intervals, single-x domain; budget rejection; unknown capability placeholder; N5–N8 |
| SO3 | Canvas integration: insert gallery, render native/web, resize, element-toggle inspector, hover tooltip + keyboard details, accessibility summary/node, theme | Canvas + AccessKit tests; web build; screenshot checks |
| SO4 | Data dialog (§5) with binding UI (orientation switch), TSV/HTML clipboard with ambiguity choice, conversion preview, diagnostics pane, draft/apply with revision-tuple conflict detection | UI tests for keyboard matrix; paste caps; locked read-only; N10–N11 |
| SO5 | Recovery verification, export rendering and `ExportLoss` items, draw.io extension (closure + fingerprint), XMind private envelope `THINODA-XMIND-SMART-1`, PPTX/Word losses, optional CSV table export | Round-trip native/clipboard/draw.io/XMind-in-Thinoda; preflight tests; stale extension and stale XMind projection fallback; N9, N12, N18 |
| SO6 | README, built-in help, `docs/` feature matrix, 10 locales, browser specs, integrated Rubber Duck | All docs updated honestly; review findings fixed |

No phase may expose an insertion, paste or Apply path that persists smart
content before SO1's versioning/serialization guard is in place.

## 11. Phased plan — #185 Timeline (starts after SO1/SO2 land)

| Phase | Depends on | Scope | Exit criteria |
|---|---|---|---|
| TL0 | SO0 | Contract sections §6, §12.2 | Reviewed with #184 |
| TL1 | SO1 | Event role profile, row lifecycle (§6.2), ID uniqueness diagnostics, ordering comparator, "Sort rows by start" command (date/time semantics already delivered by SO1) | Comparator tests incl. mixed point/span ties; lifecycle tests; T-N1–T-N4, T-N7, T-N8, T-N10 |
| TL2 | TL1, SO2 | Interpreter capabilities `lane-layout`, `label-collision`, `sequence-scale`; JSON `timeline.horizontal`/`timeline.vertical` with layout options; `as_of` today marker | Golden layouts; "+N" invariant (no hidden event without indicator); sequence mode draws no proportional bars; tick-budget rejection; T-N5, T-N11, T-N12 |
| TL3 | TL2, SO3, SO4 | Timeline template columns in dialog, details popover with description/link, keyboard event navigation, link activation via `link_policy` | UI + AccessKit tests; T-N6; hover-off still exposes keyboard details |
| TL4 | TL3, SO5 | Timeline export/interop: event table for clusters, `SmartObjectEventDetailsOmitted`, today-marker `as_of` disclosure | Export + draw.io/XMind round-trip tests; T-N9, T-N13 |
| TL5 | TL4, SO6 | Docs/help/README/locales for timeline; integrated review | Docs honest; review findings fixed |

## 12. QA matrices

### 12.1 Smart Objects — acceptance (A) and negative (N)

| ID | Case | Expected |
|---|---|---|
| A1 | Insert each v1 chart on a map sheet and a board sheet | Renders identically native/web; one undo removes object + table |
| A2 | Edit cells, add/remove rows/columns, Apply | One undo step; chart updates; IDs stable |
| A3 | Rename/reorder a bound column | Binding preserved by `ColumnId` |
| A4 | Switch rows/columns; reorder series; switch back | Legend and plot follow binding order; overrides per `SeriesKey` restored after switching back |
| A5 | Toggle each element in §4.3 | Persisted; reopen identical; N/A elements hidden for pie/doughnut |
| A6 | Hover and keyboard focus a point; then disable hover | Same values in tooltip and details; with hover off, pointer tooltip hidden but keyboard details and "Show details" still work |
| A7 | Copy object, paste to other sheet/document | Independent table, remapped IDs; TSV in plain text |
| A8 | Paste TSV from external spreadsheet | Typed cells; non-matching cells `Invalid` with raw text |
| A9 | Save/reopen, recovery restore, draw.io export→import in Thinoda | Exact round-trip; draw.io shows editable shapes |
| A10 | Screen reader on chart and dialog | Summary + data table announced; headers announced |
| A11 | Locale switch (de, fr, pt-BR) | Decimal/date formatting changes; stored values unchanged |
| N1 | Paste exceeding rows/cells/bytes cap | Rejected atomically with limit message |
| N2 | Text into Number column; serial number into Date column | `Invalid` with raw text, excluded from plot, diagnostic |
| N3 | Change column kind losing values | Preview lists affected cells; cancel leaves data intact |
| N4 | Delete a bound column | Warning; if confirmed, `missing-column` placeholder, no auto-rebind |
| N5 | Pie with negative/zero values; all-zero total | Negatives excluded (`negative-in-part-to-whole`); zeros omitted from arcs but in legend; no positive value → `zero-total` placeholder |
| N6 | 100% stacked with negatives; category with all members zero | Segments `v/Σ\|v\|` on signed sides (golden values); `percent-stack-negative`; zero category draws nothing + `zero-total` |
| N7 | Unknown view capability / hash mismatch / newer table schema / unknown column kind / unknown option key | Placeholder or read-only; opaque payload; save round-trips byte-identical |
| N8 | NaN/inf in file; finite values whose stacked sum overflows `f64` | NaN/inf: object load error with diagnostic; overflow: `value-overflow` placeholder; no crash, no clamping |
| N9 | Tampered draw.io extension (oversize, bad hash); cells edited/deleted/duplicated in draw.io with extension kept | Fingerprint/cell-set mismatch → plain shapes with warning, other-editor edits preserved; rest of file loads |
| N10 | Dialog open while object undone/deleted or table-only revision changes | "Object changed" prompt; no overwrite |
| N11 | Locked object | Dialog read-only; no edits applied |
| N12 | Export with hover enabled | Preflight lists interactivity loss |
| N13 | Insert/delete/paste/Apply fails validation mid-commit | Canvas and `data_tables` both identical to pre-state; no orphan table or dangling reference |
| N14 | Save a document without smart objects; save one with | First keeps prior native version; second writes the new version; older reader rejects only the second |
| N15 | Delete bound column → copy object → paste into document whose IDs collide | Binding stays unresolved (tombstone), never binds the colliding destination column |
| N16 | Object carrying both `smart` and `stencil` (file, paste, draw.io) | Rejected with diagnostic; no ambiguous rendering |
| N17 | Paste `1.234` and `1.234,5` under de locale | Ambiguous values trigger the per-paste choice; unambiguous ones parse; nothing guessed |
| N18 | Reopen after removing/updating the built-in definition package | Renders from embedded closure; pinned revision unchanged until explicit update |

### 12.2 Timeline — acceptance (T-A) and negative (T-N)

| ID | Case | Expected |
|---|---|---|
| T-A1 | Insert timeline template; add events with point and span | Ordered by §6.5; markers per kind |
| T-A2 | Switch orientation, layout, scale, labels | Persisted; deterministic layout |
| T-A3 | Lanes by category | Up to 32 lanes; legend lists lanes |
| T-A4 | Description and link in popover; activate link by keyboard | Opens only on explicit action |
| T-A5 | Floating vs offset columns | Floating never shifts; offset ordered by UTC |
| T-A6 | Dense events | Tiered labels then "+N" cluster; all events in accessible list |
| T-A7 | Same timeline table also drives a chart (if U1 approved) | Both consume one table; otherwise copy is explicit |
| T-N1 | Duplicate / empty `event_id` | Rendered; diagnostic; key-requiring ops blocked |
| T-N2 | `end < start`; `Invalid` end; empty/`Invalid` start; empty title | Per §6.2 lifecycle: reversed/broken-span error marker at start (values never swapped), unplaced strip for missing start, "(untitled)"; matching diagnostics |
| T-N3 | Mixed zone modes / bracketed IANA name / `-00:00` / fractional or leap second pasted | `Invalid` raw kept (`mixed-zone-mode`, reason codes); `-00:00` kept with `unknown-offset` |
| T-N4 | Ambiguous `03/04/2025` input | Preview shows interpretation before commit |
| T-N5 | > 2,000 events or > 32 lanes; fixed hourly ticks across years 1–9999 | Rejected atomically; tick option rejected with `tick-budget-exceeded` |
| T-N6 | `javascript:`/`file:` link; internal page link to deleted page | External rejected at input, kept `Invalid` on import; internal shown broken, not activatable |
| T-N7 | Equal start times with mixed point/span events and different span lengths | Full §6.5 comparator (points, then shorter spans, then row order); identical across renders/exports |
| T-N8 | Year 0 / 10000; `0001-01-01T00:30+01:00` | Rejected as `Invalid` (`out-of-range`) |
| T-N9 | XMind timeline import | Remains topics; no automatic conversion |
| T-N10 | Sparse events (2) spanning 0001–9999 with auto ticks | Auto unit chosen within tick budget; renders promptly |
| T-N11 | Sequence mode with spans | No proportional bars; "→ end" labels; "not proportional" in summary |
| T-N12 | Today marker across midnight; export | Cache invalidated by `as_of`; export uses captured `as_of` stated in preflight |
| T-N13 | PNG export of a timeline with "+N" clusters and hover disabled | `SmartObjectEventDetailsOmitted` listed; SVG/PDF include event table |

## 13. Rubber Duck critique and corrections

An independent rubber-duck review of the first draft (concept and plan) produced
24 findings. All were accepted; each is resolved in the referenced section.
The review evidence is recorded here; SO0's exit criterion additionally needs
owner acknowledgement of U1–U7.

### 13.1 Findings and resolutions

| # | Sev. | Finding | Resolution |
|---|---|---|---|
| 1 | High | `commit_scene_canvas` rolls back only `canvas`; tables could orphan | §3.2 combined canvas+tables candidate, unconditional validation; N13 |
| 2 | High | Versioning arrived in SO5, after insertion paths | §7 feature-aware version in SO1; §10 guard rule; N14 |
| 3 | High | Typed `DataTable` cannot preserve unknown schemas | §3.6 opaque envelope; §3.4 editable vs ingestion limits; N7 |
| 4 | High | Definition closure ownership undefined for native/draw.io | §3.1 workbook-owned closure on every lossless surface; N18 |
| 5 | High | XMind preservation left conditional although private snapshots exist | §7 mandatory `THINODA-XMIND-SMART-1` envelope (verified `xmind.rs:20-43`, `:1571-1603`) |
| 6 | High | Row caps do not bound interpreter work | §3.4 work budgets; tick rejection; T-N5, T-N10 |
| 7 | High | Row/column switch incompatible with `ColumnId`-keyed series | §4.2 `SeriesKey` + orientation rules; A4 |
| 8 | High | Stacking/percent/pie arithmetic untestable | §4.4 normative arithmetic; N5, N6, N8 |
| 9 | High | Date semantics placed in dependent #185 phases | §6.1/§6.3 shared, delivered by SO1/SO2; §11 TL1 narrowed |
| 10 | Med | Date-valued scatter lacked axis contract | §4.2 continuous civil-time scale |
| 11 | Med | Invalid timeline rows lacked lifecycle; T-N2 malformed | §6.2 row lifecycle table; T-N2 rewritten |
| 12 | Med | T-N7 contradicted comparator | §6.5 comparator list; T-N7 rewritten |
| 13 | Med | Sequence mode implied durations | §6.6 non-duration representation; T-N11 |
| 14 | Med | DateTime subset, `-00:00`, boundary range | §6.3 grammar/offset/range rules; T-N3, T-N8 |
| 15 | Med | "Today" broke pure render contract | §4.4 explicit `as_of` input; §6.3; T-N12 |
| 16 | Med | Revision and diagnostic inputs underspecified | §3.2 revision tuple; §3.5 data vs layout diagnostics; N10 |
| 17 | Med | Locale numeric ambiguity | §3.3 parsing precedence + ambiguity choice; N17 |
| 18 | Med | Clipboard remap of unresolved references | §3.2 tombstone remap; N15 |
| 19 | Med | draw.io stale detection undefined | §7 cell set + public-rendering fingerprint; N9 |
| 20 | Med | Cited link validator lacks scheme policy (verified `object_data.rs:96-103`) | §6.4 new `link_policy`, internal vs external; T-N6 |
| 21 | Med | Hover toggle removed keyboard details | §8 hover affects pointer only; A6 |
| 22 | High | Static cluster export loses details silently | §6.6 event table / unconditional `SmartObjectEventDetailsOmitted`; T-N13 |
| 23 | Med | `smart` + `stencil` conflict | §3.1 mutual exclusion; N16 |
| 24 | Low | Review claimed complete with empty §13.1 | This table |

Additional self-review fixes: `points-clipped` added to the §3.5 codes; the
rows/cells caps clarified as independent; U7 notes that no feature-flag
mechanism exists today. After the SO6/TL5 acceptance gates passed, v1 ships
without adding a new rollout setting; the recovery row was also reworded.
