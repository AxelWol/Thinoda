_Last updated: 2026-12-04 09:40:36 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# SmartArt Diagrams for Thinoda Smart Objects

Status: **implemented** (phases SA1–SA6).

## 1. Overview

SmartArt Diagrams extend Thinoda's Smart Objects architecture (`docs/SMART-OBJECTS-ISSUES-184-185.md`) with PowerPoint-inspired, bidirectionally interactive diagrams driven by versioned JSON definitions (`dslVersion: 2`, `mark: "diagram"`) and a single shared bounded layout interpreter.

- **No per-variant Rust enums or renderer branches**: Every diagram layout is a versioned JSON asset in `assets/smart-views/diagram.*.json` declaring a `DiagramSpec` compiled by `crates/thinoda-core/src/smart_diagram_layout.rs` into existing `SmartScene` marks (`Rect`, `Path`, `Arc`, `Point`) and `SmartTextRun` / `SmartHitRegion` primitives.
- **v1 invariance**: All 9 shipped `dslVersion: 1` chart and timeline definitions remain byte-identical with locked SHA-256 hashes.
- **Canonical `DataTable` v1 schema**: All 41 SmartArt layouts share one role profile (`node_id`, `parent_id`, `title`, `description`, `node_type`, `badge`, `value`, `link`, `color`), enabling lossless in-place layout switching across categories.

## 2. Built-in Catalog (41 Layouts across 11 Categories)

| Category | Count | Layouts |
|---|---:|---|
| List | 5 | Basic block list, Vertical box list, Grouped list, Alternating hexagons, Square accent list |
| Process | 6 | Basic process, Chevron process, Vertical process, Detailed process, Step up process, Bending process |
| Cycle | 4 | Basic cycle, Block cycle, Segmented cycle, Radial cycle |
| Hierarchy | 4 | Organization chart, Name and title org chart, Horizontal hierarchy, Hierarchy list |
| Relationship | 7 | Basic Venn, Linear Venn, Basic radial, Basic target, Funnel, Balance, Equation |
| Matrix | 3 | Basic matrix, Titled matrix, Grid matrix |
| Pyramid | 3 | Basic pyramid, Inverted pyramid, Pyramid list |
| Picture | 2 | Captioned picture blocks, Accent circle list |
| Sequence | 2 | Numbered milestone track, Alternating circles *(sequence-based, distinct from date-bound `timeline.*`)* |
| Meet the team | 2 | Meet the team cards, Meet the team ovals |
| Text card | 3 | Numbered side-line cards, Quote side-line cards, Short-line cards |

## 3. Bidirectional Interactive Editing

- **Canvas → Data Table**:
  - Select an unlocked, ungrouped SmartArt diagram and click any part (or press `Enter`/`F2`) to select that part; double-click (or press `Enter`/`F2`) to edit its title directly in place on the canvas.
  - Use the floating part strip, Format Panel **Data** tab, or keyboard shortcuts (`Insert` add after, `Ctrl+Insert` add child, `Ctrl+[` promote, `Ctrl+]` demote, `Alt+Arrows` reorder siblings with descendants, `Delete`/`Backspace` delete with child reparenting, `Arrows` step between parts, `Ctrl+Enter` activate link, `Esc` exit part mode). `Tab`/`Shift+Tab` are never trapped.
  - Every edit commits atomically to the backing `DataTable` through `Sheet::edit_smart_diagram` with combined validation and ABA-safe `SmartObjectRevision` (`data_table_hash`) checks.
- **Data Table → Canvas**:
  - Open **Edit data…** to edit rows/columns directly. Unique `node_id` renames cascade to matching `parent_id` cells; deleting a column prunes empty binding lists; diagrams use column orientation only.
  - **Change layout…** switches between diagram layouts atomically while preserving the `DataTable`, stripping incompatible options, embedding the new definition closure, and reclaiming unreferenced old definition resources.
  - Nodes exceeding a layout's display capacity (e.g. >4 roots in Basic Matrix) are preserved in `DataTable` and surfaced via a visible `+N` badge (counting hidden descendants) and `nodes-exceed-layout-capacity` diagnostic.

## 4. Persistence, Interop & Exports

| Format | Policy |
|---|---|
| Native `.thinoda` | Feature-aware **v59** written only when a workbook contains v2 SmartViews (checked post-hydration on load); ordinary and v1 Smart Object files keep ≤ v58. |
| Board clipboard | Feature-aware **v48** (`THINODA-BOARD-CLIPBOARD-48`) only for fragments with v2 SmartViews. |
| XMind | Feature-aware private snapshot **`THINODA-XMIND-SMART-2`** for v2 SmartViews (`-1` unchanged for v1). |
| draw.io | Feature-aware **`thinodaSmartObjectVersion="2"`** with inline `shape=stencil(...)` polygon/arc geometry, explicit `fillOpacity`/`strokeOpacity`/`fontColor`, and fingerprint verification. |
| SVG / PDF / Raster / PPTX | Rendered from shared `SmartScene` with object rotation, alpha opacity, and contrast text colors. Native PowerPoint `dgm:dataModel` export is out of v1 scope (`SmartObjectDataNotEditableInTarget` reported honestly). |
