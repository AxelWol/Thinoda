_Last updated: 2026-12-02 18:25:35 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Thinoda issue fleet

Planning baseline: 2026-12-01, main revision
`93b4de2983d3eed273aab6a933d5affd19160876`.

## Inventory and scope

All 13 GitHub issues were inventoried: eight open, five closed. There were no
open pull requests or other Thinoda sessions at kickoff. Closed issues #47,
#48, #50, #101 and #136 remain closed; their historical resolutions are not
reopened or treated as proof of complete feature compatibility. In particular,
#101's body still describes evidence gates, and #136's discussion records its
merged fixes and regression fixtures.

| Issue | Workstream | Initial deliverable | Dependencies |
| --- | --- | --- | --- |
| #182 Table interactions | Table controls | Delete-track affordances using existing transactional table commands | None |
| #181 Matrix distribution | Arrangement | Critiqued interaction contract, then row-first, column-first and auto distribution with reassignment | Resolve matrix dimensions, ordering and reassignment semantics first |
| #183 Text markup | Markup | Researched contract for GFM, MathML and LaTeX across text owners | Shared text-owner, rendering and export inventory |
| #180 AI integration | AI | Researched contract for typed AI operations across maps, boards and objects | Explicit operation and consent boundaries |
| #184 Smart Objects | Smart Objects | Researched data/model/editor/rendering contract | Agree bounded data and persistence contract |
| #185 Timeline | Smart Objects | Timeline contract using #184, not a second data framework | #184 before implementation |
| #178 iOS | Apple platforms | Verified feasibility, adaptive UX and packaging plan | Supported Apple toolchain and platform-service inventory |
| #179 iPadOS | Apple platforms | Shared Apple foundation plus tablet/ink contract | Shared foundation with #178 |

The user clarified that #180 is AI expansion only; its iOS opening sentence is
accidental. Apple delivery is owned by #178/#179. Device names in requests are
not evidence of an available device or SDK; research must distinguish verified
platform capabilities from assumptions.

## Phase 0: establish ownership and evidence

The coordinator owns this plan, cross-issue status comments, integration and
merge ordering. Six isolated child workspaces own the workstreams above.
Each must inspect the current implementation rather than assume a missing
feature from an issue title. Existing table context menus already support
row/column deletion; #182 primarily concerns discoverable on-canvas controls.
Existing horizontal/vertical distribution is not the requested matrix layout.

Each child records a concept, phased implementation plan, acceptance criteria,
risks, and a rubber-duck critique with corrections. A critique must name actual
failure modes and unresolved decisions, not simply approve its own proposal.
Research-heavy issues require cited primary product/platform documentation.
Do not claim complete MathML, LaTeX, Office compatibility, Apple delivery or
device QA without corresponding evidence.

## Phase 1: bounded changes and parallel contracts

Implement #182 using existing command/undo/validation paths. Cover merged cells,
locked tables, final-track protection, selection cleanup, cancellation, and
undo/redo. Update its related guide, README and built-in help.

For #181, first settle dimensions, deterministic ordering, spacing, heterogeneous
bounds, transforms, mixed topic/shape selection, locks, container policy and
free reassignment. Implement only after those semantics form a coherent
contract; do not silently substitute existing one-dimensional distribution.

In parallel, the other four workstreams produce dedicated concept documents:

- `docs/MARKUP-ISSUE-183.md`
- `docs/AI-ISSUE-180.md`
- `docs/SMART-OBJECTS-ISSUES-184-185.md`
- `docs/APPLE-PLATFORMS-ISSUES-178-179.md`

Contract-only work must explicitly say that features are not implemented.
Do not advertise planned capabilities in README or built-in help.

## Phase 2: shared text and AI operations

After the respective contracts and open decisions are reviewed, implement #183
and #180 in bounded layers. Preserve source, formatting ownership, semantic
bindings, undo/recovery and existing import/export behavior. Markup needs
bounded parsing, inert rendering, diagnostics for unsupported constructs,
layout/export parity and native/web behavior. AI needs typed validated edits,
preview/consent, bounded requests, cancellation, provider error handling,
privacy boundaries and deterministic offline tests. AI output is untrusted.

### Implementation status and approved decisions

The concepts and implementations for #180, #183 and #184/#185 are merged into
the integration branch, including the Smart Object editor follow-up
`5189f0ef`. Manual acceptance gaps remain tracked on their issues.
#181 and #182 are integrated into both the fleet and `develop` and are closed.
Each workstream retains its own implementation branch:

| Issue | Workspace branch | Approved decisions |
|---|---|---|
| #180 | `axelwol-improved-broccoli` | D1 no delete/move/style operations in v1; D2 no model geometry; D3 FIM read-only; D4 notes excluded from model context; D5 structured outputs optional per provider after a capability probe |
| #183 | `axelwol-markup-concept-183` | Contract defaults; owner approved a draw.io `math=1` import warning |
| #184/#185 | `axelwol-smart-objects-timeline-contracts` | Contract defaults U1–U7 until the owner overrides them |

The Apple unsigned P1 spike is integrated with UIKit scene adoption, the
crate-local Xcode host under `crates/thinoda-ios/apple`, and an objc2
safe-area bridge. Local iOS 27.2 iPhone and iPad simulators rendered the
template chooser and stayed alive, with controls below the status bar. Scene
attachment depends on a workspace `[patch.crates-io]` pinning one upstream
winit 0.30.13 build from the owner's fork (`AxelWol/winit` rev `2f65e97b`):
the `molenick/winit` scene backport plus one commit that reports the full view
from iOS `inner_size`/`inner_position`, fixing stretched rendering and touch
offset on devices. Both commits change only iOS code, but the patch applies to
every platform and
resolves `dpi` 0.1.1 from git. Remove the patch once a compatible winit
release includes scene support. G1 remains open for iOS 26, rotation,
input/editing, lifecycle, Duo, second iPad scene and physical devices; signing
and distribution are not started.

Serial version allocation, from the integration tree at native format 56 and
board clipboard 45:

| Owner | Native format | Board clipboard |
|---|---|---|
| #184/#185 Smart Objects | 57 | `THINODA-BOARD-CLIPBOARD-46` |
| #183 markup (if needed) | 58 | `THINODA-BOARD-CLIPBOARD-47` |
| #180 AI (reserved, unused) | 59 | `THINODA-BOARD-CLIPBOARD-48` |

Each workspace uses only its own pair and keeps reading every lower version. If
branches merge in a different order than these numbers, the coordinator fixes
the order at integration time and re-runs the round-trip tests.

## Phase 3: Smart Objects, then Timeline

Implement #184's bounded data schema, validation, versioned native/clipboard/
recovery round trips and typed commands before the spreadsheet-style editor
and chart renderers. Agree supported chart vocabulary and component toggles;
do not equate vague "all charts" with a tested scope.

Only then implement #185 against that same framework: event identity, date/time
and timezone policy, ordering, table editing, links, event visualization,
accessible alternatives and export behavior. Critique ambiguous/invalid dates,
duplicate IDs, large datasets and source preservation before coding.

## Phase 4: Apple platform foundation and adaptive experiences

Implement the shared iOS/iPadOS entry and platform-service boundaries only
after feasibility research. Sequence lifecycle, storage/recovery, file access,
networking, rendering and build/signing before phone/tablet UX. Specify which
desktop capabilities are redesigned, deferred or unavailable.

Use verified responsive size classes/capabilities rather than hardcoded future
device marketing names. Separate touch, multitouch, keyboard/pointer and stylus
acceptance. Add Apple CI targets only when real toolchain/build commands have
been established; distinguish simulator build evidence from physical-device,
ink, signing and distribution acceptance. Preserve desktop and web targets.

## Phase 5: integration and release gates

1. Children commit only owned files using explicit pathspecs and report commit
   IDs, changed paths, critique, checks, blockers and remaining acceptance work.
2. The coordinator reviews each branch before integration. Contract-only
   branches can integrate first; #182 precedes #181 when shared UI changes
   overlap. Later semantic changes integrate before their dependent consumers.
3. Merge branches into the coordinator's integration branch, never blindly into
   main. Resolve shared README/help/i18n, command IDs, Cargo manifests and format
   version changes serially. Do not copy entire shared files from a child.
4. Re-run affected tests on the combined tree, then existing CI-equivalent fmt,
   workspace clippy/tests, web checks and packaging/export checks as applicable.
   UI tests share a process-wide language: use `--test-threads=1`.
5. Require focused regressions that fail before the fix, meaningful negative
   cases, undo/redo and persistence checks for new mutations, localized/help
   consistency, and independent implementation critique with remediation.
6. Publish issue comments separating concept approval, implementation,
   automated evidence, manual QA and unresolved gates. Do not close an epic
   because its concept document was merged.

No automatic main-branch merge, release, signing, paid service, or unsupported
platform claim is part of the initial fleet launch. Preserve every workspace
with commits or artifacts. A stopped/idle session is not proof of completion.

## Initial plan critique and corrections

- Launching eight implementations simultaneously would collide in model,
  serialization, README, help and UI code. Correction: six ownership groups,
  contract-first epics and serial shared-file integration.
- Table deletion is partly present already. Correction: reuse it and focus on
  missing affordances rather than introduce duplicate mutation logic.
- Timeline depends on Smart Objects. Correction: one shared contract now,
  explicit sequential implementation later.
- iOS and iPadOS share lifecycle/build work. Correction: one Apple foundation,
  separate device-class acceptance; unsupported future device claims are gates.
- "Merge all workspaces" could hide incomplete or untested work. Correction:
  commit/review/integrate individually and validate the combined tree; leave
  unresolved branches intact rather than report success-shaped completion.
