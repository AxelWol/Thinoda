_Last updated: 2026-12-16 13:12:28 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Thinoda Studio: one project, four exchanges

**Decision:** rebuild the application experience around the author's project,
not the file extension. Start from a new shell and keep the validated Rust
document, canvas and platform services underneath it. Replace those services
individually only where a side-by-side test proves the replacement is better.
Deleting the existing engine first would also delete the best available
reference for opening users' work.

**Delivery status:** the new shared shell, guarded file conversions and first
shared loss-report changes are implemented. Full vendor parity and native
device sign-off are **not** complete. [Start with the findings](#findings-in-order-of-risk),
[compare the four formats](#interchange-contract), or [review the remaining
phases](#delivery-phases-and-exit-criteria).

## What the review covers

Baseline `23da4767`. This is a system and workflow review, not a claim that
every line was audited or that every OS and vendor editor was run. Evidence:
tracked source inventory, adapter and command paths, test fixtures, workflows,
the [map](screenshots/mindmapping.png) and [board](screenshots/drawing.png)
captures, and local builds and conversions. Screenshots describe those states,
not every density or platform. Priorities below are engineering judgments, not
user-research results. See [product assumptions](../PRODUCT.md).

The acceptance story: receive a strategy map, organize its branches into a
decision diagram, turn selected ideas into a talk, send editable deliverables
to colleagues and come back next week to the same working project. A reader
should never have to discover that an apparently successful save was only a
picture, one sheet or an outline by reopening it in the receiving app.

## Findings in order of risk

References are relative to `crates/` at the baseline. **P0** means potential
unnoticed loss; **P1** blocks or misleads during a core task; **P2** increases
cost, friction or exposure to regressions.

| Rank | Observation and evidence | Consequence and decision |
|---|---|---|
| P0 | `thinoda-io/src/mindmanager.rs:594-640` checks a list of unsupported fields. A branch-only presentation and a schedule are not on it. `thinoda-core/src/board_semantics.rs:5-22` counts viewport slides, not branch slides. | A plain-looking map with additional work can pass a strict conversion even though the writer emits no deck or schedule. Block unsupported saves, keep explicitly lossy export separate and test the original bytes after refusal. |
| P0 | `thinoda-core/src/drawio_passthrough.rs:39-56` reserves page geometry. `thinoda-io/src/drawio.rs:6181,9481` skips those attributes and emits page off, scale 1, 850 x 1100. | A custom print page is not a safe round trip. Disclose the loss; add typed page geometry with migration before promising in-place editing. Math is **not** the same defect: `drawio.rs:6019,9552` handles its flag. |
| P1 | `thinoda-io/src/lib.rs:69-114,604-645`: PowerPoint appears in export and extension detection, but not in import. `thinoda --convert slides-light-16x9.pptx before.thinoda --allow-lossy` on the `office_candidates` example returned `unsupported format: PowerPoint`. | A user cannot reopen Thinoda's own handoff. Add a consent-gated ordered slide-text projection first; do not call that layout preservation. |
| P1 | `thinoda-app/src/doc.rs:22-28,307-358` treats clean XMind differently from draw.io, even though both appear under Save As. The design goal in `docs/DRAWIO-ARCHITECTURE.md` is not today's open policy. `app.rs:911-939` adds only native opens to Recent. | Converted files become dirty copies; the original disappears from the usual working-file path. Show origin versus destination, working-copy guidance and export scope together. Never weaken source protection to make the formats look uniform. |
| P1 | `thinoda-app/src/ui.rs:8243-8249` conflates no edits with a saved destination. A fresh template has no file. `OpenDoc::finish_save` marks the written revision, not subsequent changes. | Do not say *Saved* before a destination exists. Distinguish a new project, changes, local/cloud bindings and a protected import. A browser-local save is not necessarily a download. |
| P1 | `thinoda-app/src/app.rs:802-811,910-939` resets the view on New, but not Open. `ui.rs:2927-2940` chooses Outliner before canvas. | Opening a drawing from an outline can show a nearly empty hierarchy instead of its shapes. Land a newly opened board on the canvas; do not rewrite a sheet just to switch views. |
| P1 | `thinoda-app/src/ui.rs:7010-7175` presents a map gallery first, Open and Recent after it. `app.rs:1200-1213` labels a multi-format picker “Mind maps”. | Open a received document immediately, show recent names and locations, put the full gallery behind an explicit choice. Make the four formats and their limits discoverable before opening. |
| P1 | `thinoda-app/src/ui.rs:2506-2513,2723-2808,3278-3489` and the desktop captures show different menus by OS, multiple command rows, a persistent tool rail, an inspector and a contextual menu. At compact width the inspector minimum is 240 points. | Stop spending vertical space twice on the same command. Use one navigation spine, a deliberate overflow and one primary tool surface per task. Keep the classic ribbon as an escape hatch. On phones replace rather than squeeze secondary panes. |
| P1 | `thinoda-web/index.html:119-125` hosts a canvas plus recovery announcements. `thinoda-web/tests/accesskit-probe.browser.spec.ts` exercises a synthetic probe, not production editing. `thinoda-ui/src/tokens.rs` checks a weighted RGB difference, not WCAG contrast. | DOM scans cannot attest to canvas reading order. Test named egui controls, contrast ratios on actual pairs, tab/IME operation and screen readers separately. Do not equate a green launcher scan with accessibility. |
| P2 | `thinoda-app/src/export_preflight.rs:118-164` adds PowerPoint viewport flattening outside `thinoda-io`; `ui.rs:10012-10040` describes editable slides before that warning. PPTX preview renders the first slide (`powerpoint_preview.rs`), not the whole deck. | Library, CLI and UI can disagree. Move decisions into one target-specific report. Make the first preview's extent and image-only exceptions clear. |
| P2 | The 32-million-pixel cumulative budget in `thinoda-io/src/presentation.rs:45,540-555,1082-1109` also charges native vector slides. `startup.rs` uses a worker on desktop, `spawn_local` in the browser. `app.rs` still encodes some exports synchronously. | A moderately long deck can fail even without slide bitmaps. Measure XML/object and media budgets separately; do not simply lift a limit. Yield or use a worker with cancellation and revision checks on web. |
| P2 | The baseline has 199 app Rust files (156,559 lines including tests), 95 core (96,234), 71 I/O (80,908) and 36 canvas (71,756). `board_ui.rs` alone is 13,562 lines; `ui.rs` 11,615; `board_input.rs` 10,645; `drawio.rs` 9,975; `xmind.rs` 9,837. | Size is a navigation signal, not a quality score. Input, draft ownership, menus and rendering change together. Extract at transaction boundaries, not by moving arbitrary line ranges. Keep feature-specific tests adjacent. |
| P2 | App locale is process-global (`i18n.rs:78,130`); some tests change it temporarily. Browser scenarios such as `board-pptx.browser.spec.ts` rely on precise coordinates. | Parallel locale assertions race; moving controls can break unrelated browser journeys. Isolate locale state and use accessibility roles or app-reported geometry before retiring either shell. |

### What to keep

- **Core:** `Document` validates edits, retains bounded sheet/workbook history,
  supports rollback and tracks revision identity. `Sheet` already combines
  topics, schedules, semantic data, scene containers, resources, zones and
  live slides. Do not replace it with a flat lowest-common-denominator graph.
- **Canvas and UI:** keep shared layout, selection/hit testing, inline editing,
  clipboard, undo, IME and touch guards, font fallback and semantic tokens.
  Keep declarative, bounded stencil definitions. Do not add one renderer branch
  per vendor shape. Separate view geometry from input and document mutations.
- **I/O:** keep the XMind public projection and checked private snapshot,
  draw.io passthrough and source IDs, explicit conversion reports and the
  vector presentation renderer. Incrementally separate package reading,
  semantic mapping and writing; preserve existing input and output budgets.
- **Platform:** keep atomic replacement, expected revisions, backups, recovery
  ownership, browser copy/download semantics, native print, Apple file access
  and independent document windows. A background result belongs to a document
  key, revision, sheet and window, never to whichever tab is currently active.
- **AI and integrations:** opt-in suggestions remain drafts. Keep `thinoda-ai`
  independent of the editor, review/apply as one edit, do not send source
  packages or omitted content. No account, network or AI dependency for local
  workflows. Keep cloud conflicts distinct from local conflicts.
- **Delivery:** retain `xtask`, packaging and notice checks, native and WASM
  lint, importer mutation/fuzz suites, Office schema validation and iOS host
  smoke checks. Add interoperability acceptance; do not replace those gates.

## Interchange contract

These are directional promises, not a percentage. “Retained” means Thinoda
can recover data; “editable” means a receiving editor has a manipulable
counterpart. Private metadata, vector paths and visual similarity are not
proof of native editability. `Save` commits a working revision; `Export` makes
a deliverable, never clears unsaved edits and never retargets the source.

| Family | Baseline read / write | Needed for parity |
|---|---|---|
| XMind | Modern JSON archives and legacy XML input; writes modern `.xmind`. Hierarchy, selected styles, markers, annotations and resources; richer Thinoda data can be private. Clean opens can save back; warned imports are copies. | Test with the private snapshot removed and after a real external edit. Reconcile moved IDs, unsupported extensions, task/calendar semantics, equations, themes, notes, detached topics and label geometry. Never use a stale private snapshot to undo a colleague's edit. |
| MindManager | `.mmap` ZIP and `.xmmap` XML import; `.mmap` one-map output, limited notes, links, styles and markers. Not `.mmp`, generic XML or encrypted maps. See [field matrix](MINDMANAGER.md). | Preserve related resources, notes XHTML, topic identities, relationships, boundary/summary and task data with versioned mappings. Do not invent multi-sheet `.mmap` or silently accept unsupported properties. |
| draw.io | Converted multi-page diagrams, embedded editable PNG/SVG and HTML input; `.drawio` and editable image output. Layers, shapes, groups, connectors and a bounded metadata envelope. Unsupported cells, clipping, placeholders and layout can change. | Exercise compressed/uncompressed pages, page geometry, style inheritance, transforms, ports, nested groups, labels, math, external stencils and edit-then-reopen. Keep URI/image references inert. Preserve unknowns without executing them. |
| PowerPoint | Writes `.pptx` from an active sheet's saved branch/zone slides or explicit overview. Vector text and paths are not native semantic connectors. Viewports flatten; clipped overviews can be pictures. No baseline reader. | First convert standard slide text to branches and live slides. Then import positioned editable objects, theme/master/layout inheritance, notes, media, tables, charts, SmartArt, groups, transitions and animation timing. Binary `.ppt`, macro projects and encrypted packages require separate policies. |
| Native | `.thinoda` is the reference workbook, not a way to rename another format. | Maintain old readers and deliberate migrations across native storage, recovery, clipboard and private snapshots. Offer a native working copy at every lossy boundary. |

**Future fidelity ledger:** for each `(family, version, feature, direction)`
record `editable`, `preserved only`, `approximated`, `omitted` or `blocked`,
with source/target IDs, counts, reason, scope, remediation and evidence.
Unknown is not green. Offer *Show affected objects*, *Save working copy*,
*Export anyway* only for consentable loss, and *Cancel*. Never put document
text in diagnostics. Hash the committed revision and options for preview;
invalidate on any draft, option or owner change. Recheck at write time.

## New experience: a project route book

The route is **Open or create → work in context → hand off a copy**.
The artifact stays put; the tools change. This is an editor, not four launchers
or an analytics dashboard.

1. **Start.** Open above the fold; the four file families and working-copy
   rules next to it. Show real recent work and pinning instead of fabricated
   demo projects. Offer map, board, presentation and a searchable gallery.
   Restore or skip recovery before ordinary work. Keyboard and touch reach
   the same destinations without an account.
2. **Work.** Keep project tabs, sheet navigation, undo and save in stable
   positions. Select map/board, outline, planning or slides without file
   conversion. A board is still a sheet. Never change root visibility just
   because the user changed view. The active selection owns the inspector.
   Let the user collapse tools, enter Zen, or return to the classic shell.
3. **Present.** Start from a branch, zone or selected frame. The slide list
   controls ordering and scope. Only explicitly generated decks replace
   prior selections. Separate speaker-only material from what will be shared.
4. **Exchange.** Put a native save next to, not inside, the export choices.
   Show the current target, whether the original is protected, destination
   scope, deck readiness, losses and the next action. A choice routes to the
   existing preflight; no checkbox silently grants multiple consents.
5. **Recover.** An error is actionable: what failed, which copy is intact,
   and how to retry or save separately. Never lose open drafts on cancellation,
   window moves, language changes, failed writes or late worker completions.

### Platform contract

| Target | Preserve and adapt | Acceptance still needed on that host |
|---|---|---|
| Windows x64 / ARM64 | Compact Studio plus classic ribbon, keyboard accelerators, OS dialogs, touch/pen, per-monitor scale. | Both architectures, 100/150/200%, Narrator/NVDA, monitor move, associations, conflict and crash recovery, installed Office and MindManager. |
| macOS Apple silicon / Intel | Native global menu, Command shortcuts, document windows, trackpad, system appearance, print. | Both CPUs, VoiceOver, full keyboard access, Finder open/rename, full screen, focus restoration, host interop and signed packages. |
| Ubuntu x64 / ARM64 | Preserve menu access, X11/Wayland input, portal pickers, font fallback and clipboard differences. | DEB/AppImage on supported LTS releases, Orca, mixed DPI, IME, portal cancellation, LibreOffice open/edit/save. |
| Web/PWA desktop | OPFS/IndexedDB copies, download versus authorized save-back, offline updates, keyboard ownership and quota. | Chromium, Firefox, Safari: first and offline loads, denied storage, two tabs, interrupted update, download/reopen, memory pressure and actual accessibility tree. |
| Mobile web including Android and iOS | Single column before controls get clipped; no hover dependency, safe areas, virtual keyboard, pinch versus tap, share/download fallbacks. | Real touch and screen readers, rotation, keyboard occlusion, suspension and PWA reinstall. A resized Chromium window is not a device test. |
| Native iPhone / iPad | Shared Rust app with UIKit document picker, scoped URLs, local/iCloud documents, safe areas, iPad split view, Pencil and independent scenes. Development host only. | Xcode device and simulator builds, physical VoiceOver, Pencil, IME, background restore, bookmark revocation, two scenes editing one source. See [Apple gates](APPLE-PLATFORMS-ISSUES-178-179.md). |

There is no native Android workspace member. A native Android host is a
separate product decision, not an implied deliverable of a browser viewport.

## Replacement architecture

```mermaid
flowchart LR
  Hosts["Desktop · PWA · iOS"] --> Shell["Studio / Classic"]
  Shell --> Actions["Commands, availability, owner and drafts"]
  Actions --> Project["Document + workbook + revision"]
  Project --> Views["Map, board, outline, plan, slides"]
  Views --> Actions
  Actions --> Policy["Conversion plan / fidelity ledger"]
  Policy --> Adapters["XMind · MindManager · draw.io · PPTX"]
  Adapters --> Candidate["Validate candidate / preview"]
  Candidate --> Actions
  Actions --> Storage["Platform storage / recovery / revision check"]
```

This is the target boundary, not a proposal for a second state store. Extract
pure policies from `ThinodaApp` first. Keep commands and availability shared
by menus, palette, key bindings and touch controls. Per-window state holds
navigation and transient input, per-tab state holds the document and drafts,
per-sheet state holds semantic content. One transaction validates all affected
references, updates history and invalidates derived caches. History is not a
serialization format. Native schema changes require both downlevel failure
tests and authenticated-by-content projection checks, not a version bump alone.

**Adapter pipeline:** bounded read → package inventory and relationships →
typed source model → validated semantic candidate plus evidence → review →
atomic install. Reverse: freeze revision and drafts → plan scope → resolve
losses → explicit consent → encode → verify output → compare destination
revision → atomic replace or download. Referenced parts never trigger external
fetches. Preserve unknown content only within a budget and only if its owning
objects survive. Never treat a hidden or off-screen object as redacted.

## Delivery phases and exit criteria

The phases describe independently releasable work. They are not blanket
completion claims. A failed gate keeps the old route available.

| Phase / dependency | Deliverable | Exit test and critique |
|---|---|---|
| 0 · baseline | Inventory host routes, corpus and conversion policy. Capture current journeys and defects. | Reproduce a failed `.pptx` open and identify the exact save boundary for every family. Static review cannot certify native UX. |
| 1 · 0 | Protect conversion boundaries; introduce a bounded, ordered PowerPoint reader, explicit warnings and live editable slides. | Cancel leaves current work unchanged; malformed input, missing parts and limits fail before writes. Import, edit, save native, reopen and export. Text is not layout. |
| 2 · 0, 1 for the four-way route | New shared start, editor navigation and format-aware handoff. Localize and support a reversible classic route. | Open, create, switch, edit, present and export through real commands. No lost selection, incorrect save label or inaccessible primary action on a narrow screen. Existing canvas limitations still count. |
| 3 · 1–2 | One capability/consent policy for direct library, CLI, picker, drop, clipboard, recovery and cloud. Extract command descriptors and per-window view state. | Same input and options yield identical refusal/consent on each route. Test background completion after edits, source aliases and disjoint windows. Avoid a second list of formats. |
| 4A · 3 | Map fidelity: XMind public resource/ID reconciliation; MindManager resources, links, dates, relationships and task calendars. | Original vendor fixtures, clean and externally changed, with no private shortcut. Diff ordered hierarchy, links, notes, dates, metadata and resource hashes in both directions. |
| 4B · 3 | Diagram fidelity: typed page and layer model, retained source identity, stencil interpreter, container transforms and connector routing. | Compare cell IDs, terminals, ports and groups; visual diff at two scales. Edit one object and prove unrelated pages survive. Stop in-place writes on unrepresentable changes. |
| 4C · 3 | Deck fidelity: a fixed-size slide scene with master/layout/theme resolution and slide-local objects, then notes, media, groups, charts, builds. | Reorder, edit text and move objects without disturbing masters or hidden content. Validate relationships and Open XML, then PowerPoint open → edit → save → reopen without repair. No flattened slide counts as editable. |
| 5 · 3, parallel with 4 | Adaptive editor, focus model, true accessible hierarchy, inspector sheets, browser workers, cancel/progress and bounded caches. | Complete the platform matrix. Measure first interactive frame, 95th percentile input and memory on named hardware and compare with the same baseline, including 10k topics and a 100-slide fixture. |
| 6 · 4A–C, 5 | Full cutover after opt-in trial. Migrate preferences, old files and recovery; keep a rollback release. | All quality gates below green per advertised family and platform. Do not retire the classic path or change file associations on evidence from one desktop. |

### Delivery record and critique

**Phase 1 — slide text and strict writes.** Implemented an ordered, local
`.pptx` text projection with group and table text, branch slides, review and
source protection. The original four-slide `slides-light-16x9.pptx` now converts
via `.thinoda` to a new deck with four slides in order, including Unicode
text. A strict MindManager regression reproduced a silently omitted schedule;
unsupported schedules, slide definitions and other unencoded properties now
block strict writes. These fixes do not reconstruct slide layout. Shape order
is not always reading order, and decorative glyphs encoded as text may become
topics. See [the reader limits](PRESENTATIONS.md#opening-powerpoint).

**Phase 1 — drawing setup.** Retained validated per-page paper settings
through the existing draw.io attribute envelope. An edited page now keeps
its scale and dimensions through native v60 and a private XMind round trip;
new sheets retain existing defaults. This is passthrough, not page layout
editing or a native print-preview implementation.

**Phase 1 — ambiguous archives.** An extensionless native project previously
failed with `XMind manifest is missing file-entries`: both families carry
`content.json`. Detection now checks a bounded manifest for Thinoda's explicit
format marker. A sniffed project without a matching writable extension opens
as a protected copy, avoiding a Save command with no valid destination.

**Phase 2 — interactive Studio.** Implemented a common start screen, template
search, map/diagram/deck starters, compact command header, copy destinations,
slide-by-slide preview and the classic preference. Save status now distinguishes
a pristine template from a file. The project still uses the established map,
outline, planning and slide editors. This is a new application shell, **not**
a replacement for every tool, dialog or platform service. See [the design
system](../DESIGN.md) and [host policy](ARCHITECTURE.md#studio-and-classic-hosts).

**Visual critique and resolution.** Captures used the real WebAssembly build
at 1280 × 900 (English, light), 820 × 940 (French, light) and 390 × 844
(German, dark). These are responsive observations, not OS certifications.

<p>
  <img src="screenshots/studio-projects.png" width="40%" alt="Projects screen with Open File, three starters and the format guide">
  <img src="screenshots/studio-presentation.png" width="40%" alt="Live agenda, decision and action branches on the map">
  <img src="screenshots/studio-phone.png" width="13%" alt="German dark-mode phone layout with the inspector below the canvas">
</p>

| Finding | Verdict after correction |
|---|---|
| The phone inspector left only 128 points for the canvas at 390 wide. The compact palette then covered two topics. | Resolved in the reviewed states. Format opens below the full-width canvas, and the redundant palette no longer covers the unedited map. |
| A single sheet name was reduced to `Ma…` by two disabled arrows. | Resolved. `Map 1` is visible; multi-sheet navigation retains the arrows. |
| The Agenda branch used white text on coral. | Resolved for the starter. Ink on mint is used on the map and in the slide preview. Existing user artwork is unchanged. |
| Default white text on blue measured 3.94:1; muted text on the light background measured 4.49:1. | Replaced weighted RGB differences with relative luminance checks. The default blue now uses black text (5.33:1). Muted labels use theme-specific ink. This is not a WCAG certification. |
| Browser input proxy had no name. | Resolved for the DOM input. The canvas still does not expose its visual control tree; the clean axe scan covers the shell only. |

### Dialog, panel and menu review

The follow-up to the Projects screen uses one test for each surface: **what
does the user need to see to make the next decision, and what would they lose
if they closed it now?** A tool can stay open alongside the project. A decision
that owns a fixed revision or gives consent blocks the workspace. A picker
should be close to its target, not another full-size window.

| Surface | Problem or trade-off | Decision |
|---|---|---|
| Projects, templates and recent files | A starter and a file are not the same thing. | Keep the three direct starters and document list. Search the gallery by name instead of learning its category order. |
| Document tabs, Files switcher and status bar | Clipping a name or moving Close onto another tab is worse than showing fewer tabs. | Measure captions, keep each close target with its tab and switch to one Files menu when space runs out. Keep sheet navigation separate from zoom and statistics. |
| Header and status bar controls | Framed, frameless and small buttons of different heights stood side by side, so equal commands looked unequal. | Use one button per bar with one height, icon size and set of states. Mark menus with an arrow. Keep New Sheet at the last sheet and combine topic and word counts in Statistics. |
| Color choices | Some properties had only swatches, others only a gradient or a hex field. | Use one control everywhere: theme colors, standard colors and any custom color. Show swatches for frequent properties and a color button in dense forms. |
| Main Menu, classic ribbon and native menus | The old Board list put 52 commands at one level. Changing familiar roots would also disturb muscle memory and access keys. | Keep the ten categories and shared shortcuts. Group create, draw, selection, arrangement, alignment, layout, grid and display choices. Offer only the applicable central-topic direction on an open sheet. |
| File, Studio Export and recent/recovered lists | A flat list obscured the difference between PNG pictures and editable draw.io files. A recovery list can be much longer than a screen. | Lead with XMind, MindManager, draw.io, PowerPoint and PDF. Group pictures, documents, other map formats and data. Keep scope in Studio. Use numbered ranges rather than dropping recovery copies. |
| Blank canvas, topic and card context menus | A blank board does not need Cut. A branch should not require opening Structure just to collapse it. | Preserve the insertion point and clipboard target. Offer branch toggling or FIM editing directly where relevant. Group Add, Structure, Styles, Board and AI. Keep the command palette in View. |
| Board object, mixed selection, Zone and annotation menus | Applying topic commands to objects or hiding the extent of a deletion is misleading. | Keep Edit data on Smart Objects, group order and protection by target, expose Align and Zones on board selections, and explain summary deletion. A Zone gets only its own navigation, management and removal actions. |
| Sheet tabs, cells, symbols, Quick Styles, libraries and scratchpad menus | These actions belong to the specific item under the pointer. | Keep small, local lists. Separate sheet operations from Delete; group row and column actions under Table. Keep individual symbol color/reset/removal and library or preset removal at the item. |
| Compact menus and floating selection strips | Cascading menus can cover the parent or leave the screen. | Main and canvas command trees replace the current level and expose Back. Keep direct contextual tools and filter them out of More actions. Keep swatches, route/line pickers and formatting controls near the selection. |
| Command palette, shortcut reference and mappings | A result limit hid commands; a long list hid the exit. | Scroll the full matching set. Keep a searchable reference with aligned commands and quieter unassigned rows. Separate capture from dispatch and keep Apply/Cancel visible when scaled. |
| Settings, General and Editor | A fixed rail consumed the form on a phone. A deletion preference suggested a wider scope than it had. | Wrap page tabs on narrow screens. Distinguish Shortcuts and Work Calendar as links that return to Settings. Scope confirmation to deleting a sheet and recheck its owner before deletion. |
| Find, Replace and filters | Two close buttons competed with result navigation. | Keep one window close, Previous/Next next to the query, optional replacement and an explicit field-scope explanation. Keep Clear search and filters separate. |
| Style, Map, Data, Symbols and FIM inspectors | Dense properties, color sets and long labels competed with the canvas. | Use named, wrapping controls and visible selection states. Keep precise fields in the inspector. On small Studio screens open the inspector below the canvas instead of taking its width. |
| Structure, Quick Styles, theme and stencil galleries | A style, a stored library entry and a change to a document have different lifetimes. | Keep live previews, search and keyboard selection. Distinguish applying a theme from saving a library copy. Confirm removals; keep placed objects independent of library removal. |
| Board toolbar, shape library, ink options, minimap and Layers | Tool labels and long layer names displaced actions. | Keep the collapsible toolbox and shape grid. Give Layers a movable, bounded panel with a scrolling list; put commands on a second line when the name needs space. Keep the minimap as navigation, not another editor. |
| Tables, Smart Objects, SmartArt and Sankey | The useful unit is the selected cell, part or flow, not the whole board. | Keep table handles and short part actions. Search layouts, preview data changes, collapse wide layouts to a stack, and name series reorder controls. Preserve numeric draft and undo boundaries. |
| Labels, notes, equations and rich card text | Editing text should not accidentally trigger map commands or silently overwrite another selection. | Keep Labels local. Give enlarged notes and equation editors measured footers and a choice on closing changed drafts. Keep card formatting next to the selection. An owner change still invalidates scratch; Apply before switching. |
| FIM node editor, hierarchy review and import consent | A shared definition may affect several occurrences. | Keep occurrence-aware editing, validation and review separate. Keep changes staged and require an explicit discard or delete. |
| Outliner | Four groups of buttons pushed the first topic down, especially on phones. The status bar changed the zoom of a map the user could not see. | Use one strip of nine commands, shortening captions to icons before scrolling. Draw branch guides, show selection across the title and put expand/collapse in the status bar. Reserve space for checkboxes, notes and scheduled progress; checking a To-Do never changes a task percentage. |
| Tree Table | A second task model would make undo and selection unpredictable. | Keep the editable table as a separate Map structure. Use the same topic selection, scheduling engine and explicit cell commits. |
| Gantt Chart | A phone could show names or bars, but not both. Even a single-day bar had to hold a percentage. An empty chart sent the user back to the map. | Keep names, dates and progress on the left, stack narrow rows and pin the date ruler above the bars. Shade non-working days. Let the user pick a topic and open a planning draft directly. Keep the sheet, selection and undo history shared across the desktop window and embedded web view. |
| Task Planning, Work Calendar and date picker | An empty predecessor list looked broken; a new task offered removal. | Explain an empty list, search longer lists, and offer removal only for an existing task. Keep typed dates and calendar navigation. Escape closes the picker before the editor. |
| Zone manager, membership and frame editor | Selecting a destination and moving a frame are different decisions. | Keep the manager available for navigation, separate membership from geometry, wrap coordinate fields and explain that moving the frame moves content. |
| Slide editor, Pitch and Presenter View | The empty filmstrip wasted space; exports were split between the bottom of the form and the footer. | Show the map when there are no slides. Adapt the filmstrip to width and shorten the preview. Group draft PDF/images and the explicitly named Apply-and-export action. Keep playback and presenter navigation read-only. |
| PowerPoint, illustrated documents and MindManager | Aspect ratio alone says nothing about editability or sheet scope. | Name the export action, show what stays editable before preview, and keep scope and loss consent ahead of output. A canceled export never implies a save. |
| Open/import, draw.io link and conversion review | A conversion can lose features even when it opens. | Identify the source and preserve it. Separate link entry, warning review and acceptance. Keep warning detail scrollable without losing the decision. |
| Export preflight, note source, symbol color and masked copy | Similar-looking warnings can have very different consequences. | Keep the actual loss, disclosure or masking limitations visible. Require explicit consent; keep preview separate from writing a file. |
| Print, print PDF and Map Shot | A captured viewport is not a printed page or a full-sheet export. | Keep crop, paper and appearance previews tied to their own actions. Separate Copy, Save PNG, Save print PDF and Continue to print. Leave device selection to the host. |
| Rename, delete, close and save conflicts | A stale title or an accidental default overwrite can affect the wrong file. | Validate the target, name the sheet or file, separate destructive actions and lead with saving a copy on conflict. Keep Compare and Back available. |
| Recovery, pending ink and file progress | Dismissal must not delete the user's only recoverable data. | Closing recovery keeps copies; bulk discard asks again. Restore by session and download unreadable web records individually. Finish interrupted strokes without a dialog, ask only about ink restored after a crash, and keep busy status separate from transient notices. |
| AI settings, chat, history and saved prompts | Opening a tool must not send content or imply storage consent. | Show the server and context, retain a separate composer, and isolate local history consent and deletion. Keep saved prompts local and guard changed drafts. |
| AI generation, transformation, outline and result review | A generated result is not a committed edit. | Keep request, progress/cancel and review separate. Distinguish read-only answers from proposals and bind Apply to the original target. |
| Cloud settings, browser, connect/disconnect, open, upload, share and conflict | One provider action does not authorize another. | Name the provider and operation. Keep independent consent, progress, remote-copy and conflict choices. Do not imply live provider availability when the integration is disabled. |
| Quick Start, User Guide, About and legal documents | Finding a section should not mean scrolling back through the whole guide. | Keep guide search and section selection visible where height allows. Show active bindings. Group version/copy information, links and readable legal text separately. |
| Updates, notifications, startup errors and PWA install | A transient banner is not an adequate recovery path. | Keep updates nonblocking, name Dismiss for keyboard users and keep warnings reachable. Distinguish disabled Install from Close. Show recovery instructions instead of raw browser exceptions. |

**Scope of the review.** These are decisions about Thinoda-owned surfaces.
Native file, folder, printer, sign-in and OS permission dialogs remain under
their respective hosts. Shared-code and browser checks do not certify native
accessibility, device input or vendor interoperability on every platform.

**Phase 3 — first shared policy changes.** Preflight now uses the same
`thinoda_io::export_losses` data in the CLI and UI instead of computing
viewport flattening only in the app. It distinguishes editable slide content
from pictures, reports omitted presentation definitions in map exchange and
identifies sheets losing scheduling data. This is not a complete per-object
fidelity ledger. The library still requires callers to inspect its report.

A synthetic 40-slide text deck previously failed with `total pixel count`
although none of its slides required a bitmap. Native slide export now reuses
a single measured layout, bounds scene work and reserves the cumulative pixel
budget for raster paths and sheets with resources. The independent reader
reopened all 40 titles as editable text in order. A 35-slide 1280 × 720
viewport deck still trips the raster cap. Resource-heavy cases remain a
separate performance target.

### Measured evidence and limits

| Local exercise | Observed outcome | What it does not prove |
|---|---|---|
| `thinoda-io` draw.io corpus | 87 files, no reported corpus failures | Pixel equivalence, complete shape support or in-place save safety |
| Three `.xmind` application fixtures, 86, 86 and 8 topics | XMind → native → XMind → native produced equal decoded workbook JSON for all three | An external editor retaining private fields |
| Two-slide `python-pptx` fixture with nested bullets, Unicode and speaker notes | Five test strings in all four public outputs and in the three reimported map/diagram workbooks. Speaker-only text absent. Checked `content.json`, `Document.xml`, HTML-decoded diagram labels and native text shapes separately. | Layout, notes, animation, project automation or other rich semantics |
| CLI without loss consent and same-path deck conversion | Four pre-existing destinations and the original deck remained byte-for-byte unchanged | All filesystem aliases or remote conflicts |
| Chromium file picker → review → save a separate project | A synthetic `.pptx` opened as a live branch slide with editable Unicode text | Safari, Firefox or physical devices |

`layout_benchmark` release run on Windows x64, 10,000 topics, 30 samples per
shape, light mode with `ApproxMeasure`. Times in milliseconds:

| Shape | Layout median | Layout p95 | Rename p95 | Undo p95 |
|---|---:|---:|---:|---:|
| Balanced, six children | 31.88 | 41.79 | 10.28 | 0.45 |
| Wide | 37.62 | 40.13 | 8.73 | 0.47 |

A whole-sheet relayout alone can cost more than two 60 Hz frames here.
Keep selection, tool hover and camera motion off that path. Profile incremental
invalidations before changing history storage; undo itself was under 0.5 ms
at p95. This is CPU-only, **not** observed frame latency or a before/after
speedup. Reproduce with `cargo run --release -p thinoda-core --example
layout_benchmark -- --topics 10000 --samples 30`.

**Evidence boundaries.** Neither self-round-trips nor a second library
establish installed vendor application acceptance for this revision.
Windows x64 and WASM builds were exercised locally. Core and I/O cross-checks
compiled for Windows ARM64 and Apple device/simulator targets. Full ARM64 app
checks stopped in `ring` without Clang; the Apple host also requires Xcode.
macOS, Linux and native mobile interaction remain host acceptance work.

### Release gates

- Maintain original or permission-cleared fixtures by producer, version, feature
  and platform. Include mixed languages, RTL, emoji, font substitution, blank,
  large and malformed files. At baseline tracked extension counts were 61
  `.drawio`, 7 `.xmind`, no `.mmap`, `.xmmap` or `.pptx`; generated fixtures
  and embedded XML provide additional coverage but not independent acceptance.
- Run each through **no edit**, **one localized edit**, **native round trip**,
  **external edit**, **interrupted save** and **cross-family export**. Compare
  public content independently of Thinoda's reader. Track unsupported content
  by category, no silent losses or source replacement. Unknowns stay open.
- Keep schema, structural, visual, behavioral and real-host results separate.
  Compare geometry and screenshots at fixed fonts/scale; investigate every
  changed object instead of accepting a global pixel score.
- Walk keyboard-only, screen-reader and touch journeys in both appearances,
  75–200% scale, ten locales and compact/split widths. Require reachable Open,
  accessible labels, escape/cancel, no trapped focus, visible state without
  color, and no pointer activation after scroll or multi-touch cancellation.
- Measure time and error rates for a first open, first edit and correct
  handoff, with consented studies or local scripts, not tracking. Proposed
  gates: Open within one action of start; a supported export family within
  two actions of the editor; zero wrong-file writes and zero lost acknowledged
  edits across fault injection. These are targets, not observations.

**Next experiments, not prerequisites:** a side-by-side “what the other
editor will see” proof, an agenda generated from an explicit selection,
and links from every issue in the fidelity ledger to the affected object.
Validate whether these reduce wrong exports before adding persistent chrome.
