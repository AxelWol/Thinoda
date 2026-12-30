_Last updated: 2026-12-18 11:05:39 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Changelog

All notable changes to Thinoda are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Entries are generated automatically by
[release-please](https://github.com/googleapis/release-please) from
[Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) merged to
`main` (`feat:` → minor, `fix:` → patch, `feat!:`/`BREAKING CHANGE:` → major;
while the version is `0.x`, breaking changes bump the minor version). See
[Releasing](README.md#releasing) for details.

## Unreleased

### Added

- Sankey, alluvial, probability and circular-flow starter templates; exact decimal
  shared weights, Data-tab flow editing, proportional ribbons, optional color
  scale, atomic validation and undo/redo.
- Six localized Sankey starters (including Blank Sankey) explain their reference
  basis in node notes. Unset links remain visible/selectable; capped number edits
  keep correctable drafts. Lossy probability conversions reject without mutation.
- Stale or externally edited draw.io Sankey extensions import as ordinary editable
  cells with an explicit warning. Shared label bounds cover hits, lasso and crops;
  unsupported rotation/routing controls are guarded rather than silently ignored.
- Native v25 flow persistence and version-aware clipboard/recovery/XMind support;
  draw.io semantic extension with export-loss diagnostics.

- Boards template category with Blank Canvas, Multi-root Map, Brainstorm Wall,
  Retrospective Board, Kanban Board, Business Model Canvas, Flowchart and SWOT
  Board; board content is created in the UI language (all ten catalogs).
- Background web-shell update checks with distinct ready and next-launch
  installed notices, immutable build identity and no forced document reload.
- Background native stable-release checks with current/new versions, release
  notes/changelog and download links (no automatic native installation).
- Dismissible update notices in all ten languages and light/dark mode,
  bounded networking/backoff, lifecycle tests and updated privacy documentation.

## [1.2.0](https://github.com/AxelWol/Thinoda/compare/v1.1.0...v1.2.0) (2026-12-30)


### Features

* release unified controls, sheet templates and phone layouts ([25449d5](https://github.com/AxelWol/Thinoda/commit/25449d56b3f30c3e39499988cc7bd655f457c913))
* **ui:** sheet templates, phone and tablet layout, drawing without a dialog ([718ba6b](https://github.com/AxelWol/Thinoda/commit/718ba6bc802a802a8cc3c953032633887700860c))
* **ui:** unify controls and colors, add sheet templates and phone layouts ([91ad85f](https://github.com/AxelWol/Thinoda/commit/91ad85f69a2953a732c0e6732977416fcfa0ecda))
* **ui:** unify header, status bar and color controls ([5c0539d](https://github.com/AxelWol/Thinoda/commit/5c0539da84a25f567eb5d58960de99b3c92676aa))


### Bug Fixes

* **app:** keep clicks and taps that follow a closed dialog ([c6faff2](https://github.com/AxelWol/Thinoda/commit/c6faff2ac5c387bb6d516e0a0254c68af59b2ca8))
* **app:** keep clicks that follow a canceled sheet rename ([4396acb](https://github.com/AxelWol/Thinoda/commit/4396acba0089d4a61b343bd2152c7e1adfaca660))
* **core:** count every workbook edit as a possible sheet reorder ([d4ef949](https://github.com/AxelWol/Thinoda/commit/d4ef94987088285c791bb6d0e03854670ad1175a))
* **gantt:** show readable notices for non-working dates ([e845065](https://github.com/AxelWol/Thinoda/commit/e8450658b85ceae4a91357303377d47a67f4d3d7))
* **gantt:** show readable notices for non-working dates ([c94577c](https://github.com/AxelWol/Thinoda/commit/c94577c508020ede59ae872ca6e8b1d3e8c4c0a5))
* **ui:** end color drafts with their field and guard strokes by sheet order ([252c22f](https://github.com/AxelWol/Thinoda/commit/252c22fe532fe7a1f92f4992e5f808b444984d6e))
* **ui:** keep dialog and panel content clear of dividers and scroll bars ([39604bb](https://github.com/AxelWol/Thinoda/commit/39604bb83fd0a7699836d146cb8697d9522d4cdf))
* **ui:** keep New Tab inside narrow and zoomed ribbon windows ([b1fe579](https://github.com/AxelWol/Thinoda/commit/b1fe579b5473c22dd3e0c726452d52ca5e2a112b))
* **ui:** keep sheet templates and color edits with their target ([a65db0b](https://github.com/AxelWol/Thinoda/commit/a65db0bd5c769c30fc3adde6f12f59818ffd77cb))
* **ui:** keep the selection and the outline visible on phones ([36bd4e9](https://github.com/AxelWol/Thinoda/commit/36bd4e91a499e1cd947e69c8c70fc6140cc42475))
* **ui:** keep unfinished colors with their sheet and document ([19feda8](https://github.com/AxelWol/Thinoda/commit/19feda8b720afa24fcd25a53f6eae03951542279))
* **ui:** never lose a long pen stroke that cannot be simplified ([66013fc](https://github.com/AxelWol/Thinoda/commit/66013fc17f5aa1dcdda5ad175d5f17bdcbcad5bf))
* **ui:** repair moved oval shapes and the tree table margin ([1dd2258](https://github.com/AxelWol/Thinoda/commit/1dd22585efac1ca3fbad4da1d6276101a51ab48c))


### Documentation

* link the five-minute video tour in the README ([e458e96](https://github.com/AxelWol/Thinoda/commit/e458e96156054bdd400c9e525938be1423737732))
* mention the English subtitles of the video tour ([0c5aa59](https://github.com/AxelWol/Thinoda/commit/0c5aa59546e5e9ee3d2ee52112947cb19108d3e5))

## [1.1.0](https://github.com/AxelWol/Thinoda/compare/v1.0.0...v1.1.0) (2026-12-18)


### Features

* **ui:** adopt ArtCraft themes and controls across Thinoda ([19a44e8](https://github.com/AxelWol/Thinoda/commit/19a44e892e9292049911b4fea65dd0dcde883b54))
* **ui:** resolve both Thinoda appearances with ArtCraft ([1a43d53](https://github.com/AxelWol/Thinoda/commit/1a43d5375bedfaf2277692981718a849e9b5873d))
* **ui:** use Craft control painters, layout and calendar across Thinoda ([85438eb](https://github.com/AxelWol/Thinoda/commit/85438ebb18150d4261a5dde13d66f1ebc9d7f5c4))


### Bug Fixes

* **ui:** darken ArtCraft surfaces and raise dark-mode contrast ([0bca6f6](https://github.com/AxelWol/Thinoda/commit/0bca6f64cdefe12bbfb442df99ae6bcb59b2d77c))
* **ui:** keep Cancel in reach while AI previews stream ([e96c5a4](https://github.com/AxelWol/Thinoda/commit/e96c5a4edabfeab0b2aff010acab3c4a2ce9a95c))
* **ui:** keep Cancel in reach while AI previews stream ([aa21a7e](https://github.com/AxelWol/Thinoda/commit/aa21a7eedae882f5582093d0258df9353f3d2570))


### Dependencies

* **ui:** integrate the ArtCraft GUI stack across native and web ([637d241](https://github.com/AxelWol/Thinoda/commit/637d241ffe0de4a38857728170a607fd97965574))

## [1.0.0](https://github.com/AxelWol/Thinoda/compare/v0.36.0...v1.0.0) (2026-12-17)


### Features

* **menus:** group editing, board and export actions by task ([a282d15](https://github.com/AxelWol/Thinoda/commit/a282d150ce30553dee30d74a468ffc1fc1ebf373))
* **studio:** streamline menus, dialogs, Outliner and Gantt for Thinoda 1.0 ([c33ef3b](https://github.com/AxelWol/Thinoda/commit/c33ef3b77451dc389077bce69249233d5a4ac993))
* **ui:** bring Studio hierarchy and responsive actions to dialogs ([70947cc](https://github.com/AxelWol/Thinoda/commit/70947cc4889ca50b2299eb7f1ddbad7254de786f))
* **ui:** finish responsive panels and protect editor drafts ([55838a0](https://github.com/AxelWol/Thinoda/commit/55838a0a607a8f90d6964cced3645f2284f14929))
* **ui:** redesign Outliner and Gantt around the active sheet ([f762a6a](https://github.com/AxelWol/Thinoda/commit/f762a6a7c3feae8c9c640055e1a43d6fad55871c))


### Bug Fixes

* **ui:** keep menu labels and shortcuts on one line at fractional DPI ([1c91e51](https://github.com/AxelWol/Thinoda/commit/1c91e51a47166151bb80d6274244b764801d0438))


### Miscellaneous

* **release:** request Thinoda 1.0.0 ([057e8ed](https://github.com/AxelWol/Thinoda/commit/057e8edbec4a330200f919037850b9a75b1f13a3))

## [0.36.0](https://github.com/AxelWol/Thinoda/compare/v0.35.0...v0.36.0) (2026-12-15)


### Features

* **app:** rebuild the project workspace and make handoff scope visible ([70b8f11](https://github.com/AxelWol/Thinoda/commit/70b8f11f1ed410589e3a61ed20c05628715cd077))
* **io:** open PowerPoint as reviewed branch slides and protect MindManager saves ([0e891f3](https://github.com/AxelWol/Thinoda/commit/0e891f3f435ba735fd4499d352d164aa29c3857a))


### Bug Fixes

* **drawio:** retain per-page paper size, visibility and scale ([1515507](https://github.com/AxelWol/Thinoda/commit/151550765d13be85d704992f2cf450565b4d568d))


### Documentation

* add README capability screenshots ([261e1e3](https://github.com/AxelWol/Thinoda/commit/261e1e3e2c6b0fad19f4fc8b397bc7c15061c6da))
* review Thinoda workflows and define the phased Studio rebuild ([108d229](https://github.com/AxelWol/Thinoda/commit/108d22987525233f15516ee994ce4c8bcc24a695))

## [0.35.0](https://github.com/AxelWol/Thinoda/compare/v0.34.0...v0.35.0) (2026-12-08)


### Features

* **export:** print mixed sheets and add full-sheet visuals ([46c104f](https://github.com/AxelWol/Thinoda/commit/46c104ff30735de2ab4cbd5630cbb58217ed6441))
* improve mixed-sheet printing and iOS text input ([2d2ed91](https://github.com/AxelWol/Thinoda/commit/2d2ed911e60e76a94c1a91dc5fda29c8380a1cbc))

## [0.34.0](https://github.com/AxelWol/Thinoda/compare/v0.33.0...v0.34.0) (2026-12-05)


### Features

* **ios:** iCloud Documents storage ([#178](https://github.com/AxelWol/Thinoda/issues/178) [#179](https://github.com/AxelWol/Thinoda/issues/179)) ([8427107](https://github.com/AxelWol/Thinoda/commit/842710710c6c8cb5e6f960d6af4192c80fd5f049))
* **ios:** P4c iPad multi-window ([#179](https://github.com/AxelWol/Thinoda/issues/179)) ([d5c6ef9](https://github.com/AxelWol/Thinoda/commit/d5c6ef9ad426ad01be5a915d3ea57bee4503d1cb))
* **ios:** P4c iPad multi-window ([#179](https://github.com/AxelWol/Thinoda/issues/179)) ([3102b01](https://github.com/AxelWol/Thinoda/commit/3102b0181520d4785410618d0b36a7834f61a1ca))


### Bug Fixes

* **ci:** restore desktop inspector width and fuzz lockfile ([29aa349](https://github.com/AxelWol/Thinoda/commit/29aa3499383be76ab35e4e121c4869836eda4167))

## [0.33.0](https://github.com/AxelWol/Thinoda/compare/v0.32.0...v0.33.0) (2026-12-03)


### Features

* **ai,#180:** P1a/P2 typed proposal contract and Propose task ([7e16afc](https://github.com/AxelWol/Thinoda/commit/7e16afc07b83d40e155e599051b5e294af0032a6))
* **app:** matrix distribution commands, menus and help ([#181](https://github.com/AxelWol/Thinoda/issues/181)) ([898e99e](https://github.com/AxelWol/Thinoda/commit/898e99e7a206089c7a8c3c4063473efdbfc38de0))
* **canvas:** route matrix distribution through board layout ([#181](https://github.com/AxelWol/Thinoda/issues/181)) ([90bd223](https://github.com/AxelWol/Thinoda/commit/90bd223277a7d1f506d228c048542fc1f1351230))
* **core:** add bounded markup projections ([725909f](https://github.com/AxelWol/Thinoda/commit/725909fef22163de7535bf4f983940dc2a8f366e))
* **core:** add restricted markup math interchange ([ca214f0](https://github.com/AxelWol/Thinoda/commit/ca214f05e35593d28f4c77b8a334000a24108f64))
* **core:** matrix distribution layout ([#181](https://github.com/AxelWol/Thinoda/issues/181)) ([8b63c7b](https://github.com/AxelWol/Thinoda/commit/8b63c7b4176f83d059c32dbb22392f5c3261841d))
* **drawio:** import and export draw.io math as markup math ([#183](https://github.com/AxelWol/Thinoda/issues/183) P6) ([f946796](https://github.com/AxelWol/Thinoda/commit/f946796c6ea2358a1772616665ae424aa8e0ed45))
* **ios:** add native app icon appearance variants ([770b284](https://github.com/AxelWol/Thinoda/commit/770b284bd5598ca7e32b620fa78ff82683646c65))
* **ios:** hardware keyboard pin and accessible detached menus ([adf20b3](https://github.com/AxelWol/Thinoda/commit/adf20b3becdd931a67c6ab7a73413824f8ce48df))
* **ios:** start native iOS P1 spike ([1862b19](https://github.com/AxelWol/Thinoda/commit/1862b19193d939f27fca4362c626ec532d67fa4d))
* **markup:** add retained run shaping ([cb03d01](https://github.com/AxelWol/Thinoda/commit/cb03d0167dfbed1b0ecb99131ef2145fc117fd9e))


### Bug Fixes

* **ai:** give proposal requests a reasoning-safe token budget ([#180](https://github.com/AxelWol/Thinoda/issues/180)) ([a52e78e](https://github.com/AxelWol/Thinoda/commit/a52e78e4357b122506cf905fad154264ed5b7fa7))
* **ai:** scale stream limits with the completion budget ([#180](https://github.com/AxelWol/Thinoda/issues/180)) ([767d5ea](https://github.com/AxelWol/Thinoda/commit/767d5eacb3d606b911344a1ce8237bf8f16f0518))
* **ci:** match simulator host architecture to the Rust archive ([97da8bb](https://github.com/AxelWol/Thinoda/commit/97da8bb895857d844a4c6f70168df9bf6d300695))
* **ci:** use GitHub Xcode 27 runner label ([27fedc2](https://github.com/AxelWol/Thinoda/commit/27fedc2852c92b8c21377230ec9afd7acd517eeb))
* **ios:** add asset catalog root metadata ([995ec75](https://github.com/AxelWol/Thinoda/commit/995ec752b0260e450e4d7957d7bc422c107282bf))
* **ios:** adopt UIKit scenes for the simulator host ([5c87895](https://github.com/AxelWol/Thinoda/commit/5c87895ed3738c74f10f39ddb8893df1002e6ffe))
* **ios:** initialize the simulator Metal renderer ([9277deb](https://github.com/AxelWol/Thinoda/commit/9277deb71791f4e6d889027752f1ea940ef5affa))
* **ios:** keep app controls inside UIKit safe areas ([29a6b6d](https://github.com/AxelWol/Thinoda/commit/29a6b6d8b72439b129ddeb06b8931feb4990b237))
* **ios:** link Keychain services and align native deployment targets ([29abb5a](https://github.com/AxelWol/Thinoda/commit/29abb5a98498c2a49ec7c59ff74cb9d0d7b29cf6))
* **ios:** resolve host inputs from Xcode's project directory ([2ea2ffa](https://github.com/AxelWol/Thinoda/commit/2ea2ffa6b0bac9e9c4f0e127d292ffc50849f1eb))
* **ios:** resolve target-specific unused code warnings ([6a15856](https://github.com/AxelWol/Thinoda/commit/6a1585643353997307a8ba20fbebbbc0a333e8b0))
* **ios:** restore headless clipboard bridge ([2fc7aa6](https://github.com/AxelWol/Thinoda/commit/2fc7aa6de9cce6c80d19f3c80fc2f9158c4669d6))
* **platform:** keep credential decoding available on wasm32 ([6862bb2](https://github.com/AxelWol/Thinoda/commit/6862bb2065c099be91a53103928a27698f035eb8))
* **web:** keep mobile canvas content inside safe areas ([b34378b](https://github.com/AxelWol/Thinoda/commit/b34378b71f6b5e2490701e7851c71d3d5d8bbb92))
* **web:** retain shared cloud credential decoder on wasm32 ([084ded6](https://github.com/AxelWol/Thinoda/commit/084ded638de4a7b4a0b664364abe7597ea58f661))


### Documentation

* **#180:** record approved decisions D1-D5 and extension point ([9bb11ed](https://github.com/AxelWol/Thinoda/commit/9bb11ed66b1842dcf140ee7210efe4b3eb35f27c))
* AI across maps, boards and object types concept and plan ([#180](https://github.com/AxelWol/Thinoda/issues/180)) ([eb6a477](https://github.com/AxelWol/Thinoda/commit/eb6a47765a596047ae49f634aa7df9790bf88475))
* **ai:** help, locales and READMEs for board AI ([#180](https://github.com/AxelWol/Thinoda/issues/180) P7) ([aa6c621](https://github.com/AxelWol/Thinoda/commit/aa6c62139618aea4fa661ec44374a9ba004b414f))
* Apple platforms feasibility contract for [#178](https://github.com/AxelWol/Thinoda/issues/178)/[#179](https://github.com/AxelWol/Thinoda/issues/179) ([bc8c00c](https://github.com/AxelWol/Thinoda/commit/bc8c00cb1133036401c90a3d24dae18608696b98))
* **apple:** record bundle ID decision for [#178](https://github.com/AxelWol/Thinoda/issues/178)/[#179](https://github.com/AxelWol/Thinoda/issues/179) ([2f9b29f](https://github.com/AxelWol/Thinoda/commit/2f9b29fbad98a231372826d179a3caeff58ff83e))
* **apple:** record owner decisions for [#178](https://github.com/AxelWol/Thinoda/issues/178)/[#179](https://github.com/AxelWol/Thinoda/issues/179) ([8f0f3a6](https://github.com/AxelWol/Thinoda/commit/8f0f3a6335b31ccc0156ba23904d1128d6f11628))
* describe matrix distribution ([#181](https://github.com/AxelWol/Thinoda/issues/181)) ([b9f3c9d](https://github.com/AxelWol/Thinoda/commit/b9f3c9d7c8734a9fb00398f342d16121fc26405e))
* **ios:** record local simulator setup and scene launch blocker ([91b3956](https://github.com/AxelWol/Thinoda/commit/91b39569f94677f75f24cc3c73d5961c71d8be5d))
* **ios:** record local simulator setup and scene launch blocker ([9f8f982](https://github.com/AxelWol/Thinoda/commit/9f8f98254d641c08cee0b38c3737c58143ca5d72))
* **ios:** record successful Apple CI builds ([b16aea1](https://github.com/AxelWol/Thinoda/commit/b16aea15018ad9bc6a203f50330a325e43860303))
* **ios:** use Device Hub for local simulator runs ([7da010d](https://github.com/AxelWol/Thinoda/commit/7da010d6d0b58bd17f30ff008ae1f5c3467c6b2a))
* markup concept, plan and QA contract for [#183](https://github.com/AxelWol/Thinoda/issues/183) ([5786411](https://github.com/AxelWol/Thinoda/commit/57864115b3cecb9925e79f145aa6656d4a1dbf5a))
* **markup:** accept bounded P1a cuts ([1e20a2f](https://github.com/AxelWol/Thinoda/commit/1e20a2f7f6a5e0d73742754258c77b9630d27af1))
* **markup:** record P8 status and conformance review ([#183](https://github.com/AxelWol/Thinoda/issues/183)) ([989eb23](https://github.com/AxelWol/Thinoda/commit/989eb231f95ba268702b5ee13d7c5df719f6981c))
* plan phased issue fleet and integration gates ([b005e6a](https://github.com/AxelWol/Thinoda/commit/b005e6a3d3681abdfdc25ca91ae03fa137b26a53))
* reconcile fleet implementation and Apple QA status ([a035b0e](https://github.com/AxelWol/Thinoda/commit/a035b0e9b658cfe7fd75fabee6a00656fee8fa62))
* record Apple simulator smoke and winit patch risk ([c4cb602](https://github.com/AxelWol/Thinoda/commit/c4cb60215bd75a5a008d652980a1a0b4661e216f))
* record fleet implementation owners, decisions and version allocation ([8f91e60](https://github.com/AxelWol/Thinoda/commit/8f91e60d45038dead22fb04214897ed06eef9d95))
* refresh docs-stamp for Apple platforms contract ([79ee46c](https://github.com/AxelWol/Thinoda/commit/79ee46c5f4beb884e35ad62db976cf64768e2ef9))
* refresh docs-stamp for Apple platforms contract ([38d9751](https://github.com/AxelWol/Thinoda/commit/38d975198ca9af400fe01a9fd615825a7733e3da))
* refresh P1 feasibility spike timestamps ([0f04c5f](https://github.com/AxelWol/Thinoda/commit/0f04c5f637c68bc2f07ea3a0d8c58bbee7ad270c))
* refresh P1 runner correction timestamp ([d90d8ad](https://github.com/AxelWol/Thinoda/commit/d90d8ad1158507516e82dc108f1e5ee5e1ee8b05))
* Smart Objects and Timeline contracts for [#184](https://github.com/AxelWol/Thinoda/issues/184)/[#185](https://github.com/AxelWol/Thinoda/issues/185) ([c824482](https://github.com/AxelWol/Thinoda/commit/c8244829f155897323cb5aa5f77ac146ee08ba1a))
* stamp Apple platforms feasibility contract ([7f92143](https://github.com/AxelWol/Thinoda/commit/7f921431b3d7fc81d9a257a0285ec414fe219cc1))

## [0.32.0](https://github.com/AxelWol/Thinoda/compare/v0.31.0...v0.32.0) (2026-11-30)


### Features

* gate experimental software board features ([42a10cd](https://github.com/AxelWol/Thinoda/commit/42a10cd6e27085221f4b9cc49580e92b3ea0e847))

## [0.31.0](https://github.com/AxelWol/Thinoda/compare/v0.30.0...v0.31.0) (2026-11-25)


### Features

* add interactive table controls and content-aware row growth ([bdec75f](https://github.com/AxelWol/Thinoda/commit/bdec75fdf2419cf3269c32106b818e24d4b9a6fb))

## [0.30.0](https://github.com/AxelWol/Thinoda/compare/v0.29.1...v0.30.0) (2026-11-24)


### Features

* import legacy HTML font colours ([5e14999](https://github.com/AxelWol/Thinoda/commit/5e149992e5c0398e602e09c71983fe94f56f0e0c))
* import legacy HTML font families ([ed329e1](https://github.com/AxelWol/Thinoda/commit/ed329e1d7297326cc83abfb850b85087152410b2))
* import named legacy font colours ([a61cca1](https://github.com/AxelWol/Thinoda/commit/a61cca14b01a3cfcfd0514c0e587fe6e167c068c))
* parse HTML legacy font colours ([2eecd62](https://github.com/AxelWol/Thinoda/commit/2eecd628ebaeb404f370f9cdc99b6be4ff77ee84))
* preserve legacy font fallback lists ([b3601d1](https://github.com/AxelWol/Thinoda/commit/b3601d1c5f72b384fcc8421a8dfb1ebcc2cb06fd))
* resolve relative HTML font sizes ([8a8eb44](https://github.com/AxelWol/Thinoda/commit/8a8eb4470f82d824773e7f807f4f435ea799adbc))


### Bug Fixes

* approximate CSS numeric font weights ([c32fe73](https://github.com/AxelWol/Thinoda/commit/c32fe732579522ddc89d5049a2d122c916cd3bdf))
* preserve semicolons in draw.io HTML styles ([7fabf87](https://github.com/AxelWol/Thinoda/commit/7fabf87455c4ccfb5686a54e7f0b52f984040881))
* resolve relative fonts from label size ([45904e4](https://github.com/AxelWol/Thinoda/commit/45904e408c6035d7391b76bb49fa30a740684253))
* resolve relative fonts in known vertex styles ([90c910c](https://github.com/AxelWol/Thinoda/commit/90c910ce34a168be0a010fb9f27e30f9bb6fb4f8))
* resolve relative fonts on draw.io vertices ([93cd539](https://github.com/AxelWol/Thinoda/commit/93cd5394b9c0a1f931ec266bf1afebf5f60027e9))
* use draw.io default for relative fonts ([e059a71](https://github.com/AxelWol/Thinoda/commit/e059a7159247491ee51e650ebc9304bbd2b3a46f))


### Documentation

* correct draw.io phase status ([ab489e8](https://github.com/AxelWol/Thinoda/commit/ab489e84fc57b9f62f59e72fb00cb40e0632ba52))

## [0.29.1](https://github.com/AxelWol/Thinoda/compare/v0.29.0...v0.29.1) (2026-11-24)


### Bug Fixes

* accept safe SVG CSS boundary comments ([40d423f](https://github.com/AxelWol/Thinoda/commit/40d423f495679f286df3ed5de09d9b8bed68bff1))
* accept SVG CSS comment boundary whitespace ([238f9ee](https://github.com/AxelWol/Thinoda/commit/238f9eef4e340bfbfc67cb142cd6e3712ede3689))
* accept trailing SVG CSS comments ([a6f5446](https://github.com/AxelWol/Thinoda/commit/a6f5446a288635fc3c749bd583ea7cd70e9e26a4))
* allow standalone SVG url identifiers ([b53ade0](https://github.com/AxelWol/Thinoda/commit/b53ade090583cc24f3c51bf42e8b978a9e770bec))
* disclose approximated draw.io font weights ([c03b3d4](https://github.com/AxelWol/Thinoda/commit/c03b3d467cbb444c4f7d6c7b1d98db35b9a33a26))
* disclose draw.io font fallback loss ([1267795](https://github.com/AxelWol/Thinoda/commit/12677951482339e1d354ca30f1c37e612446f009))
* preserve stencil shadow stroke geometry in exports ([375fe9c](https://github.com/AxelWol/Thinoda/commit/375fe9c01db3581e533e82364e7bdd5feaa80d96))
* preserve SVG colors containing url ([2eb5ae1](https://github.com/AxelWol/Thinoda/commit/2eb5ae1e30c2e60e8a8cade8cfa2dc12f0f6422f))
* tighten editable PowerPoint path bounds ([a1cf2f6](https://github.com/AxelWol/Thinoda/commit/a1cf2f603461d9f7774679640e075b7ca134caa7))


### Documentation

* assess ordered pointer replay ([d3283e1](https://github.com/AxelWol/Thinoda/commit/d3283e1729890609f107b0efeb0219eeb575e607))
* clarify named port identity constraints ([4adf4d5](https://github.com/AxelWol/Thinoda/commit/4adf4d584ee05d00b6ce411e670ee55e8280c8a1))
* clarify variable-input logic gate constraints ([1d4ac05](https://github.com/AxelWol/Thinoda/commit/1d4ac0520bb8dc55f7873e68cb56d0d31ab7106c))
* refine named port integration plan ([baae588](https://github.com/AxelWol/Thinoda/commit/baae588e9fb50f268cdb9aeeb105e90efd19b6f2))
* refine ordered rich label input plan ([080b521](https://github.com/AxelWol/Thinoda/commit/080b52101a87e06f2d324e7b4a10544ee1949478))

## [0.29.0](https://github.com/AxelWol/Thinoda/compare/v0.28.1...v0.29.0) (2026-11-23)


### Features

* accept safe SVG CSS value comments ([ede80d8](https://github.com/AxelWol/Thinoda/commit/ede80d82ac475e828158c4439eff83350ee36a96))
* accept SVG comments after CSS property colons ([68eb800](https://github.com/AxelWol/Thinoda/commit/68eb800d71352105f42e9744cd6224caedf714e3))
* add WebP and GIF visual exports ([#150](https://github.com/AxelWol/Thinoda/issues/150)) ([fa8509d](https://github.com/AxelWol/Thinoda/commit/fa8509ddd1299884fb18e78aaf55ffda26197f49))
* improve draw.io and XMind image interoperability ([be93b32](https://github.com/AxelWol/Thinoda/commit/be93b3265a900a80ab49ebdb51edaa6d0467a6ec))
* move layers panel with keyboard ([22fdbdf](https://github.com/AxelWol/Thinoda/commit/22fdbdf83d9f0f14bc7efd12480418960f43cff2))
* preserve shared XMind WebP images and attachments ([65aa05e](https://github.com/AxelWol/Thinoda/commit/65aa05e7811062b1bc5e18151e034e8487601b72))
* recover compressed XMind SVG pictures ([ec61f3d](https://github.com/AxelWol/Thinoda/commit/ec61f3d8924783010158e7137bd25e804ac4679e))
* recover embedded JPEGs in XMind SVG pictures ([53da1c0](https://github.com/AxelWol/Thinoda/commit/53da1c05bec36e506554dae0d856139e071d8013))
* recover embedded PNGs in XMind SVG pictures ([7892d6a](https://github.com/AxelWol/Thinoda/commit/7892d6a6659f3b59e3b7e4af114d3f2e39134132))
* recover embedded static GIFs in XMind SVG ([b184b25](https://github.com/AxelWol/Thinoda/commit/b184b25904a0ac897883fd45683d0fd13201bf69))
* recover embedded static WebP in XMind SVG ([28d8153](https://github.com/AxelWol/Thinoda/commit/28d81535a6414983968d8c87b9731043bfd52697))
* recover legacy XMind WebP pictures ([dc204f2](https://github.com/AxelWol/Thinoda/commit/dc204f2900de58be4cea0fe9a6eb7996faf3d40a))
* recover static XMind GIF pictures ([4ae90c5](https://github.com/AxelWol/Thinoda/commit/4ae90c5379f82aae902ebbb415fe41a6d304475c))
* recover static XMind WebP pictures ([3e6898e](https://github.com/AxelWol/Thinoda/commit/3e6898e83b2992b24ed76394d5e716bdf8ab94a9))
* recover SVG styles with safe CSS comments ([2162f32](https://github.com/AxelWol/Thinoda/commit/2162f3255b5f5e396e770693628c65f4f22604f8))


### Bug Fixes

* disclose dropped edge label backgrounds ([7c31efc](https://github.com/AxelWol/Thinoda/commit/7c31efc1a47121b1dd8d8abbb017d8e11f66ca66))
* disclose dropped edge label geometry ([195e5e6](https://github.com/AxelWol/Thinoda/commit/195e5e6e8d5593ed118523011a205aee2fb6bbf1))
* gate Windows ribbon in layers test ([e4f61e0](https://github.com/AxelWol/Thinoda/commit/e4f61e00f5f7bc422960918638b02e8592bced2c))
* preserve folded drawio connector label formatting ([eb42674](https://github.com/AxelWol/Thinoda/commit/eb4267433bf867b6c09bb5d65a5fee87fdf2067a))
* preserve sheet background in JPEG export ([b34b3fb](https://github.com/AxelWol/Thinoda/commit/b34b3fbad4efe3a8a62b01c6c4775399d7919aa5))
* protect XMind resource limits during recovery ([d694c60](https://github.com/AxelWol/Thinoda/commit/d694c604a9b07390c62f623459c1a771a63e3093))
* report flattened drawio structural cells ([cfc2054](https://github.com/AxelWol/Thinoda/commit/cfc2054cd1d4702b88340dec29ad1df1bd081ad6))
* report invalid edge label text opacity ([b0b5632](https://github.com/AxelWol/Thinoda/commit/b0b5632e78d804c75ae822f38bd902701725c523))
* report omitted drawio edge children ([5c1f799](https://github.com/AxelWol/Thinoda/commit/5c1f799ebcd52bbe40409a45bfc92e428bba5134))
* require SVG namespace for embedded images ([c212250](https://github.com/AxelWol/Thinoda/commit/c2122500e970dd6c67f120e8bdebdd852ead940d))
* reserve XMind pictures per sheet ([2d0d53f](https://github.com/AxelWol/Thinoda/commit/2d0d53f681980f2f8f9eaed47a96e9d118c538d9))
* validate SVG image link namespaces ([23d40a7](https://github.com/AxelWol/Thinoda/commit/23d40a7b67527e8b6473f11dd7c0451ae4d48448))
* validate SVG presentation references ([71689c2](https://github.com/AxelWol/Thinoda/commit/71689c27e3a4617def3a092ded939c85321deb2b))


### Documentation

* critique embedded SVG WebP recovery ([1a4d538](https://github.com/AxelWol/Thinoda/commit/1a4d538eeef3617389357eb73aa27ad540e87d4b))
* keep partial drawio phases open ([31ab1f8](https://github.com/AxelWol/Thinoda/commit/31ab1f8ed999a79ec359a6b0ab656400648a9bd1))
* track completed keyboard port cycling ([3035763](https://github.com/AxelWol/Thinoda/commit/3035763e3118a800342bad6d87990468b5da42ca))

## [0.28.1](https://github.com/AxelWol/Thinoda/compare/v0.28.0...v0.28.1) (2026-11-22)


### Bug Fixes

* keep card formatting menus near selected objects ([b69faf7](https://github.com/AxelWol/Thinoda/commit/b69faf76065b1cf2aec32e80f8a9b67890c47686))

## [0.28.0](https://github.com/AxelWol/Thinoda/compare/v0.27.2...v0.28.0) (2026-11-20)


### Features

* **xmind:** improve XMind support and add XMindMark ([fddd600](https://github.com/AxelWol/Thinoda/commit/fddd6001248bdf64928921f8814883477f7d1a4a))


### Bug Fixes

* **ui:** stabilize structure picker popup geometry ([cd6c2a9](https://github.com/AxelWol/Thinoda/commit/cd6c2a932e238116fbfb50e1b3a56f92daad9170))

## [0.27.2](https://github.com/AxelWol/Thinoda/compare/v0.27.1...v0.27.2) (2026-11-19)


### Bug Fixes

* **xmind:** ignore ancillary desktop package entries on import ([48ace69](https://github.com/AxelWol/Thinoda/commit/48ace69c529a0aadd0f9ee40f7e441b8cc8d5774))
* **xmind:** ignore ancillary desktop package entries on import ([5b94b80](https://github.com/AxelWol/Thinoda/commit/5b94b803b1d74403b6794a36c7ecefa0b4fb4124)), closes [#136](https://github.com/AxelWol/Thinoda/issues/136)

## [0.27.1](https://github.com/AxelWol/Thinoda/compare/v0.27.0...v0.27.1) (2026-11-18)


### Bug Fixes

* **ci:** repair fuzz lockfile and retry Apple signing timestamps ([10c4acc](https://github.com/AxelWol/Thinoda/commit/10c4acced80c2ee9598ab062baf7bf652239d325))

## [0.27.0](https://github.com/AxelWol/Thinoda/compare/v0.26.0...v0.27.0) (2026-11-17)


### Features

* **canvas:** navigate nested scene containers by keyboard ([bb097fb](https://github.com/AxelWol/Thinoda/commit/bb097fbef84d24db996c60f06cfc7a40d1c7ff90))
* **core:** enforce shared document transaction guards ([ba364fe](https://github.com/AxelWol/Thinoda/commit/ba364fe92db94f85023380d3f6f83a5636637061))
* **core:** persist collapsed scene containers ([d795355](https://github.com/AxelWol/Thinoda/commit/d795355266b765786fe7d53ceccdb064bbc93060))
* **core:** persist free-container scene hierarchy ([21ff8cf](https://github.com/AxelWol/Thinoda/commit/21ff8cf09ddedcb398c5eeb8f0a8401523818542))
* **core:** project collapsed scene visibility and routing ([d8df198](https://github.com/AxelWol/Thinoda/commit/d8df19892336cc78bc8cf6a6e8410656e445b160))
* **core:** prototype shared scene hierarchy ([26d69c0](https://github.com/AxelWol/Thinoda/commit/26d69c06217f32d0824dbb71b36a67220dcbfb50))
* **core:** reconcile nested scene reparent previews ([0086e1d](https://github.com/AxelWol/Thinoda/commit/0086e1d48e2fb114880a8eaf2ee3b107204a005f))
* **core:** support nested scene ordering and reconnection ([1954f9b](https://github.com/AxelWol/Thinoda/commit/1954f9b8308a0e2ba21ece357f6105270d95b190))
* **drawio:** expand data-driven stencil support ([844f2cf](https://github.com/AxelWol/Thinoda/commit/844f2cf1d36d213f90508ba7537a7948ba0bfaeb))
* **editor:** author free-container hierarchy in properties ([368fe2e](https://github.com/AxelWol/Thinoda/commit/368fe2e27eac50dfef7bf754d515b35e4b050b2b))
* **editor:** expose explicit container collapse controls ([9a3b834](https://github.com/AxelWol/Thinoda/commit/9a3b8348e536a5fcb45653ddffc8f3d2066c36aa))
* **templates:** add editable Software starter diagrams ([c4acd1d](https://github.com/AxelWol/Thinoda/commit/c4acd1d3c47c60f9e9624adc8f45a4c736baac02))


### Bug Fixes

* **drawio:** warn on flattened nested containers ([396a3d4](https://github.com/AxelWol/Thinoda/commit/396a3d4a839fe6df1f273ac890c8c510c9cf9059))


### Documentation

* design common swimlane and socio-technical editor foundations ([e41e428](https://github.com/AxelWol/Thinoda/commit/e41e428cc9fd2a3fcc65ff87e2b270d514c0620f))
* **stc:** define initial semantic data shape ([8ef89e5](https://github.com/AxelWol/Thinoda/commit/8ef89e5e8d0450908de897e051b5d4614fc8e38f))

## [0.26.0](https://github.com/AxelWol/Thinoda/compare/v0.25.1...v0.26.0) (2026-11-13)


### Features

* add Sankey diagram family and extend draw.io support ([6c1db07](https://github.com/AxelWol/Thinoda/commit/6c1db07ed307e95425ed00a80c88b5c1b0e0c63f))
* add Sankey diagram family and extend draw.io support ([e26b6db](https://github.com/AxelWol/Thinoda/commit/e26b6db2ebc4caf4a71c3cdf9da92ca94fa6cdf2))
* **sankey:** add named alluvial stages ([02b0e28](https://github.com/AxelWol/Thinoda/commit/02b0e2825fb5065ad9ebc5a676bcc230a4e2ffec))
* **sankey:** include rank-skipping links in crossing reduction ([126a864](https://github.com/AxelWol/Thinoda/commit/126a864df1aa03d0f3615116256f8a2be66c5461))
* **sankey:** manage alluvial stages ([88b33ca](https://github.com/AxelWol/Thinoda/commit/88b33ca0f2320674a07417c4037e8e1364cc894c))
* **stencil:** declarative JSON stencil interpreter, data library and draw.io XML adapter ([18bd156](https://github.com/AxelWol/Thinoda/commit/18bd156a8a014aa8e99237e4d678f0a41088c403))


### Documentation

* **drawio:** require a declarative JSON stencil interpreter ([d39a882](https://github.com/AxelWol/Thinoda/commit/d39a88212db05bcf2694c0cb725423cfd43cabf6))

## [0.25.1](https://github.com/AxelWol/Thinoda/compare/v0.25.0...v0.25.1) (2026-11-11)


### Bug Fixes

* recover browser documents safely at startup ([bdf57a3](https://github.com/AxelWol/Thinoda/commit/bdf57a380d8ec264337bda3111e5c79f6a45a0cf))
* safely recover browser documents and explain startup choices ([5328ebc](https://github.com/AxelWol/Thinoda/commit/5328ebc1811120181b40c5bd50efaac16fa33bdd))

## [0.25.0](https://github.com/AxelWol/Thinoda/compare/v0.24.0...v0.25.0) (2026-11-11)


### Features

* support editable UML final states ([ea5736d](https://github.com/AxelWol/Thinoda/commit/ea5736db7b4cfe2b824405808e5655cd18ae46d7))


### Bug Fixes

* disclose unsupported draw.io placeholders ([57b9655](https://github.com/AxelWol/Thinoda/commit/57b96553c34fa654f994b6986e02ae09a8d1b666))
* preserve browser documents and draw.io geometry ([3217341](https://github.com/AxelWol/Thinoda/commit/321734135c0bffed14b566676179a9b63e5f816a))
* preserve browser documents and draw.io rounding ([795bffd](https://github.com/AxelWol/Thinoda/commit/795bffdc758b2051d3bf530e06524f20193ad437))
* preserve draw.io waypoint ordering ([797d273](https://github.com/AxelWol/Thinoda/commit/797d273bc9f9f493aedc635f1af2b7c0e26507bb))

## [0.24.0](https://github.com/AxelWol/Thinoda/compare/v0.23.1...v0.24.0) (2026-11-09)


### Features

* add contextual shape formatting controls ([19cf155](https://github.com/AxelWol/Thinoda/commit/19cf15502ff2437199c22e429614043d8788434d))
* add draw.io connector drop modifiers ([3219ebe](https://github.com/AxelWol/Thinoda/commit/3219ebee61ef4deec583c8b3d0dd2965ff2d3046))
* **drawio:** add default connector points ([6e7f6a0](https://github.com/AxelWol/Thinoda/commit/6e7f6a01ed9c4a4fffd924762841391046277f4a))
* **drawio:** import folded notes as editable cards ([f99294f](https://github.com/AxelWol/Thinoda/commit/f99294f1b5bbdac0bae1c43533182ef7efe241de))
* **drawio:** preserve editable double ellipses ([3f76bc1](https://github.com/AxelWol/Thinoda/commit/3f76bc1bf424f04c9516f364480734c672a67019))
* **drawio:** preserve fixed connector attachments ([b6c5b3b](https://github.com/AxelWol/Thinoda/commit/b6c5b3b9289df3a32f47cd7fd27a7a24232400e6))
* **drawio:** preserve grid and snapping settings ([ee1c2dc](https://github.com/AxelWol/Thinoda/commit/ee1c2dc55a8f77485dc055ed9660deaf1d11ac55))
* **drawio:** preserve page background colors ([0b98806](https://github.com/AxelWol/Thinoda/commit/0b9880687e7a76f5ec8f3fdf3c3f9cee23d281cf))
* **drawio:** support double-ellipse connector points ([d9a5ebb](https://github.com/AxelWol/Thinoda/commit/d9a5ebb0d6521de7459eb580b7a36ed983c259de))
* export editable draw.io images ([de51596](https://github.com/AxelWol/Thinoda/commit/de51596a84c3ec8a047d42a6b555c9ff76baa73c))
* import embedded draw.io HTML ([5a637a9](https://github.com/AxelWol/Thinoda/commit/5a637a9ff435fd9ae7906ef4f95fb11ef420b047))
* retain draw.io partial rectangle sides ([97203b4](https://github.com/AxelWol/Thinoda/commit/97203b46cc9dd8025a185aa8a7fc2d64e8d00d82))


### Bug Fixes

* **ci:** unblock native test jobs ([d6d85a3](https://github.com/AxelWol/Thinoda/commit/d6d85a3d69229c7a778d7e532a6102c5fdb15463))
* **drawio:** scope paste warnings to the first page ([c596a83](https://github.com/AxelWol/Thinoda/commit/c596a839d3e5c0078f8cfe6ae37f147059e0e1ba))
* import legacy draw.io image metadata ([41606be](https://github.com/AxelWol/Thinoda/commit/41606befcddb89d2bc8cec05f8ea5fd38130354a))
* report draw.io clipboard omissions ([c49cf2c](https://github.com/AxelWol/Thinoda/commit/c49cf2cc355636e5b385e06872aa4523a5aca4ed))
* report draw.io connector detachments ([79518b3](https://github.com/AxelWol/Thinoda/commit/79518b34aba0112d2e9a8a0d0cad322f0f87ad6a))
* report malformed draw.io points ([0e5817c](https://github.com/AxelWol/Thinoda/commit/0e5817c1da5330b85e084765f2e7d3c67767a64b))


### Documentation

* add draw.io reference PNG exports ([36d067c](https://github.com/AxelWol/Thinoda/commit/36d067ce99955686b633b906565b89d021078098))

## [0.23.1](https://github.com/AxelWol/Thinoda/compare/v0.23.0...v0.23.1) (2026-11-06)


### Bug Fixes

* stabilize macOS Intel ticket delivery ([95f8998](https://github.com/AxelWol/Thinoda/commit/95f8998804008b649878991062197640d34e531c))

## [0.23.0](https://github.com/AxelWol/Thinoda/compare/v0.22.1...v0.23.0) (2026-11-05)


### Features

* integrate zone membership and harden CI ([d3de894](https://github.com/AxelWol/Thinoda/commit/d3de894b12def4a0370c1eab4633438db70e499b))
* manage Zone membership from dedicated menus ([43cd226](https://github.com/AxelWol/Thinoda/commit/43cd22688079423ee29d36e608afb3bd06bdd907))


### Bug Fixes

* publish verified release assets safely ([db0b8ec](https://github.com/AxelWol/Thinoda/commit/db0b8ec57c8741860b7522c327bcfd19b98e864d))
* retry transient Trunk download failures ([6728745](https://github.com/AxelWol/Thinoda/commit/67287459f162eaa60667dab11ab0e1de5d5e33ec))
* stabilize production browser CI ([15451dc](https://github.com/AxelWol/Thinoda/commit/15451dcf5e0e92fbb7bf743c3e9c80d9973c8201))
* stabilize Settings touch tests on macOS Intel ([22b6a63](https://github.com/AxelWol/Thinoda/commit/22b6a63dadf9d3c5c4ffeb64e164bace5c5ff31d))
* stabilize Settings touch tests on macOS Intel ([db63f1f](https://github.com/AxelWol/Thinoda/commit/db63f1f088b8c9c67e4aea50d6659eebb982ca47))

## [0.22.1](https://github.com/AxelWol/Thinoda/compare/v0.22.0...v0.22.1) (2026-11-05)


### Bug Fixes

* restore CI and release validation ([1314aa6](https://github.com/AxelWol/Thinoda/commit/1314aa6229a871fb84a8d469a14c40b0ba6e135a))
* restore italic exports and reliable settings tests ([0da5468](https://github.com/AxelWol/Thinoda/commit/0da546847acff633d715534be9d23d453e17ab5c))
* restore native CI and release validation ([9c4d43f](https://github.com/AxelWol/Thinoda/commit/9c4d43fb0badd952494e5561bc757fa1d587a8f6))

## [0.22.0](https://github.com/AxelWol/Thinoda/compare/v0.21.0...v0.22.0) (2026-11-04)


### Features

* add affinity and priority board templates ([94d5a6d](https://github.com/AxelWol/Thinoda/commit/94d5a6dac3cad68b7648e098c7ea4e9226d457c7))
* add freeform board editing and presentation ([cbe9f52](https://github.com/AxelWol/Thinoda/commit/cbe9f527bdb16df0dee6f2cc19aab469cd55536c))
* add graphical board shape picker ([fe94747](https://github.com/AxelWol/Thinoda/commit/fe94747c2f7ff3c196ecb61f0fd4ca3ca409b40b))
* add graphical ink context controls ([5e89548](https://github.com/AxelWol/Thinoda/commit/5e8954873367a49d4255b1b89585f1a688d9679f))
* add localized meeting board template ([95a367f](https://github.com/AxelWol/Thinoda/commit/95a367f86de1337d58b0634f37733337a28474d6))
* add safe strikethrough to notes ([3659c4c](https://github.com/AxelWol/Thinoda/commit/3659c4cf6c27677c5eb31186180a119dec87d176))
* add selected connector controls ([df0fee3](https://github.com/AxelWol/Thinoda/commit/df0fee34b648ba1a80493c6489a1eb61f057baf2))
* add swimlane board template ([c18bd82](https://github.com/AxelWol/Thinoda/commit/c18bd8250766ab9b14f3fbf75c7e8035ff52cc50))
* add user journey map board template ([f2ab3f6](https://github.com/AxelWol/Thinoda/commit/f2ab3f61604bf957d06e20cae0e5b0833fedcff7))
* add whole-card text formatting ([14aa61b](https://github.com/AxelWol/Thinoda/commit/14aa61becdb5189c79c9aa20a1b1b8b03e239644))
* add Zone background styling and Moodboard template ([11bde13](https://github.com/AxelWol/Thinoda/commit/11bde131aa6a0c1f09de93b3040c815032491049))
* **ai:** add local Ollama and AI settings shortcuts ([48a8d70](https://github.com/AxelWol/Thinoda/commit/48a8d705aa07c6fa19a1fd7760b2259794a6db6e))
* preserve styling in card title editors ([57035b9](https://github.com/AxelWol/Thinoda/commit/57035b945840d40c2b00432600e0f6c984219b2c))
* separate board tools in context menu ([0d12994](https://github.com/AxelWol/Thinoda/commit/0d12994ace61bf1cb68d6603fbc7c91a03955278))


### Bug Fixes

* align board appearance in visual exports ([59aa839](https://github.com/AxelWol/Thinoda/commit/59aa839239adb3fa6693e808f103bb52cc339bc0))
* align rotated card interactions and connectors ([e60e1a8](https://github.com/AxelWol/Thinoda/commit/e60e1a8a0c712e8f844ba63b3afc62ad5fe434dd))
* correct board drag previews ([11260ce](https://github.com/AxelWol/Thinoda/commit/11260ce670d0d830300673b73fc59c5b2d7ef36f))
* honor camera image orientation ([4f240ab](https://github.com/AxelWol/Thinoda/commit/4f240ab9843c4642ab01e3890c4e3dc66767f887))
* keep board topic actions clear of cards ([a24e49e](https://github.com/AxelWol/Thinoda/commit/a24e49eb5b99dfc6168e0be2c41d5751ca2dbd2c))
* match visual export page themes to previews ([1825a6e](https://github.com/AxelWol/Thinoda/commit/1825a6e1b0532e444b0864691e60d978ae825eb6))
* preserve board rotations in editable PowerPoint ([9c95fb0](https://github.com/AxelWol/Thinoda/commit/9c95fb001ec466e6a6bb8b56688a899e83dc288f))
* preserve card drafts across editing and window actions ([9d02b70](https://github.com/AxelWol/Thinoda/commit/9d02b705759a0697a231dc7b74267c6e153d96b2))
* preserve literal text when formatting plain notes ([4d44316](https://github.com/AxelWol/Thinoda/commit/4d44316b89467242c4dac0c2bc98712ff5b6fca6))
* preserve Notes content during list formatting ([1038321](https://github.com/AxelWol/Thinoda/commit/10383215cd8ddae71427e77bf914d9fb3d602c6d))
* preserve Notes drafts and formatting ([e59d2d3](https://github.com/AxelWol/Thinoda/commit/e59d2d3d204f4fcc70c773ebba2d075969ef3136))
* preserve raw browser recovery records ([e296710](https://github.com/AxelWol/Thinoda/commit/e2967101b72c5cc4af2f66e7ed1856fc261e2f59))


### Performance Improvements

* avoid repeated resource union hashing ([51e08b2](https://github.com/AxelWol/Thinoda/commit/51e08b22b4123f8739c95eb747c9b8e781fc07c0))
* build template previews on demand ([f03cace](https://github.com/AxelWol/Thinoda/commit/f03cace66b742fe6954b3ab0e546e73078db8793))
* reuse board scenes for thumbnails ([269f2a1](https://github.com/AxelWol/Thinoda/commit/269f2a1586aee4029247099dfce64ae577ac0ba8))
* share immutable ink points with mesh cache ([5ca188c](https://github.com/AxelWol/Thinoda/commit/5ca188c3127e9db93dea42f09ef17f009b15aa4b))


### Documentation

* reconcile cross-browser acceptance evidence ([596f132](https://github.com/AxelWol/Thinoda/commit/596f132a706003059372f52f266e8fa88c986cea))
* record desktop startup comparisons ([8710ec9](https://github.com/AxelWol/Thinoda/commit/8710ec921c8d6d17e2c409141588633c5687a290))
* record PowerPoint editing evidence ([35f584b](https://github.com/AxelWol/Thinoda/commit/35f584b4faeef07d7c9e1bc44e4a4227b3d69a9f))
* record PowerPoint rotated board evidence ([33613d3](https://github.com/AxelWol/Thinoda/commit/33613d32a84ba833cc35181dbd7585157d96b94b))
* refresh accessibility probe timestamps ([f831619](https://github.com/AxelWol/Thinoda/commit/f831619190e4b2718176f39e8b9a1d661b5f1fc2))
* refresh draft handoff timestamp ([a8047c8](https://github.com/AxelWol/Thinoda/commit/a8047c8e1f853322bb351ef92a0f23fe303f4d19))
* refresh editor characterization timestamps ([50eb636](https://github.com/AxelWol/Thinoda/commit/50eb6366b96ed91175171cb7d7341dbb6c6cd6e6))
* refresh history checkpoint timestamps ([ff6c8f1](https://github.com/AxelWol/Thinoda/commit/ff6c8f1017aa7121835162c67d2e403a27e0d960))
* refresh IME checkpoint timestamps ([ca507f5](https://github.com/AxelWol/Thinoda/commit/ca507f5a22cde158c8930b253423168ff8abb475))
* refresh integration checkpoint timestamps ([13e440d](https://github.com/AxelWol/Thinoda/commit/13e440d283036f0405ebf6efc9c24020c280ed1c))
* refresh journey template timestamps ([2b94a6f](https://github.com/AxelWol/Thinoda/commit/2b94a6f89c6c9cf6702f4d4e4bf1555b950b6e86))
* refresh master-plan timestamp ([e3da1bb](https://github.com/AxelWol/Thinoda/commit/e3da1bb37ef566ad5e626e6f9eda6babfff09ed7))
* refresh mixed-board benchmark timestamps ([7761e6b](https://github.com/AxelWol/Thinoda/commit/7761e6b5170aa2c7c1fc0134f6aa9d31b442ef0b))
* refresh Notes and accessibility timestamps ([9c4bacc](https://github.com/AxelWol/Thinoda/commit/9c4bacc9fb2d566b08d90e81dd7964814a36473e))
* refresh notes checkpoint timestamps ([eeacb82](https://github.com/AxelWol/Thinoda/commit/eeacb828954a2d3aa59924813c34a4daceb5538f))
* refresh Notes checkpoint timestamps ([1747563](https://github.com/AxelWol/Thinoda/commit/174756392b0c2e63e1bc037f9f10e466a161d7b7))
* refresh Notes list checkpoint timestamps ([acbde9e](https://github.com/AxelWol/Thinoda/commit/acbde9e81bb21bf439dcd016812dad9675743a33))
* refresh Office evidence stamps ([359480e](https://github.com/AxelWol/Thinoda/commit/359480e4234a373eda85cbf11365dd35858101bf))
* refresh Office evidence timestamps ([26bba85](https://github.com/AxelWol/Thinoda/commit/26bba85f06879868ca6d363096704837400af70d))
* refresh recovery and template timestamps ([03cbac1](https://github.com/AxelWol/Thinoda/commit/03cbac128c6e73229205e0099d0b5b164d7974a8))
* refresh rich-text checkpoint timestamps ([68d7fec](https://github.com/AxelWol/Thinoda/commit/68d7fecc636f4b6ea0bb4da2410fb1638b9f1afc))
* refresh rotated card checkpoint stamps ([b949cb1](https://github.com/AxelWol/Thinoda/commit/b949cb1f0a4ce30bd5507f8bef34dec4c33c15ef))
* refresh rotation checkpoint stamps ([9bbaad5](https://github.com/AxelWol/Thinoda/commit/9bbaad5afd73bae24aaf252ded7cdd2c1e6521fe))
* refresh source-derived timestamps ([1441e35](https://github.com/AxelWol/Thinoda/commit/1441e352b62299435f8d5985e20f7460d13b9dee))
* refresh thumbnail checkpoint stamp ([a5c744c](https://github.com/AxelWol/Thinoda/commit/a5c744c0481b0321738a6b28177ff5ff9d2d515a))
* update production integration checkpoint ([41257aa](https://github.com/AxelWol/Thinoda/commit/41257aadecd5450df487e7264615748b5dd7ed62))
* web startup concept, Freeform status and merged cloud state ([669aae3](https://github.com/AxelWol/Thinoda/commit/669aae38fd6058c2500e845fa624c7e6b408df51))

## [0.21.0](https://github.com/AxelWol/Thinoda/compare/v0.20.1...v0.21.0) (2026-11-01)


### Features

* **fim:** add validated expert node wizard ([17f87a7](https://github.com/AxelWol/Thinoda/commit/17f87a75bbac373d9824f0985d0960bc38bedd99))
* **fim:** deploy validated expert node wizard ([fbe208b](https://github.com/AxelWol/Thinoda/commit/fbe208b8dd622fae83415416a1f6dc97ad7b9dc2))

## [0.20.1](https://github.com/AxelWol/Thinoda/compare/v0.20.0...v0.20.1) (2026-11-01)


### Bug Fixes

* **app:** correct presentation layout and packaging UI regressions ([bf4d4b8](https://github.com/AxelWol/Thinoda/commit/bf4d4b88268e29fe9e194149b5dc8d1b8da58b49))
* **app:** correct presentation layout and packaging UI regressions ([e751c13](https://github.com/AxelWol/Thinoda/commit/e751c1373a694a04d13fdcc17afacc110d63c165))

## [0.20.0](https://github.com/AxelWol/Thinoda/compare/v0.19.1...v0.20.0) (2026-10-31)


### Features

* **fim:** integrate lossless XDF2/XDF3 authoring ([1fc6037](https://github.com/AxelWol/Thinoda/commit/1fc6037ff0570531cd8d35ca733dd61094ddd0fe))

## [0.19.1](https://github.com/AxelWol/Thinoda/compare/v0.19.0...v0.19.1) (2026-10-30)


### Bug Fixes

* **export:** preserve vector text on incomplete Linux font installations ([60002d8](https://github.com/AxelWol/Thinoda/commit/60002d8afbf6aeedd0be1e76c9f8f092b4a12aed))
* **export:** use text fonts for unresolved generic families ([5da54e3](https://github.com/AxelWol/Thinoda/commit/5da54e37252cb0320943ccf1192e98bb24623e83))

## [0.19.0](https://github.com/AxelWol/Thinoda/compare/v0.18.0...v0.19.0) (2026-10-30)


### Features

* **ai:** add opt-in local conversation threads ([fc6e467](https://github.com/AxelWol/Thinoda/commit/fc6e46787d736fde188013471d78f9a8d824d1fc))
* **equations:** export bounded notes equations ([9cf4c03](https://github.com/AxelWol/Thinoda/commit/9cf4c033e90e292c006c04fc008cc198060c2775))
* **presentation:** add live vector authoring workspace ([b448c17](https://github.com/AxelWol/Thinoda/commit/b448c17108c97d2055ff02ab61dd4cab87f9007d))
* **presentation:** resolve live slide scenes and export editable vectors ([cef805c](https://github.com/AxelWol/Thinoda/commit/cef805c2a7e63aa886ad2e60d17252b49c3d2139))
* **tree-table:** edit task columns through shared planning ([57ff344](https://github.com/AxelWol/Thinoda/commit/57ff34459cb4f307e1c95fd0afd1d32431184e6d))
* vector presentations, task Tree Table and local AI history ([2a8afe0](https://github.com/AxelWol/Thinoda/commit/2a8afe0413ae6c2ccc3917ef70da24974c34fe37))
* vector presentations, task Tree Table and local AI history ([2a8afe0](https://github.com/AxelWol/Thinoda/commit/2a8afe0413ae6c2ccc3917ef70da24974c34fe37))


### Bug Fixes

* **inspector:** move task planning into Data ([c731ff9](https://github.com/AxelWol/Thinoda/commit/c731ff9321dbddc6fc262ff141c0bc51bc98c691))
* **presentation:** reserve full thumbnail rail height ([26b5f9c](https://github.com/AxelWol/Thinoda/commit/26b5f9c2c5ea407c9f0703a94c21005fca6c5329))

## [0.18.0](https://github.com/AxelWol/Thinoda/compare/v0.17.0...v0.18.0) (2026-10-29)


### Features

* improve notes fidelity, data inspector, and update notifications ([85337ff](https://github.com/AxelWol/Thinoda/commit/85337ff8976629d41a27448d7b92da63d48ba7ab))
* **io:** preserve supported FreeMind rich-note imports ([a1b8a95](https://github.com/AxelWol/Thinoda/commit/a1b8a954eed7e112a34a73abcebce6358ffbdcc3))
* **notes:** add bounded offline equation editing and preview ([5ead216](https://github.com/AxelWol/Thinoda/commit/5ead216dc8a1b2b8c67a6765a95e59fe50f7069b))
* **notes:** preserve explicit versioned Markdown sources ([a771181](https://github.com/AxelWol/Thinoda/commit/a771181c1e41e5fb29292772798449d4bb6e68e7))
* **notes:** preserve note semantics in Markdown and TextBundle exports ([04098d7](https://github.com/AxelWol/Thinoda/commit/04098d70c026e4af814d82308674843ea74865dc))
* **notes:** preserve supported formatting in Excel exports ([d6d9385](https://github.com/AxelWol/Thinoda/commit/d6d9385f1c5eccff11bd1ae1315d11dcfdde0a26))
* **notes:** preserve supported formatting in FreeMind exports ([3f05240](https://github.com/AxelWol/Thinoda/commit/3f052403d31da449bac22676f1cd957654878cb1))
* **notes:** preserve supported formatting in Word exports ([a432404](https://github.com/AxelWol/Thinoda/commit/a43240467028a9da338cab347c5e51cac68ed634))
* **notes:** require explicit CSV and OPML format-loss consent ([aa43dda](https://github.com/AxelWol/Thinoda/commit/aa43dda3948180c10c0f54b26c43232d40429435))
* **ui:** group inspector data and enlarge editing dialogs ([0152368](https://github.com/AxelWol/Thinoda/commit/0152368caed09ad97fd71012d9d30e42d2bda90f))
* **updates:** check background releases and report safe web upgrades ([e9b7c1e](https://github.com/AxelWol/Thinoda/commit/e9b7c1e4357bfb74365d0c665f7d83bf7813074d))


### Bug Fixes

* **export:** prevent PowerPoint repair and validate Office packages ([7efcc1b](https://github.com/AxelWol/Thinoda/commit/7efcc1b2f344b29cfedaf010199a06465a5d9987))
* **ui:** fit unsaved-work confirmations to their content ([32c4978](https://github.com/AxelWol/Thinoda/commit/32c49782cc819ef93cccfc174d851e760d25db7c))

## [0.17.0](https://github.com/AxelWol/Thinoda/compare/v0.16.0...v0.17.0) (2026-10-28)


### Features

* **notes:** add safe Markdown authoring and opt-in preview ([bfd1ee5](https://github.com/AxelWol/Thinoda/commit/bfd1ee5d764dac8340f366703481dba0fc071335))
* **notes:** copy bounded Markdown projections as plain text ([160bade](https://github.com/AxelWol/Thinoda/commit/160bade7abb27cf38d015f67cadeab99883e6ad2))
* **notes:** copy bounded Markdown projections as plain text ([#94](https://github.com/AxelWol/Thinoda/issues/94)) ([52e842a](https://github.com/AxelWol/Thinoda/commit/52e842abe0c9c47b1ac8e69b412706a7ffdddec4))
* **notes:** make list formatting reversible and selection-aware ([c124681](https://github.com/AxelWol/Thinoda/commit/c124681070c1cd215b87c53b3843e7ebf19bfd98))
* **notes:** make list formatting reversible and selection-aware ([#93](https://github.com/AxelWol/Thinoda/issues/93)) ([0b3ed1b](https://github.com/AxelWol/Thinoda/commit/0b3ed1b0164747b0f7d9ed9b021c7a1f24d3c061))
* **search:** index visible Markdown note text ([#95](https://github.com/AxelWol/Thinoda/issues/95)) ([b855e3c](https://github.com/AxelWol/Thinoda/commit/b855e3ce9c6692276463a64d9f540772853e88d3))


### Bug Fixes

* **ci:** update release manifests and lockfiles atomically ([0eab22f](https://github.com/AxelWol/Thinoda/commit/0eab22fcc513adbbd70c9d286c265126943cb048))
* **notes:** distinguish formatting actions and make emphasis reversible ([37860f7](https://github.com/AxelWol/Thinoda/commit/37860f7616159eea41abe4cd0d2ed3f19fa14939))
* restore locked releases and add safe Markdown notes tools ([#91](https://github.com/AxelWol/Thinoda/issues/91)) ([e340ee3](https://github.com/AxelWol/Thinoda/commit/e340ee3c17bf538518e93f19ec0efc40ef169dd8))

## [0.16.0](https://github.com/AxelWol/Thinoda/compare/v0.15.0...v0.16.0) (2026-10-27)


### Features

* add portable local image authoring and rendering ([#87](https://github.com/AxelWol/Thinoda/issues/87)) ([ffd2217](https://github.com/AxelWol/Thinoda/commit/ffd2217757bfd587cbf35ca3b975c560c7a7969c))
* extend portable resources and presentation exports ([#90](https://github.com/AxelWol/Thinoda/issues/90)) ([e909385](https://github.com/AxelWol/Thinoda/commit/e909385b83c616e8a236907eb802eb1c64346407))
* portable attachments and image drag/drop ([#88](https://github.com/AxelWol/Thinoda/issues/88)) ([1fb939e](https://github.com/AxelWol/Thinoda/commit/1fb939e12ecaa417a6e6506a3ac030ec4076269e))

## [0.15.0](https://github.com/AxelWol/Thinoda/compare/v0.14.0...v0.15.0) (2026-10-27)


### Features

* add live Pitch transitions and topic builds ([0e392ca](https://github.com/AxelWol/Thinoda/commit/0e392ca1654a1275207b187821037e4ede31af0e))
* **core:** add bounded portable resource storage foundation ([aa4acde](https://github.com/AxelWol/Thinoda/commit/aa4acde0c61d76ebcd2d77117e0ef33f39535fbb))
* shared dialogs, calendar inputs, live Pitch and native AI providers ([#85](https://github.com/AxelWol/Thinoda/issues/85)) ([cbbcf6f](https://github.com/AxelWol/Thinoda/commit/cbbcf6f4a981a4415e43fafd569d1c8b4ce1afeb))
* unify dialogs, add date pickers and native AI provider selection ([09fe25d](https://github.com/AxelWol/Thinoda/commit/09fe25d2c1abac120cccd1af076e95b9399ce0bc))


### Documentation

* record verified v0.14.0 release and deployment ([a19c3d1](https://github.com/AxelWol/Thinoda/commit/a19c3d128947ca7634d25641f403bd0d1e50ddf5))

## [0.14.0](https://github.com/AxelWol/Thinoda/compare/v0.13.0...v0.14.0) (2026-10-26)


### Features

* flat AI settings, embedding discovery, compact ribbon by default (UR1, UR2, UR5) ([#82](https://github.com/AxelWol/Thinoda/issues/82)) ([c84e4d9](https://github.com/AxelWol/Thinoda/commit/c84e4d9a1bb924fe35c3597eb72c6023a1a9f6eb))
* topic numbering, Material Symbols icons and AI reply language ([#81](https://github.com/AxelWol/Thinoda/issues/81)) ([fa9b48b](https://github.com/AxelWol/Thinoda/commit/fa9b48b53965cc32e817bf6c8ce8f445187a037c))

## [0.13.0](https://github.com/AxelWol/Thinoda/compare/v0.12.1...v0.13.0) (2026-10-26)


### Features

* add faceted topic navigation and all-notes review ([2b93169](https://github.com/AxelWol/Thinoda/commit/2b93169a60ecee31d37af88c271dd90acbec512c))
* derive nested checklist progress and subtree completion ([8dc76be](https://github.com/AxelWol/Thinoda/commit/8dc76bed57db444e57342702616f5c6af1c2b125))
* improve topic navigation and nested checklist progress ([bc1cc4d](https://github.com/AxelWol/Thinoda/commit/bc1cc4da344c42d9fed9b858d2527ed00c90c077))

## [0.12.1](https://github.com/AxelWol/Thinoda/compare/v0.12.0...v0.12.1) (2026-10-25)


### Bug Fixes

* make native release Pitch acceptance keyboard-driven ([538dc0c](https://github.com/AxelWol/Thinoda/commit/538dc0c7a8b7f4ddea05382176868343cf9d580b))
* stabilize native release Pitch acceptance ([#76](https://github.com/AxelWol/Thinoda/issues/76)) ([c5033f5](https://github.com/AxelWol/Thinoda/commit/c5033f526b9b519c9cde3e4c1606e8bb7ca8874c))

## [0.12.0](https://github.com/AxelWol/Thinoda/compare/v0.11.0...v0.12.0) (2026-10-25)


### Features

* **ai:** add bounded cancellable embeddings transport ([f086366](https://github.com/AxelWol/Thinoda/commit/f0863664ae1628214883b61d733e2d2f335e719d))
* **ai:** add editable saved prompt library ([9640144](https://github.com/AxelWol/Thinoda/commit/964014472ac672036cd5a07477187664f5f3e57f))
* **ai:** add explicit semantic search and cluster previews ([6135a41](https://github.com/AxelWol/Thinoda/commit/6135a41142144e4b71f73a659c55ff35721985f0))
* **ai:** add reviewable guided map transformations ([86b01ba](https://github.com/AxelWol/Thinoda/commit/86b01ba9095bbd8998183e48e9a26060638a81da))
* **ai:** add reviewable Pitch outline suggestions ([7570171](https://github.com/AxelWol/Thinoda/commit/757017177a2515825428c33751b529bb70185fbe))
* **ai:** add scoped session chat and response modes ([20fb3ac](https://github.com/AxelWol/Thinoda/commit/20fb3ac5a4df47b5cc2f479425d2e7fafb5cc29c))
* **ai:** preview and cancel streaming map requests ([dd6b2ce](https://github.com/AxelWol/Thinoda/commit/dd6b2ced84e529e8780adb14333b3d1d1854aa9a))
* **ai:** require review before applying generated results ([ce041ce](https://github.com/AxelWol/Thinoda/commit/ce041ce5b0abff1d3db93c82ed759e4d2deb29ba))
* **app:** add staged Pitch editing and read-only presentation playback ([4328032](https://github.com/AxelWol/Thinoda/commit/4328032e248ff64e48f746cd283365d15f051bfc))
* **app:** add undoable Zone editor and canvas gestures ([e5ba0fd](https://github.com/AxelWol/Thinoda/commit/e5ba0fd67ffafabb0bffff41bf4f1ab85a4282fe))
* **canvas:** expose visible topic-group framing for Zones ([a049a6c](https://github.com/AxelWol/Thinoda/commit/a049a6ca7f593677e5812303630bdcbdfe273bb4))
* **core:** add persisted Zones and presentation model ([0e68707](https://github.com/AxelWol/Thinoda/commit/0e687075f5bdec0afd8bcf0789b880259a62fa5d))
* **core:** integrate Zones and presentation state ([491f5f0](https://github.com/AxelWol/Thinoda/commit/491f5f0d6be5107a125c2ccfb076845f6d93c919))
* **io:** render saved presentation slides and exports ([c35ce81](https://github.com/AxelWol/Thinoda/commit/c35ce81007c1bfdc3f640843b150fde5368cc4ba))


### Bug Fixes

* **ai:** adapt embeddings cleanup to named wasm timeout ([792a5a9](https://github.com/AxelWol/Thinoda/commit/792a5a970534308e6a15a8bdfab1d62e1f5897e7))
* **app:** retain planning drafts when document windows return home ([432c789](https://github.com/AxelWol/Thinoda/commit/432c7894829984bb7cb338c4603ac97d5b91ce37))
* refresh notices for streaming AI dependencies ([feadef2](https://github.com/AxelWol/Thinoda/commit/feadef2047b6ebf32da7a64db1a78e31fa5c0428))
* **ui:** keep floating map tools below feature windows ([a808f7a](https://github.com/AxelWol/Thinoda/commit/a808f7aeaffd02e3b54344067a357f5f1bdaa09e))


### Documentation

* record real browser feature acceptance ([3680427](https://github.com/AxelWol/Thinoda/commit/36804273058dd31c10f8fcbea53116702c3f5e89))
* record release integration authorization and remaining gates ([33ab6a0](https://github.com/AxelWol/Thinoda/commit/33ab6a07a2621970d839d1ae99308cb4fe83de44))

## [0.11.0](https://github.com/AxelWol/Thinoda/compare/v0.10.1...v0.11.0) (2026-10-25)


### Features

* add optional compact ribbon density ([421fb79](https://github.com/AxelWol/Thinoda/commit/421fb79566390ea76c78c045b0d8e14d947b89b9))
* add persistent ribbon pinning and unclipped document capsules ([0c9c1e2](https://github.com/AxelWol/Thinoda/commit/0c9c1e2d15ba1382e9aee4775ee7dbc75cde8b68))
* release ribbon redesign, compact mode and integrated map tabs ([148dfcd](https://github.com/AxelWol/Thinoda/commit/148dfcd4e7eace2de5954308a5f04d23e423e007))


### Bug Fixes

* keep sheet tabs clear of scroll controls on narrow windows ([78541a0](https://github.com/AxelWol/Thinoda/commit/78541a0b22041f177ceaffffe1f27136adfe1b3c))

## [0.10.1](https://github.com/AxelWol/Thinoda/compare/v0.10.0...v0.10.1) (2026-10-24)


### Bug Fixes

* bind close-save continuation to document identity ([2433751](https://github.com/AxelWol/Thinoda/commit/24337517c67370fa567351e7a9f544e84c6f3fa8))
* bind lossy export consent to its source document ([aa3b927](https://github.com/AxelWol/Thinoda/commit/aa3b927e2c6cd081236d3362731c13840bbc33a4))
* bind sheet rename decisions to their draft owner ([6074dca](https://github.com/AxelWol/Thinoda/commit/6074dcad53809089f7e4b5ebe03494eb116ac3b8))
* discard stale inspector numeric drafts ([6b9f13e](https://github.com/AxelWol/Thinoda/commit/6b9f13e309d8b4b2b5e46bcdfcba107add560ef0))
* explicitly release native recovery locks ([6cce6cb](https://github.com/AxelWol/Thinoda/commit/6cce6cb2ad3e102d08ca5777118cbc8057e2fff9))
* guard theme and quick style library touch actions ([738ef13](https://github.com/AxelWol/Thinoda/commit/738ef13c398d6746e45fc6eaff7e32039cadd7f5))
* persist recovery handoffs before deleting original snapshots ([496df0f](https://github.com/AxelWol/Thinoda/commit/496df0f5b413902fc56c7f7699a55113e7281879))
* preserve conflict checks through save path aliases ([586112c](https://github.com/AxelWol/Thinoda/commit/586112ca6812198568fffe73e082dabb8a728284))
* preserve label drafts through rejected touch actions ([e233bbf](https://github.com/AxelWol/Thinoda/commit/e233bbf918ef232546569e09bba9affc358b979d))
* preserve recovery ownership across suspension ([093ba19](https://github.com/AxelWol/Thinoda/commit/093ba191e595e7027c4aa949589aa9dadc9ca10a))
* preserve recovery sessions after rejected or failed actions ([c958c57](https://github.com/AxelWol/Thinoda/commit/c958c579e16dd2ac6e72a83567739c720fa265cf))
* preserve screenshot drafts across interrupted gestures ([7d5a96b](https://github.com/AxelWol/Thinoda/commit/7d5a96be7c18e52bd967433d277e9220e35c5715))
* reject canceled touch confirmation choices ([5dd542a](https://github.com/AxelWol/Thinoda/commit/5dd542a276f51352921e955896a0cd9bd2aecd76))
* reject canceled touch print preview decisions ([186634d](https://github.com/AxelWol/Thinoda/commit/186634dc1511146fa4510d6232c9f2d2b84cdcf5))
* require verified identity or fresh overwrite consent ([2c24824](https://github.com/AxelWol/Thinoda/commit/2c248243f5f428802b71960c8ffd2ffcae820828))
* restore theme drafts across canceled pointer gestures ([43a243e](https://github.com/AxelWol/Thinoda/commit/43a243e303bd844f7a1379a26de049ee803dc9d4))
* roll back interrupted print page setup gestures ([fee4171](https://github.com/AxelWol/Thinoda/commit/fee4171dc369bfb76d7862b3cb410f5bd1763a67))
* **touch:** defer numeric inspector drags ([a936b8a](https://github.com/AxelWol/Thinoda/commit/a936b8a8e1a719a2e519143b83c5e725d8d9d8b9))
* **touch:** discard canceled slider drags ([37a2236](https://github.com/AxelWol/Thinoda/commit/37a2236e8dccd428f4966887756ddfd6a78862d4))
* **touch:** guard custom theme editor actions ([35acdeb](https://github.com/AxelWol/Thinoda/commit/35acdeb200816bc42d31fb3071180ab380c15787))
* **touch:** guard map inspector theme commits ([0116202](https://github.com/AxelWol/Thinoda/commit/01162027f9959e50da9e5e6c30636bc474da12b7))
* **touch:** guard style inspector releases ([5ec673e](https://github.com/AxelWol/Thinoda/commit/5ec673e08f6578c634277629e77e6672391258b7))
* verify release ancestry and pin packaged source commits ([f85951d](https://github.com/AxelWol/Thinoda/commit/f85951dd77f55fae0dcbc6f769dae6bbd11ae270))
* **web:** preserve browser zoom accessibility ([0e1d403](https://github.com/AxelWol/Thinoda/commit/0e1d4032b5de4590cd260d1c6a7c43806b0cdbd2))


### Documentation

* consolidate security and stability sprint ([fdeb1a6](https://github.com/AxelWol/Thinoda/commit/fdeb1a6d8683f91d55d6dff1b58cd50deacbe4f0))
* record candidate acceptance evidence and access blockers ([a228e05](https://github.com/AxelWol/Thinoda/commit/a228e0534bcfa79d9d82ff44c4dc08df8c0c3f51))

## [0.10.0](https://github.com/AxelWol/Thinoda/compare/v0.9.0...v0.10.0) (2026-10-23)


### Features

* **ui:** add scrollable document tabs ([db428ae](https://github.com/AxelWol/Thinoda/commit/db428ae85c7b598e12c944cd3cce19da4b628616))


### Bug Fixes

* **a11y:** preserve keyboard focus on color swatches ([13a529f](https://github.com/AxelWol/Thinoda/commit/13a529ff1c732dbd534b315d979c4701cdf40fa8))
* **a11y:** show focus on Settings tabs and switches ([b8c97d4](https://github.com/AxelWol/Thinoda/commit/b8c97d4c3e88d7cd5f29a3de2cf5af7d0f1cbfce))
* **canvas:** support safe touch pan and simultaneous pinch ([d6e7b21](https://github.com/AxelWol/Thinoda/commit/d6e7b21c492dae81c52bf17d37c4c14679a82d49))
* **editing:** protect label drafts from IME candidate keys ([ce31e4b](https://github.com/AxelWol/Thinoda/commit/ce31e4b38cce5f5fe97fc5dace47469ef1be3101))
* **editing:** protect sheet rename input and keyboard navigation ([97e280e](https://github.com/AxelWol/Thinoda/commit/97e280edf92dbf41b70840eacd3743a5f8b18cf4))
* **gestures:** guard preview pickers against rejected touch activation ([e81af6f](https://github.com/AxelWol/Thinoda/commit/e81af6f966995fe34a3af412ff9c1b67acd38d21))
* **gestures:** guard Symbols inspector edits on rejected releases ([2112961](https://github.com/AxelWol/Thinoda/commit/211296110f4c325fb3b6431e1dd14d2bce23cae0))
* **gestures:** prevent Outline and delayed release click-through ([afa8517](https://github.com/AxelWol/Thinoda/commit/afa85170590456a6875c933db4288c529cbcd313))
* **gestures:** protect Settings choices from rejected touch releases ([f16cd91](https://github.com/AxelWol/Thinoda/commit/f16cd91b97c1d765dadb8afeb7f78d2af29c8afa))
* **gestures:** protect sheet controls from rejected touch releases ([5c6d252](https://github.com/AxelWol/Thinoda/commit/5c6d25234cf1b7dfb5ba67fa136573a5906cb5e5))
* **gestures:** suppress context menus during multitouch holds ([7c1cfc2](https://github.com/AxelWol/Thinoda/commit/7c1cfc21538755f329e53e78ae12ee585b25fb48))
* **navigation:** add clipped sheet scrolling controls ([7c0ee62](https://github.com/AxelWol/Thinoda/commit/7c0ee6249e04bf59807266d637ad68003f486f0d))


### Documentation

* record verified six-target 0.9.0 publication ([4ec6618](https://github.com/AxelWol/Thinoda/commit/4ec661842310f74628c0f6822e7a31133dc5bb9d))

## [0.9.0](https://github.com/AxelWol/Thinoda/compare/v0.8.0...v0.9.0) (2026-10-23)


### Features

* reliable editing, installable PWA and six-target releases ([ac3442b](https://github.com/AxelWol/Thinoda/commit/ac3442b9b2fa4d8f36718064a1260ceab8e10e65))

## [0.8.0](https://github.com/AxelWol/Thinoda/compare/v0.7.0...v0.8.0) (2026-10-22)


### Features

* **canvas:** add opt-in visual alignment guides ([b4eb525](https://github.com/AxelWol/Thinoda/commit/b4eb52525a00873e5d6704fbd370b922801d0be6))
* **editor:** add preferred native CJK fallback font ([a8bcbff](https://github.com/AxelWol/Thinoda/commit/a8bcbff406f858dc583186665240eadb3091f830))
* **editor:** CJK fallback, symbol menu safety and alignment guides ([#64](https://github.com/AxelWol/Thinoda/issues/64)) ([cfb3b03](https://github.com/AxelWol/Thinoda/commit/cfb3b03e3897da51148e69b732d5a7b39965f30e))


### Bug Fixes

* **menus:** derive shortcut hints from shared command bindings ([4b792f7](https://github.com/AxelWol/Thinoda/commit/4b792f700e543897fdd52acd63883fc5b24b990e))
* **shortcuts:** derive contextual hints and aliases from dispatch ([8c2dfd2](https://github.com/AxelWol/Thinoda/commit/8c2dfd2e4c2f1a8da7b5cda3f3f781dd8816019d))
* **shortcuts:** omit intercepted bindings from command hints ([66785fb](https://github.com/AxelWol/Thinoda/commit/66785fb9054526f5b53687bc09af1d0c4e10b67c))
* **shortcuts:** scope live hints to Map and Outline ([813d51f](https://github.com/AxelWol/Thinoda/commit/813d51f5871496964e1c7d3c53906b0c2aca37c0))
* **shortcuts:** share global bindings with command catalogs ([d207987](https://github.com/AxelWol/Thinoda/commit/d20798700aaa4287a3812fa11dc059c92fd19419))
* **ui:** enable native mixed-script font fallback ([7d45d41](https://github.com/AxelWol/Thinoda/commit/7d45d41b98346f5cb9a842640fd0e4d4fb436788))
* **ui:** improve search, Outline and inspector keyboard safety ([#62](https://github.com/AxelWol/Thinoda/issues/62)) ([f909c21](https://github.com/AxelWol/Thinoda/commit/f909c2191f7e03007372401d70708b7c1c9c8cdb))
* **ui:** keep nested symbol color menus usable ([df8971f](https://github.com/AxelWol/Thinoda/commit/df8971f7998e9d7c6df0b8c37e3ba0cb7e3553a6))
* **ui:** make Zen Escape reliable and expand search controls ([196e86d](https://github.com/AxelWol/Thinoda/commit/196e86dfcf3b7ecb2300f23f453df06a860605e3))
* **ui:** reveal inspector keyboard focus within its scroll region ([f5cdde0](https://github.com/AxelWol/Thinoda/commit/f5cdde0ef77bca9699fda8798e14e2e606361345))
* **ui:** scope Outline keyboard edits to topic focus ([e1bcc27](https://github.com/AxelWol/Thinoda/commit/e1bcc271e5122d166923eb8d1c79d68cf331385d))
* **ui:** unify shortcuts and improve Zen and search ([#65](https://github.com/AxelWol/Thinoda/issues/65)) ([679c85a](https://github.com/AxelWol/Thinoda/commit/679c85ad902de22431f8c0f7cd5beee6ca0919f3))


### Documentation

* confirm 0.7.0 assets and download checksums ([a215a44](https://github.com/AxelWol/Thinoda/commit/a215a44b07d435090cf63e70d6354607a97838f5))
* track 0.7.0 publication and post-release UX work ([f2bf5f6](https://github.com/AxelWol/Thinoda/commit/f2bf5f63b1e94206838fdc52201a4c153b4f323d))

## [0.7.0](https://github.com/AxelWol/Thinoda/compare/v0.6.0...v0.7.0) (2026-10-21)


### Features

* improve responsive editing and harden macOS release packaging ([6e2fcfa](https://github.com/AxelWol/Thinoda/commit/6e2fcfa9746e4a5155ad49f7230c579c77f7fe51))

## [0.6.0](https://github.com/AxelWol/Thinoda/compare/v0.5.4...v0.6.0) (2026-10-21)


### Features

* **ui:** remember sidebar family and formatting tab across restarts ([43f89a0](https://github.com/AxelWol/Thinoda/commit/43f89a062795160a58ed77427ea4c9807e29239f))


### Bug Fixes

* **app:** commit pending titles before save and close checks ([18266ca](https://github.com/AxelWol/Thinoda/commit/18266ca710df34524ac213e7f45aaf2acd2cdfa0))
* **app:** resume Save All after conflict and consent decisions ([a4d1e06](https://github.com/AxelWol/Thinoda/commit/a4d1e067cecfc2152cb6d097cca16721a8bb1661))
* **ui:** align file actions with the active document context ([3446ec5](https://github.com/AxelWol/Thinoda/commit/3446ec5e8d31aad912588a5a6cf43074101d2e07))
* **ui:** bound command palette and isolate its input ([87133a8](https://github.com/AxelWol/Thinoda/commit/87133a8a1d4317d1484f8ad7a32e0eba0d757123))
* **ui:** bound main-menu popups and reveal keyboard focus ([4b5da84](https://github.com/AxelWol/Thinoda/commit/4b5da84c2ef632a23ce3e95f99201d8da0f25921))
* **ui:** bound toolbar popups to the available viewport ([d4d532e](https://github.com/AxelWol/Thinoda/commit/d4d532ec447f852f9f35f9fa07befe7c33054ca7))
* **ui:** constrain context menus to the available viewport ([2716dc5](https://github.com/AxelWol/Thinoda/commit/2716dc5816ccb3af7ae7e54f7e29393c1d261d9a))
* **ui:** group main menu actions and preserve selection on dismissal ([8892499](https://github.com/AxelWol/Thinoda/commit/8892499df33d48f3fdb70693993f8af2c44fb54d))
* **ui:** keep Map inspector content aligned during resizing ([47238a6](https://github.com/AxelWol/Thinoda/commit/47238a612a4977207f80c8e7db7a75b2f1ab432a))
* **ui:** keep sheet navigation and bottom controls within the window ([1380111](https://github.com/AxelWol/Thinoda/commit/1380111a4fc04aacb0efcd4014ffeca36a6f3893))
* **ui:** keep shortcut reference reachable in short windows ([c349568](https://github.com/AxelWol/Thinoda/commit/c349568c45ed26974742e78e5b5631257041ff8c))
* **ui:** keep the Map insertion toolbox out of Outline view ([a549eb6](https://github.com/AxelWol/Thinoda/commit/a549eb62eba56ae381e88ee09a0f5f95dee11af3))
* **ui:** unify Notes and Hyperlink command availability ([4055773](https://github.com/AxelWol/Thinoda/commit/4055773131339d78a37e36dca32622b8dd663293))
* **ui:** verify startup safety and responsive sidebar lifecycle ([aecc6e3](https://github.com/AxelWol/Thinoda/commit/aecc6e3df6b58e8a1e8e8faafe0fbeb72beb8f51))


### Documentation

* record prioritized cross-platform UX roadmap ([f239ec7](https://github.com/AxelWol/Thinoda/commit/f239ec78a7c8cf9de9687e303cde099c6a0a5002))

## [0.5.4](https://github.com/AxelWol/Thinoda/compare/v0.5.3...v0.5.4) (2026-10-20)


### Bug Fixes

* contain exported node text and preserve PDF vectors ([#50](https://github.com/AxelWol/Thinoda/issues/50)) ([#52](https://github.com/AxelWol/Thinoda/issues/52)) ([24234ea](https://github.com/AxelWol/Thinoda/commit/24234eac89984fb99eced27bf3f1d4bb874f4efd))
* preserve topic size when dragging across hierarchy levels ([#54](https://github.com/AxelWol/Thinoda/issues/54)) ([3ca57a5](https://github.com/AxelWol/Thinoda/commit/3ca57a56b3290b4ec87c748978aef0504d83bcec)), closes [#47](https://github.com/AxelWol/Thinoda/issues/47)
* resolve export fonts on partial-font systems ([#50](https://github.com/AxelWol/Thinoda/issues/50)) ([#55](https://github.com/AxelWol/Thinoda/issues/55)) ([c91fc18](https://github.com/AxelWol/Thinoda/commit/c91fc184f1fb72a3d71a83609c3b572f3ffadab1))
* **web:** show hover pointers on clickable controls ([#48](https://github.com/AxelWol/Thinoda/issues/48)) ([b702b3f](https://github.com/AxelWol/Thinoda/commit/b702b3fb35bf1f9b5284863a9d92d465a62ece1a))
* **web:** show hover pointers on clickable controls ([#48](https://github.com/AxelWol/Thinoda/issues/48)) ([#51](https://github.com/AxelWol/Thinoda/issues/51)) ([5d3740e](https://github.com/AxelWol/Thinoda/commit/5d3740ed8f7b9cc4d2b6e4815c3ed4cba1c91570))

## [0.5.3](https://github.com/AxelWol/Thinoda/compare/v0.5.2...v0.5.3) (2026-10-19)


### Documentation

* add code signing policy ([cb5b5f0](https://github.com/AxelWol/Thinoda/commit/cb5b5f0ea6d8d86f6074f037348d861826487307))

## [0.5.2](https://github.com/AxelWol/Thinoda/compare/v0.5.1...v0.5.2) (2026-10-19)


### Documentation

* add privacy policy ([a0889c8](https://github.com/AxelWol/Thinoda/commit/a0889c8ec9348482a9172b0a518feb33643283a7))

## [0.5.1](https://github.com/AxelWol/Thinoda/compare/v0.5.0...v0.5.1) (2026-10-19)


### Bug Fixes

* **web:** add Linux GPU blocklist tip to startup troubleshooting ([e6919f3](https://github.com/AxelWol/Thinoda/commit/e6919f3fd6ab59232736383d5de6517bdac2505c))
* **web:** show WebGL troubleshooting steps when the renderer cannot start ([9740a98](https://github.com/AxelWol/Thinoda/commit/9740a9882005d564f236d972e2ec1ea7ebdb2b93))
* **web:** show WebGL troubleshooting steps when the renderer cannot start ([fdc3778](https://github.com/AxelWol/Thinoda/commit/fdc3778720871b1bd09ed4f96b908c3162a67a07))

## [0.5.0](https://github.com/AxelWol/Thinoda/compare/v0.4.0...v0.5.0) (2026-10-19)


### Features

* **web:** static WebAssembly web app on GitHub Pages ([6039784](https://github.com/AxelWol/Thinoda/commit/60397842e3c5584ccd154505a511b2e325960775))
* **web:** static WebAssembly web app published on GitLab Pages ([e806fc3](https://github.com/AxelWol/Thinoda/commit/e806fc31b010a7294b0470da14fda7be7872b1c6))


### Documentation

* refresh Markdown timestamps ([9c175f4](https://github.com/AxelWol/Thinoda/commit/9c175f424e640794d933ba67b7cbe909990e2bca))
* refresh Markdown timestamps ([bd57bed](https://github.com/AxelWol/Thinoda/commit/bd57bedf48aaa07f59c69df51c72efa948965cc6))

## [0.4.0](https://github.com/AxelWol/Thinoda/compare/v0.3.1...v0.4.0) (2026-10-18)


### Features

* add per-symbol colors and contrast guidance ([b6523a1](https://github.com/AxelWol/Thinoda/commit/b6523a117112a0d498aa3ec6185bb72a79d653bc))
* add symbol colors, targeted removal and contrast guidance ([7d89aa1](https://github.com/AxelWol/Thinoda/commit/7d89aa1bb0ff24b360ed347ffe346ac1228f9197))
* **app:** splash translations, ready timing log and single-file spinner ([7b076f8](https://github.com/AxelWol/Thinoda/commit/7b076f8761915c494b352d47eeb69dc2d1da1def))
* **app:** startup splash screen while launch state loads ([35d9682](https://github.com/AxelWol/Thinoda/commit/35d9682ec9798fccb37bc7a9d3bd565a6e6c74d7))
* **app:** startup splash screen while launch state loads ([56a0a47](https://github.com/AxelWol/Thinoda/commit/56a0a476a209e6b60726586f0aad7c5770a47f6e))
* create maps by double-clicking template cards ([ec98d5c](https://github.com/AxelWol/Thinoda/commit/ec98d5ca616b30eda6eebfe6f695d1f82fec5ff7))
* create maps by double-clicking template cards ([7fd023e](https://github.com/AxelWol/Thinoda/commit/7fd023eb74e03daa821c4aa9201f222b6c4fdcc4))
* **docs:** automate source-history Markdown timestamps ([babcc0e](https://github.com/AxelWol/Thinoda/commit/babcc0ec2541c20ea3bf4f9bde42d1042064071c))
* **docs:** maintain automatic source-history Markdown timestamps ([370143a](https://github.com/AxelWol/Thinoda/commit/370143a548383d343ba01a0a1e930a39f48c5920))
* embed offline legal documents in About ([03ba24c](https://github.com/AxelWol/Thinoda/commit/03ba24c60ae9daf019d383dfeccd834d1e3f18f0))
* expand application and installer localization ([7551b7d](https://github.com/AxelWol/Thinoda/commit/7551b7d45e7b5382c246495fc8f08b315716208a))
* expand UI and installer localization to ten locales ([4b68d3b](https://github.com/AxelWol/Thinoda/commit/4b68d3be5e98bbaad6ff7fa7daa411b6d4e003e3))
* format offline legal Markdown with 1.5x line height ([972516e](https://github.com/AxelWol/Thinoda/commit/972516e7eb24a225460e0da27606749c27d5f0b5))
* **io:** add guarded native MindManager map conversion ([41b300f](https://github.com/AxelWol/Thinoda/commit/41b300fdf64231d7cb6cc135fb1f8403bc4f32a2))
* **print:** render pages in Windows system print preview ([256a26a](https://github.com/AxelWol/Thinoda/commit/256a26a429144f6c076eb2c4feec37db81846413))
* **print:** support Windows native system preview ([b55821e](https://github.com/AxelWol/Thinoda/commit/b55821ee6e7122ad414d81f3a28bebd466413fd8))
* render legal Markdown with readable line spacing ([02ba1fc](https://github.com/AxelWol/Thinoda/commit/02ba1fcc93200cfb2a117885223dcf44712d012e))
* show complete legal documents offline in About ([e6b0df7](https://github.com/AxelWol/Thinoda/commit/e6b0df7e6d42de71d4724546d747dacfd004266d))
* store AI API keys securely ([42bfe50](https://github.com/AxelWol/Thinoda/commit/42bfe50a0916e71a4be6c00c0a643360a9d00231))


### Bug Fixes

* detect Brazilian locales with explicit script subtags ([ebb95ec](https://github.com/AxelWol/Thinoda/commit/ebb95ecdcd44c348bbdfe52fc0b5e9aafd637f80))
* expose formatted legal links to assistive technology ([a90b74e](https://github.com/AxelWol/Thinoda/commit/a90b74e7ddc8464f049003e969943344ec84037f))
* **print:** use standard C++20 coroutine support ([cafa6ec](https://github.com/AxelWol/Thinoda/commit/cafa6ec6ce1f7211124aeb42ab87399c09a990de))
* report unsupported legal document links ([83089e2](https://github.com/AxelWol/Thinoda/commit/83089e21c6156688ff5f108c9ddc6eb1d506207a))


### Documentation

* include Polish in localization backlog ([a110bb6](https://github.com/AxelWol/Thinoda/commit/a110bb6c7e4d5bb39bfe0db1c1d74574b2236872))
* **print:** group remaining native preview work with printing ([e8938be](https://github.com/AxelWol/Thinoda/commit/e8938be1fe08a5e8393be76454fae852e92e2f7a))
* **print:** record production system preview checks ([d324356](https://github.com/AxelWol/Thinoda/commit/d3243568171d18c4ea798378b3463718745d063b))
* **print:** separate completed entry from concurrent backlog additions ([eae180c](https://github.com/AxelWol/Thinoda/commit/eae180c0fa8c52a56ba25d16accfc997c412936a))
* refresh legal viewer source timestamps ([6398b52](https://github.com/AxelWol/Thinoda/commit/6398b5210dd503499c8c5d9c5e6a36e74a717900))
* refresh merged backlog source timestamp ([59fb8bb](https://github.com/AxelWol/Thinoda/commit/59fb8bb3f665ac8896b9f8be267781cd235705de))
* stamp BACKLOG.md ([844531d](https://github.com/AxelWol/Thinoda/commit/844531de32411fc038c785d7c8500f48eedff666))
* stamp BACKLOG.md after merging main ([926f39c](https://github.com/AxelWol/Thinoda/commit/926f39c2a728e57260f02e9e591a7474ce4c3e32))

## [0.3.1](https://github.com/AxelWol/Thinoda/compare/v0.3.0...v0.3.1) (2026-10-18)


### Bug Fixes

* label German installer shortcut and maintenance controls ([557db7f](https://github.com/AxelWol/Thinoda/commit/557db7fd7c8d28ce2ec99689b11997eea7181117))

## [0.3.0](https://github.com/AxelWol/Thinoda/compare/v0.2.1...v0.3.0) (2026-10-18)


### Features

* use native printer dialogs and driver settings ([47a3e2b](https://github.com/AxelWol/Thinoda/commit/47a3e2b172f41841677fd73d691bd9444c900d4a))

## [0.2.1](https://github.com/AxelWol/Thinoda/compare/v0.2.0...v0.2.1) (2026-10-18)


### Bug Fixes

* correct macOS package verification and pause WinGet publishing ([fa3a5c4](https://github.com/AxelWol/Thinoda/commit/fa3a5c48e2fdb7b3eb85be7667e986319dff8095))

## [0.2.0](https://github.com/AxelWol/Thinoda/compare/v0.1.3...v0.2.0) (2026-10-18)


### Features

* print the current map with preview and page settings ([dd972ba](https://github.com/AxelWol/Thinoda/commit/dd972bad93623b2d4d0db891e6cf3f0dc23b2047))

## [0.1.3](https://github.com/AxelWol/Thinoda/compare/v0.1.2...v0.1.3) (2026-10-17)


### Bug Fixes

* sign macOS bundles and verify release installers ([9a0b0ea](https://github.com/AxelWol/Thinoda/commit/9a0b0ea060874ad49737144cf53134de8f7cae24))
* sign macOS bundles and verify release installers ([74783fb](https://github.com/AxelWol/Thinoda/commit/74783fb17335c6c59f2a919cf5f8338a4ce1d733))

## [0.1.2](https://github.com/AxelWol/Thinoda/compare/v0.1.1...v0.1.2) (2026-10-17)


### Bug Fixes

* **about:** open contact email and project links ([c3fd177](https://github.com/AxelWol/Thinoda/commit/c3fd177c440c2822744a38c663e79809ca44e4a5))
* **about:** open contact email and project links from the About dialog ([10392be](https://github.com/AxelWol/Thinoda/commit/10392beacacaa7c32794783f1fbc523dfda110fe))

## [0.1.1](https://github.com/AxelWol/Thinoda/compare/v0.1.0...v0.1.1) (2026-10-17)


### Bug Fixes

* **linux:** declare all runtime libraries in the .deb package ([25ceea1](https://github.com/AxelWol/Thinoda/commit/25ceea1b006790a530bb2cf3e9c4155739e87513))
* **linux:** declare all runtime libraries in the .deb package ([87fb0db](https://github.com/AxelWol/Thinoda/commit/87fb0dbbcff446b34e97dc83ee41814bdbcbdb89))


### Documentation

* **readme:** Ubuntu installation instructions ([ecbc7a8](https://github.com/AxelWol/Thinoda/commit/ecbc7a88ebaccdf95971415c871fa2827b394fe1))

## [0.1.0](https://github.com/AxelWol/Thinoda/releases/tag/v0.1.0) (2026-10-17)

First public version of Thinoda — *Give your thoughts shape.*

### Features

* Thinoda logo for every platform: Windows `.ico` (16–256 px), macOS `.icns` (Apple icon grid, 16 pt–512 pt @2x), Linux hicolor PNGs, and in-app in the About dialog and User Guide.
* Mind map editor with the mind map, logic chart, brace map, org chart, tree,
  timeline and fishbone structures, plus Matrix and tree-table views.
* Topics with notes, labels, markers, hyperlinks, images, relationships,
  boundaries, summaries and floating topics; multiple sheets per workbook.
* Outline view with add, edit, reorder, indent/outdent and delete controls.
* Themes, quick styles, custom themes and per-topic formatting.
* 35 templates in eight categories (New from Template).
* Import and export: XMind, FreeMind/Freeplane, OPML, Markdown, plain text and
  MindManager import; PNG, SVG, PDF and other export formats.
* Crash-safe autosave with full session recovery after a crash.
* GPU-accelerated rendering (wgpu), light/dark mode following the system,
  clipboard support, personal settings and cloud-folder awareness.
* English and German user interface.
* Optional local AI assistant (LM Studio).
* Installers for Windows x64/ARM64 (NSIS), macOS Apple silicon/Intel
  (`.app`, `.dmg`) and Ubuntu LTS (`.deb`, AppImage).

### Bug Fixes

* Windows: embed the application icon and version information in `thinoda.exe`
  so Explorer and the taskbar show the Thinoda icon.
