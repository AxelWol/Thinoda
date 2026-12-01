_Last updated: 2026-12-01 14:02:02 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# AI across maps, boards and object types (issue #180): concept and plan

Status: **decisions D1–D5 approved (§12); implemented in phase slices
P1a–P8 with the deviations recorded in §15.** §1 "Current capability" describes the baseline before this
work. §15 records what each slice delivered.

## 0. Scope (clarified)

Issue #180 asks to extend the mind-map AI features to all map types, boards and
available object/shape types, with tests, documentation, README and built-in help
updates, plus a concept, a plan and a full rubber-duck review.

* **In scope:** AI on every sheet structure (17 `Structure` values), boards
  (floating topics, cards, canvas shapes, stencil shapes, connectors, scene
  containers and tables) and the mind-map annotations (relationships,
  boundaries, summaries), using the providers that already exist.
* **Out of scope:** the issue's first sentence ("Create a modern, mobile-first
  iOS version") was confirmed by the repository owner to be accidental. Apple
  work is tracked separately in #178/#179. No new provider, agentic tool use,
  autonomous editing, image generation/vision, or embeddings changes.
* **Explicitly excluded object domains for mutation** (read-only context at most,
  see §5): FIM schema sheets, Sankey flow values, semantic bindings, draw.io
  passthrough data, ink strokes, images/attachments, presentations/Pitch (which
  already has its own bounded AI outline feature).

## 1. Current capability (verified 2026-12-01)

Code facts with citations (paths relative to the repository root):

* `thinoda-ai` provides `AiTask` (Brainstorm, Breakdown, Explain, Summarize,
  GenerateMap, Transform{Rewrite, Translate, Grow, Reorganize, Refine}) and
  `OutputKind` (Subtopics, Todos, Note, Map, Title, Sheet)
  (`crates/thinoda-ai/src/tasks.rs:30-60`). Output is Markdown/plain text parsed
  by a tolerant outline parser that strips `<think>` reasoning
  (`crates/thinoda-ai/src/outline.rs:47,123`, `crates/thinoda-ai/src/lib.rs:233-282`).
* Providers: None, OpenAI-compatible API, Ollama, Copilot/Claude/Codex CLI
  (`crates/thinoda-ai/src/harness.rs:10-20`). CLIs are native-only, buffered, fed
  over stdin; Copilot CLI generation is deliberately disabled
  (`harness.rs:70`, `crates/thinoda-app/src/ai.rs:254-255,307`). Streaming is
  bounded (2 MiB response, 64 KiB event, 1 MiB text) and cancellable, using
  `AbortController` in the browser (`crates/thinoda-ai/src/stream.rs:16-37`).
* App gating: every command except Generate Map needs AI readiness and a
  **primary selected topic** (`crates/thinoda-app/src/app.rs:1998-2011`,
  `crates/thinoda-app/src/ai.rs:370-445`). Context is the topic path, child
  titles and a depth-limited title subtree; transforms send titles/hierarchy
  JSON capped at 500 topics/64 KiB with an 8 KiB instruction
  (`ai.rs:171-202, 464-505`, `crates/thinoda-app/src/ai/chat.rs:10-17,108-162`).
  Notes and attachments are never sent.
* Apply: results stream into a non-modal review; nothing changes until Apply.
  Apply re-checks viewport, provider config, active sheet, root, document
  revision, topic existence and active edit drafts, then mutates through
  `Document::edit_sheet` as one undo step (`crates/thinoda-app/src/ai/review.rs:27-69,270-302`,
  `ai.rs:604-688`).
* Chat, semantic search/clustering and saved prompts operate on topic titles and
  hierarchy only (`chat.rs:174-182`, `crates/thinoda-app/src/ai/semantic.rs:202-253`).
  AI Pitch proposes slide order/titles with strict JSON validation
  (`crates/thinoda-app/src/pitch/pitch_ai.rs:45-96`).
* `Document::edit_sheet` is already a validated transaction: on closure error
  or any of scene-table, Sankey, FIM, resource, dangling-endpoint,
  `validate_board`, semantic or registered edit-validator failures, the sheet is
  restored and no history is recorded (`crates/thinoda-core/src/document.rs:521+`).
  Scene-hierarchy commands commit candidates through `Sheet::commit_scene_canvas`
  with semantic rollback (`crates/thinoda-core/src/scene_hierarchy.rs:52-60`).

### Capability matrix

`Y` = supported today, `T` = only via topic title/hierarchy, `-` = not supported,
`P` = proposed in this plan, `R` = read-only context proposed, `X` = excluded.

| Object / sheet kind | Context today | Mutation today | Proposed context | Proposed mutation |
|---|---|---|---|---|
| Topic in any of the 17 structures (map, logic, brace, org, tree, timeline, fishbone, matrix, tree table) | T | Y (children, todos, note append, title, new sheet) | Y + structure name | Y + structure-aware validation (P6) |
| Floating topic (non-card) | T if selected as topic | Y as topic | P | P (title, children) |
| Card: sticky / text (`CardKind`, `board.rs:2402`) | T (title only) | title via Rewrite | P (kind, plain text) | P plain text only; formatted cards read-only |
| Card: image | - | - | R (title only; cards have no alt-text field) | X |
| Canvas shape (`CanvasObjectKind::Shape`, 31 `ShapeKind`s, `board.rs:915,928`) | - | - | P (kind, label, alt text, group/container, layer) | P primary label, alt text, create |
| Stencil shape (`CanvasObject::stencil`) | - | - | P (stencil id, label) | P label; create from built-in stencil ids only |
| Connector (`CanvasObjectKind::Connector`) | - | - | P (endpoints as handles, labels) | P primary label (extra labels read-only), create between existing/new handles |
| Ink stroke | - | - | X | X |
| Scene container / frame / stack (`SceneStructure`, `scene_hierarchy.rs:36-50`) | - | - | P (parent/children handles, header label) | P header label, add new shape child (never cards) |
| Scene table (`SceneTable`) | - | - | P (bounded cell text grid) | P cell text only; automatic table reflow disclosed in review, topology unchanged |
| Relationship / boundary / summary | - | - | P (labels, endpoints; own ID types) | P labels, create relationship |
| Zone | - | - | R | X |
| FIM sheet (`Sheet::fim`) | T | rejected/translated by `fim::reconcile` | R | X (new non-FIM sheet only) |
| Sankey sheet (`Sheet::sankey`) | T | through reconcile | R (labels, not values) | P labels only |
| Semantic bindings (`Sheet::semantic`) | - | - | X | X (labels of bound objects allowed only if validators pass) |
| draw.io passthrough | - | - | X | X (visible label edits use existing label API) |
| Notes, hyperlinks, attachments, images, custom properties | - | note append only | X by default | note append (existing) only |

## 2. Product behaviour

1. Selection-driven: AI commands act on the current selection, which may mix
   topics (`MapView` topic channel) and canvas objects (board channel)
   (`crates/thinoda-canvas/src/view.rs:687-689`). With an empty selection,
   Explain/Summarize/Chat use the current sheet as context and return a
   **display-only** answer in the AI panel (no mutation, no review). The same
   display-only mode is used on FIM sheets.
2. Commands are mapped to object capabilities, not to Rust types. A command is
   enabled only when every selected item supports it; otherwise the menu entry
   is disabled with a localized reason (e.g. "Ink strokes have no text").
3. Existing commands extend naturally:
   * **Rewrite / Translate / Refine** on a board selection produce in-place
     *text-edit proposals* per item (title, label, card text, cell text, alt
     text). Mind-map Translate/Reorganize/Refine keep their current
     new-sheet policy.
   * **Brainstorm / Grow** on a shape, card or container produce *new object
     proposals* (cards or same-kind shapes) placed by the app and optionally
     linked by new connectors; on a topic they keep producing subtopics.
   * **Breakdown** on a non-topic produces new independent sticky cards placed
     in a row next to the selection (cards are floating topic roots and cannot
     be scene-container members, `scene_hierarchy.rs:255-269`); inside a
     selected scene container it produces labelled *rectangle shapes* inserted
     into that container. On a topic it keeps producing to-do subtopics.
   * **Explain / Summarize** on a non-empty non-topic selection produce a new
     text card next to the selection (objects have no notes); on topics they
     keep appending notes.
   * **Reorganize** on board selections is **disabled** in v1 (it would need
     move/regroup ops, D1); on topics it keeps its new-sheet policy.
   * **Generate diagram** (new): from a prompt, a new board sheet with shapes and
     connectors laid out by the app. Generate Map is unchanged.
4. Every mutating result goes through one review surface (§4). Nothing is
   applied automatically, and partial acceptance is possible.

### 2.1 Command × target × destination

| Command | Topic(s) | Board objects | Empty selection | FIM sheet |
|---|---|---|---|---|
| Brainstorm / Grow | subtopics | new cards/shapes + connectors | disabled | display-only |
| Breakdown | to-do subtopics | new cards / shapes in selected container | disabled | display-only |
| Explain / Summarize | append note | new text card | display-only | display-only |
| Rewrite / Refine | title/new sheet (today) | in-place `set_text`/`set_cell` | disabled | new non-FIM sheet (today) |
| Translate | new sheet (today) | in-place `set_text`/`set_cell` | disabled | new non-FIM sheet (today) |
| Reorganize | new sheet (today) | disabled | disabled | new non-FIM sheet (today) |
| Generate map / diagram | new document / new board sheet | same | same | same |
| Chat | display-only | display-only | display-only | display-only |

Mixed topic + board selections are allowed only for text commands
(Rewrite/Refine/Translate); other commands are disabled with a reason.

## 3. Typed operation contract

### 3.1 Handles, not IDs

The context builder assigns **opaque, request-local handles** (`t1`, `o7`,
`r2`, `b1`, …) to each item it sends and keeps a typed handle → target map
locally: `TopicId`, `CanvasObjectId`, relationship ID, boundary ID, summary
ID, or scene-table cell (`container`, row, col). Models never see or emit
internal IDs. New items receive model-chosen handles `n1…nN` that must be
unique and unused. Any unknown handle rejects the whole proposal. Targets are
canonicalized to (target, field) before duplicate detection. Connector
**extra** labels (`board.rs:856-905`) are read-only in v1; `set_text` on a
connector edits its primary label only.

### 3.1.1 Request policy (authorization)

Handles identify; they do not authorize. Before sending, the app freezes an
immutable **request policy** derived from the command and selection:
allowed op kinds, writable (target, field) pairs (only the *selected* items;
neighbours/ancestors sent for context are read-only), creation budget, and
permitted destinations (`near`/`into`/`parent`). Preview and Apply both
enforce the policy independently of model output. Example: a Rewrite request
on two shapes permits only `set_text` on those two handles; a valid
`append_note` or a `set_text` on a context neighbour (e.g. injected via a
label) rejects the whole proposal.

### 3.2 Envelope (version 1)

```json
{"version": 1, "summary": "short user-facing text", "ops": [ ... ]}
```

Allow-listed ops (serde `deny_unknown_fields`, tagged by `"op"`):

| op | fields | targets | notes |
|---|---|---|---|
| `set_text` | `target`, `text` | topic title, card text, shape/stencil/connector primary label, container header, relationship/boundary/summary label | plain text; existing label rich text reconciled by `CanvasObject::set_label_with_rich_text`; formatted cards rejected |
| `set_cell` | `table`, `row`, `col`, `text` | scene table | indices must exist; reflow disclosed (§4.3) |
| `set_alt_text` | `target`, `text` | canvas objects only (`CanvasObject::alt_text`) | cards have no alt-text field; card alt text is out of scope |
| `add_topics` | `parent`, `items` (nested titles) | topic | same as today's outline |
| `set_todo` | `target`, `todo: bool` | topic | |
| `append_note` | `target`, `text` | topic | existing behaviour only |
| `add_card` | `id`, `kind` (`sticky`/`text`), `text`, `near?` | sheet | placed by app; never inside a container |
| `add_shape` | `id`, `shape` (`ShapeKind` kebab name) or `stencil` (built-in id), `label`, `near?`, `into?` | board | stencil ids from the shipped catalogue only |
| `add_connector` | `id`, `from`, `to`, `label?` | board | endpoints are existing or new handles |
| `add_relationship` | `from`, `to`, `label?` | topics | |

No `delete`, `move`, `resize`, `style`, `restructure`, hyperlink, resource,
binding or FIM op exists in v1 (see decisions D1/D2). Geometry is never taken
from the model: `near` optionally names an existing anchor handle; without it
(e.g. Generate diagram on an empty board) the app uses a deterministic
destination origin and flow layout. `into` names an existing container handle
and uses the scene-container insertion rules.

Placement is a **pure candidate function** (new in P1): it takes the frozen
candidate sheet plus already-placed proposed objects and returns rects. It
does not commit drafts, open transactions, change selection or reveal objects,
unlike today's interactive insertion helper
(`crates/thinoda-canvas/src/board_input.rs:575-591,1828-1865`). Placement inputs
are frozen at proposal time, so the preview and the applied result are equal;
selection/reveal happen only after a successful commit.

### 3.3 Bounds

Enforced before any mutation; violations reject the full proposal with a
localized parse error.

| Item | Limit |
|---|---|
| Raw reply | 64 KiB after reasoning stripping (same as transforms) |
| Ops per proposal | 200 |
| New objects | 100; new connectors 100 |
| Text per field (UTF-8 bytes) | titles 1024, cell/label/alt text 4 KiB, note append 16 KiB |
| Context | 500 items, 64 KiB JSON, 8 KiB instruction (unchanged) |
| Nesting in `add_topics` | depth 6 |

These limits are **new proposal-specific rules** implemented in one shared
validator; existing core checks are weaker (board `valid_text` only caps at
10 000 characters, `board.rs:37,2592-2597`; topic `set_title` has no byte
bound, `edit.rs:574-584`). The validator rejects control characters (newline
allowed only for multi-line fields), enforces byte limits on character
boundaries, and runs before any mutation. Duplicated (target, field) pairs,
cycles, and connectors to locked/hidden/ink/excluded objects are rejected.

### 3.4 Model-output handling

* Model output and all document text are **untrusted data** (OWASP LLM01
  prompt injection, LLM05 improper output handling, LLM06 excessive agency:
  <https://genai.owasp.org/llmrisk/llm01-prompt-injection/>). Document context is
  sent as JSON in the user message, labelled "data, not instructions", exactly as
  transforms do today.
* The reply must contain exactly one JSON object after `strip_reasoning`;
  optional Markdown code fences are tolerated, any other prose rejects it.
* Structured outputs are an **optional transport hint**, never a trust
  boundary. OpenAI documents that schema adherence does not remove the need to
  handle refusals/incomplete output or to validate business rules
  (<https://developers.openai.com/api/docs/guides/structured-outputs>). Ollama
  supports a JSON schema in its native `format` field
  (<https://docs.ollama.com/capabilities/structured-outputs>); Thinoda uses the
  OpenAI-compatible endpoint, so schema support there must be probed, not
  assumed. CLI providers receive the schema in the prompt only. Local
  validation (§3.3, §4) is always mandatory.
* Inserted text is plain: no Markdown/HTML interpretation, no hyperlinks, no
  rich-text runs, no resource references.

## 4. Validated transactional apply with preview and consent

1. **Context review (consent before sending).** The existing context-review
   pattern is extended: the dialog shows the item count, the kinds included,
   bytes and the provider/host. Excluded data (notes, attachments, hyperlinks,
   custom properties, hidden layers, passthrough) is stated explicitly.
2. **Parse → authorize → resolve → dry run.** The proposal is parsed,
   checked against the request policy (§3.1.1) and handles resolved. The dry
   run must see the **whole workbook**, because `edit_sheet` validates
   workbook-wide resource limits and a registered edit validator
   (`crates/thinoda-core/src/document.rs:447-459,547-556`). P1 therefore builds
   on the existing workbook-level `Document::preview()` mechanism (or extracts
   one shared candidate-workbook pipeline used by both preview and
   `edit_sheet`); a sheet-only clone is insufficient. New-sheet destinations
   (Generate diagram) are previewed as a candidate workbook with the sheet
   added through the same policy path as `add_sheet` (`document.rs:800-806`).
3. **Review.** A per-op list grouped by target with before/after text, new
   objects, and checkboxes. Deselecting an op deselects its dependants (a
   connector to a deselected new shape). Every change of the selection reruns
   the dry run; Apply is disabled with the validator message when it fails.
   The review shows the **final reconciled diff**, including collateral
   changes to existing objects: e.g. `set_cell` can grow table rows and update
   cell/container geometry and label styles via `scene_table::reconcile_content`
   (`crates/thinoda-core/src/scene_table.rs:585-604,650-668`). Reflow of the
   edited table is permitted and shown; any change to table topology, or to
   locked content, rejects the proposal. Board sheets additionally show
   ghosted new objects on the canvas (P4b).
4. **Apply.** Re-runs the existing staleness checks (document revision, sheet,
   provider config, viewport, active drafts) plus handle resolution, then
   applies all accepted ops in **one** `edit_sheet` call: one undo entry, full
   rollback on any failure, no partial application. New-sheet outputs keep using
   `add_sheet`. Cross-sheet proposals do not exist.
5. **Stale results** are never rebased silently: if the revision changed, the
   review offers only Discard or Re-run.

## 5. Domain invariants the applier must respect

* **Cards:** card presentation only on floating roots; formatted card text only
  on floating sticky/text cards, and such cards cannot be reparented
  (`board.rs:2854, 3579-3593`). `set_text` on a formatted card is rejected in v1.
* **Scene containers:** single-parent ownership, depth ≤ 32, canvas-ordered
  siblings, stack resize policy (Preserve default) (`scene_hierarchy.rs:21,36-50`,
  `docs/SCENE-CONTAINERS.md`). Insertions go through existing container
  commands so `commit_scene_canvas` validates them.
* **Tables:** only cell text is changed; `scene_table::reconcile_content` must pass.
* **Connectors:** endpoints resolved to existing objects; `fix_dangling_endpoints`
  and `validate_board` must pass; limit `MAX_CANVAS_OBJECTS` (20 000).
* **FIM:** `fim::reconcile` translates or rejects structural changes and refuses
  implicit detachment (`crates/thinoda-core/src/fim/document.rs:2406`). AI
  never mutates a FIM sheet in this issue; Translate/Refine produce a new
  non-FIM outline sheet as today (D3).
* **Sankey:** flow values and node identity follow `docs/SANKEY.md`; only labels
  are editable by AI and `sankey::reconcile` must pass.
* **Semantic bindings:** never created or changed; edits to bound objects pass
  `SemanticModel::validate` or are rejected.
* **Stencils:** only shipped built-in stencil definitions are referenced; the
  model can never supply or edit a stencil definition (stencil hashes must
  round-trip; `docs/DRAWIO-ARCHITECTURE.md` §3.1.2).
* **Locked objects and hidden layers** are context-only (locked) or excluded
  (hidden); ops targeting them are rejected.
* **Structures:** matrix, tree-table, fishbone and timeline layouts are topic
  trees; P6 must confirm per structure that added children render and
  round-trip to XMind (`Structure::xmind_class`), with structure-specific rules
  recorded before enabling.

## 6. Privacy and provider boundaries

* Defaults unchanged: titles, labels, card/cell/alt text and hierarchy only.
  Notes, attachments, images, hyperlinks, custom properties, draw.io passthrough
  and chat history are never added implicitly. Including notes would need a
  separate explicit, per-request toggle (D4, not planned for v1).
* Providers and keys unchanged; Ollama never sends a bearer key; CLI prompts
  over stdin only; no tools/files/network are offered to the model.
* Remote-provider warning text from help (`crates/thinoda-app/src/help.rs:130-131`)
  is reused in the context review.
* No AI context or proposal is persisted in documents, recovery snapshots or
  local chat history (`docs/AI-HISTORY.md` contract).

## 7. Cancellation and errors

* Requests reuse `AiStreamJob` (API) or the buffered CLI path; Cancel discards
  partial output and closes the review. Dropping a job cancels it.
* While streaming JSON, the panel shows progress (bytes/ops recognised), not raw
  JSON. Parsing happens only on the terminal event.
* Errors map to existing localized messages plus new keys for: invalid
  proposal format, unknown handle, bound exceeded, unsupported target,
  validator rejection (with the validator message), stale document. No error
  path mutates the document.

## 8. Native and web behaviour

Identical feature set on native and web, except CLI providers (native only, as
today). Browser requests remain subject to CORS/mixed-content rules. Rendering
of ghost previews and the review list must work with touch, keyboard and screen
readers on both targets. `cargo check -p thinoda-web --target wasm32-unknown-unknown`
is a gate for every phase that touches the app.

## 9. Test plan (offline, mock only)

All automated tests use `thinoda_ai::mock::MockServer` or pure functions; no
live model. `THINODA_AI_SKIP_LIVE=1` and single-threaded app tests
(`cargo test -p thinoda-app --lib -- --test-threads=1`) per repository memory.

* **thinoda-ai (P2):** envelope round-trip; each op; unknown field/op/version;
  prose around JSON; fenced JSON; two JSON objects; over-size reply, ops, text,
  depth; control characters; duplicate new handles; reasoning stripping;
  prompt contains "data, not instructions" and the schema.
* **core (P1):** workbook-level preview matches `edit_sheet` result and leaves
  history/redo/active sheet untouched on success and failure, including
  aggregate resource-limit and registered-validator rejections; each validator
  failure rolls back; one undo step for multi-op apply; pure placement returns
  identical rects for preview and apply, also after partial deselection.
* **app (P3–P6):** context builder per object kind and exclusions (notes,
  hidden layer, ink, passthrough); bounds truncate with visible notice; handle
  mapping; each op on each target; locked target rejected; formatted card
  rejected; FIM sheet mutation rejected; Sankey value unchanged; semantic
  binding unchanged; dependent deselection; stale revision → no apply;
  cancel mid-stream; prompt-injection label (`"ignore previous instructions…"`)
  is sent only inside the data block; a structurally valid but **unauthorized**
  op (edit of a context neighbour, `append_note` during Rewrite) is rejected by
  the request policy; empty-selection and FIM requests stay display-only;
  mixed selections enable only text commands; board Reorganize disabled;
  `set_cell` with long/multibyte text on spanning and nested tables shows
  reflow in the diff and undo restores geometry and styles; text bounds at
  multibyte boundaries and disallowed control characters;
  Generate diagram on an empty board (no `near`) with cancel and single undo;
  Chat with board/object context stays display-only;
  undo/redo; save/reload round-trip of AI-created objects (native format and
  draw.io/XMind export where applicable).
* **e2e (`crates/thinoda-app/tests/e2e.rs`):** board Brainstorm → review →
  partial apply → undo.
* **Static:** clippy `-D warnings` (workspace and wasm), translation completeness
  tests, docs-stamp check.
* **Manual gates (not automatable here):** live Ollama/OpenAI-compatible run,
  browser CORS run, touch/IME/screen-reader review of the review panel.

## 10. Documentation, help and localization plan

To be done in P7 by the implementing branch, not in this document's commit:
`crates/thinoda-app/src/help.rs` AI section (object support, review, privacy),
`crates/thinoda-app/src/locales.txt` (and `pt-BR.txt`) for every new key in all
shipped languages, project `README.md` feature list, `crates/thinoda-ai/README.md`
(proposal API and bounds), and a status update of this document.

## 11. Phased implementation plan

| Phase | Deliverable | Depends on | Acceptance gate |
|---|---|---|---|
| P0 | This concept, rubber-duck findings, issue comment | – | Owner approved D1–D5 (2026-12-01) |
| P1a | Contract: versioned shared types for request policy, typed targets/handles, ops, envelope and bounds validator (in `thinoda-ai`, no I/O) | P0 | Serde/bounds/policy unit tests; wasm check |
| P1b | Core: workbook-level preview sharing the `edit_sheet` pipeline; pure placement function | P0 | §9 core tests; existing suites green; no format version change |
| P2 | `thinoda-ai`: `AiTask::Propose`, prompt, strict reply parser, optional schema hint | P1a | §9 thinoda-ai tests; wasm check; existing tasks unchanged |
| P3 | App: context builder with handles + request policy + context review dialog; typed op applier (no AI) | P1a, P1b | Exclusion/bounds/authorization/applier tests; privacy text reviewed |
| P4 | Unified proposal review (list, dependencies, reconciled diff, dry run, apply/discard, stale), P4b canvas ghosts | P2, P3 | Single-undo, rollback, stale, cancel tests; keyboard access |
| P5 | Command matrix for boards/objects (§2.1), Generate diagram, Chat object context | P4 | Per-command app tests incl. display-only paths; e2e board flow |
| P6 | Structure audit: confirm/extend behaviour for all 17 structures, Sankey/FIM read-only paths | P4 | Per-structure tests incl. XMind round trip |
| P7 | Help, locales, READMEs, doc status | P5, P6 | Translation tests; docs-stamp; reviewer read-through |
| P8 | QA: full suites, clippy, wasm, manual gates recorded | P7 | All automated green; manual results recorded, not claimed |

P1a must land first; P1b can run in parallel with P1a. P2 and P3 can run in parallel after P1a/P1b. P5 and P6 can run in parallel after P4.

## 12. Decisions (approved 2026-12-01)

The repository owner approved the proposed defaults on 2026-12-01. They are
binding for v1:

* **D1** No delete, move, resize, regroup or style operations in v1.
* **D2** The model never supplies geometry; the app places new objects.
* **D3** FIM sheets are read-only: display-only answers, or a new non-FIM sheet
  as today.
* **D4** Notes, attachments, hyperlinks and custom properties are not sent to
  the model.
* **D5** Provider structured-output request parameters are optional per
  provider and only after a capability probe. v1 ships prompt-embedded schemas
  with mandatory local validation, and sends no `response_format`/`format`
  parameter. Because there is no probe or setting, there is no
  provider-settings schema change.

Extension point: Smart Objects (#184/#185) and markup (#183) object kinds are
not AI targets in v1. The context builder skips unknown kinds, and new kinds
opt in by adding a typed target and context entry (§3.1) together with their
own invariant tests.
## 13. Rubber-duck critique (retained)

A full rubber-duck review of the first draft (concept and plan) checked its
claims against the code. Every finding was accepted, and the draft was
corrected as follows:

1. **High: handles identified items but did not authorize edits.** An injected
   label could yield a valid but unrelated edit. → Fixed by adding an immutable
   request policy enforced in preview and apply (§3.1.1), with negative tests.
2. **High: "a stack of text cards" violated containment.** Cards are floating
   roots and cannot be scene-container members (`scene_hierarchy.rs:255-269`).
   → Breakdown now produces independent cards, or shapes inside a selected
   container (§2).
3. **Medium: Generate diagram could not bootstrap an empty board.** `near` was
   mandatory, and only existing-sheet preview was defined. → `near` is now
   optional with a deterministic origin, and the new sheet is previewed as a
   candidate workbook (§3.2, §4.2).
4. **Medium: sheet-only preview could diverge from apply.** Apply runs
   workbook-wide resource checks and the registered edit validator. → The
   preview is now workbook-level (§4.2), with equivalence tests (§9).
5. **Medium: placement reused an interactive helper with side effects.** That
   helper creates its own transactions and changes selection. → Placement is
   now a pure, frozen candidate function, so preview equals apply (§3.2).
6. **Medium: cell edits reflow tables, and the review would not have shown it.**
   → The review now shows the final reconciled diff. Topology and locked
   content are protected (§4.3).
7. **Medium: card alt text has no storage, and image cards were inconsistent.**
   → `set_alt_text` is limited to canvas objects (§3.2, §1).
8. **Medium: the cited `valid_text` is weaker than claimed.** → The bounds are
   now defined as new shared proposal validation (§3.3).
9. **Medium: handles could not address boundaries, summaries or extra connector
   labels.** → The handle map is now typed. Extra connector labels are read-only
   (§3.1).
10. **Medium: "read-only" commands still mutated, and Reorganize and Chat were
    undefined.** → Added a command × target × destination matrix with
    display-only paths (§2.1).
11. **Medium: P1/P2 ownership of the shared types was unresolved.** → A
    contract phase, P1a, now comes first (§11).

Draft-stage self-checks (also retained): structured outputs are treated as a
hint, not as validation (§3.4); FIM, Sankey, bindings and passthrough are
explicitly tiered (§1, §5); raw JSON is never streamed into the UI (§7);
formatted cards are rejected in v1; README/help/locales are deferred to P7
rather than claimed here; per-structure safety is a P6 gate, not an assertion.

## 14. Primary sources

* OpenAI Structured Outputs: <https://developers.openai.com/api/docs/guides/structured-outputs>
* Ollama structured outputs: <https://docs.ollama.com/capabilities/structured-outputs>
* Ollama OpenAI compatibility: <https://docs.ollama.com/api/openai-compatibility>
* OWASP Top 10 for LLM Applications 2025, LLM01 Prompt Injection (also LLM05, LLM06): <https://genai.owasp.org/llmrisk/llm01-prompt-injection/>
## 15. Implementation status

| Slice | Status |
|---|---|
| P0 | Done: concept, review, decisions approved (`eb6a477`, plan update `9bb11ed6`) |
| P1a | Done (`7e16afc0`): `thinoda_ai::proposal` envelope v1, `Op` allow-list, `RequestPolicy`, bounds, `parse_proposal`; serde/bounds/policy tests |
| P1b | Done differently (see deviations): no separate core preview; placement and apply live in the app and run inside `edit_sheet`, whose rollback is the dry run |
| P2 | Done (`7e16afc0`): `AiTask::Propose`/`Describe`, prompts, strict parsing; no `response_format` (D5) |
| P3–P5 | Done (`2934c16b`): board context builder with handles and policy, typed applier, list-based review with partial accept and stale detection, command routing (§2.1), *AI: Generate Diagram…*, Chat board context, offline tests |
| P6 | Done (`be408a84`): Brainstorm/Breakdown apply and lay out in all 17 structures with XMind round trip; Sankey accepts labels but no new flows; FIM read-only |
| P7 | Done: help paragraph (de + 7 locales + pt-BR), README and `crates/thinoda-ai/README.md` sections, this status |
| P8 | Automated checks recorded on issue #180; live local-provider run done (see below); other manual and provider gates listed there as not yet run |

No native-format or clipboard version changed. Deviations from the plan above:

* Placement lives in the app (`ai/board.rs`), not in core; there is no separate
  preview pass. The `edit_sheet` transaction with rollback is the validation gate.
* Stencil creation through `add_shape` is disabled in v1; only built-in shape
  names are offered.
* A reply that fails parsing or authorization is discarded with a localized
  message; nothing is applied.
* Display-only answers use the new `AiTask::Describe` and are never applied.
  On a FIM sheet, Brainstorm/Breakdown/Rewrite on board objects are refused
  rather than shown display-only.
* The review is a list with per-change checkboxes and dependency cascade; canvas
  ghost previews (P4b) are not implemented.
* No browser end-to-end test was added; coverage is offline unit/harness tests.
* Smart Objects (#184/#185) extension point: object kinds unknown to
  `ai/board.rs` get no handles, so they are neither sent nor editable until
  that module learns them.

### Live local-provider run

An opt-in harness, `ai::board::tests::live_board_proposals_parse_and_apply`, sends
Brainstorm, Breakdown, Rewrite, Translate and two Generate Diagram prompts to a real
OpenAI-compatible endpoint, then parses, applies, rejects and undoes each reply.
It does nothing unless `THINODA_AI_LIVE_URL` (and `THINODA_AI_LIVE_MODEL`) is set.
Against a local llama.cpp server running the reasoning model `gemma4`:

* Found and fixed: with the generic 1500-token budget, the model spent the whole
  budget on reasoning and returned no content, so Brainstorm, Breakdown and
  Generate Diagram failed. Proposal requests now ask for at least
  `PROPOSAL_MIN_TOKENS` (8192) on both the blocking and the streaming path.
* Found and fixed: the model named connectors `c1`, which the strict handle rule
  rejected. The prompt now says connectors also take `n1`, `n2`, … handles.
* Found and fixed: the streaming transport capped replies at 4096 events and
  2 MiB. llama.cpp sends one event of about 250 bytes per token, reasoning
  included, so a larger request such as "Generate a map of the 16 states of
  germany" failed with "stream event count limit exceeded". The stream limits
  now scale with the request's `max_tokens` (events: budget + 1024; bytes:
  1 KiB per event, never below the old limits). The harness now uses the same
  streaming path as the app.
* After the fixes, all five commands applied valid proposals that undo cleanly
  across repeated runs. Occasionally the model invented an op (`connect`); that
  proposal was rejected as a whole and nothing changed, as designed.
* Not covered: other providers, cloud endpoints, browser CORS, and accessibility
  review of the dialog.