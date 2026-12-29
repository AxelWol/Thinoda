_Last updated: 2026-12-17 14:58:51 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

<p align="center"><img src="assets/icon.svg" alt="Thinoda logo" width="128"></p>

# Thinoda

*Give your thoughts shape.*

▶ **[Watch Thinoda in 5 minutes on YouTube](https://youtu.be/ia6kQUNY6KQ)**: a tour of
mind maps, boards, Gantt charts and presentations, with English subtitles.

A cross-platform Rust editor for mind maps, diagrams and presentations.
Open XMind, MindManager, draw.io and PowerPoint files in one workspace, then
export a copy for the receiving editor. **Compatibility varies by feature**:
PowerPoint opens as slide text, MindManager supports a subset, and a working
`.thinoda` file retains more than an interchange file.

Runs on **Windows** (x64 and ARM64), **macOS** (11+, Apple silicon and Intel) and **Linux** (Ubuntu LTS).
A static **web app** build runs the same code in the browser via WebAssembly and is
published on [Thinoda app for GitHub Pages](https://axelwol.github.io/Thinoda/) — see
[Thinoda for the web](docs/WEB.md).

## Studio workspace

Start at **Projects**. Open a file, create a mind map or flowchart, or choose
**New presentation** for three editable branches linked to slides. **Browse
templates** searches localized titles and categories. The header keeps Save
separate from **Export**, where each project format shows its scope. Use
**More formats** for images, PDF, text and other exports. A converted copy
does not replace its original.

On narrow screens, **Format Panel** opens below the canvas. **Settings >
Editor > Studio workspace** switches back to the classic toolbar and, where
available, the ribbon. Switching layouts does not convert the project.
See [the four-format review and roadmap](docs/THINODA-STUDIO.md).

Both layouts use the [ArtCraft UI libraries](https://github.com/storytold/craft-libs)
for light and dark appearance. **Settings** can follow the system or choose a
mode explicitly. The interface theme is separate from the map theme saved in a project.

<p align="center">
  <img src="docs/screenshots/studio-projects.png" alt="Studio Projects with Open File and the map, flowchart and presentation starters" width="49%">
  <img src="docs/screenshots/studio-presentation.png" alt="A live presentation with three editable branches in Studio" width="49%">
</p>

## Mindmapping and drawing

<p align="center">
  <img src="docs/screenshots/mindmapping.png" alt="Thinoda mind map with a central topic and connected branches" width="49%">
  <img src="docs/screenshots/drawing.png" alt="Thinoda swimlane drawing with roles, steps and connected actions" width="49%">
</p>
<p align="center"><em>Classic workspace: mindmapping and drawing</em></p>

## Privacy

Thinoda's maintainers do not collect or process your personal data or mind map
content through the app. Editing and storage happen locally on your device.
Automatic update checks contact GitHub (native) or the app's web host (web),
without sending documents or credentials. Optional AI connections, explicitly
connected cloud accounts, cloud-synced folders and web hosting involve external
services. See the
[Privacy Policy](PRIVACY.md) for details.

## Download
Installers for every platform are attached to each
[GitHub release](https://github.com/AxelWol/Thinoda/releases/latest):

| Platform | File |
|---|---|
| Windows x64 / ARM64 | `Thinoda_<version>_*-setup-<target>.exe` (NSIS installer) |
| macOS Apple silicon / Intel | `Thinoda_<version>_*-<target>.dmg` (or `.app.tar.gz`) |
| Ubuntu LTS (x64) | `.deb` or `.AppImage` for `x86_64-unknown-linux-gnu` |
| Ubuntu LTS (ARM64) | `.deb` or `.AppImage` for `aarch64-unknown-linux-gnu` |

`<target>` is `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`,
`aarch64-apple-darwin` (Apple silicon), `x86_64-apple-darwin` (Intel) or
`x86_64-unknown-linux-gnu`, or `aarch64-unknown-linux-gnu` (Linux ARM64).

Each platform also has a `SHA256SUMS-<target>.txt` checksum manifest. Windows
installers are not code-signed yet and SmartScreen may block first launch.
The macOS release workflow Developer ID-signs, Apple-notarizes and staples both
the app and DMG for Apple silicon and Intel. Older releases and local builds may
still use ad-hoc signatures, which seal contents but do not establish developer trust.

### Background updates

Windows, macOS and Linux apps check GitHub's latest stable release at startup
and every six hours while running (including overdue checks after resume).
A dismissible notice shows the running/new version, release notes/changelog
and a download link. Native binaries are **never automatically downloaded or
installed**; choose the appropriate package and follow your usual installation
method. Dismissal lasts for that version in the current app session.
Offline/error checks retry with backoff; editing remains available.

The web app checks hourly while running and caches a complete new shell in the
background. **Update ready** means the download is ready, not that the running
app changed. Save/download work, close **all** app tabs/windows and reopen to
activate it; there is no forced reload. On a subsequent launch, an observed
update's actual new build shows **Update installed successfully** with its
version/build and release/changelog link. Notices follow all ten languages and
light/dark mode. Browsers can suspend timers and cannot promise checks while
closed. See [offline use and updates](docs/WEB.md#offline-use-and-updates) for
storage and lifecycle limitations.

### Installing on Windows with WinGet
The Windows installer's final page offers separate labeled options to run Thinoda
and create a desktop shortcut. Its language selector offers English, German,
Spanish, French, Danish, Dutch, Portuguese (Portugal and Brazil), Italian and Polish,
including maintenance, upgrade/downgrade, uninstall and application-running messages.

```powershell
winget install AxelWol.Thinoda
```
Automatic submissions to [winget-pkgs](https://github.com/microsoft/winget-pkgs)
are temporarily paused in `.github/workflows/winget.yml`, including calls from
the release workflow. Download current installers from GitHub Releases instead.
Resuming submissions requires re-enabling the workflow and its guarded job;
the `WINGET_TOKEN` secret is still required.

### Installing on Ubuntu
Requires Ubuntu 22.04 LTS or newer on x64 (`dpkg --print-architecture` prints `amd64`),
including Ubuntu on WSL 2 with WSLg. The new native ARM64 release target requires
Ubuntu 24.04 LTS or newer (`arm64`); its downloads become available with the first
release built by the updated workflow.

```bash
# Recommended: .deb (menu entry, icon, clean uninstall with `sudo apt remove thinoda`)
cd /tmp
wget https://github.com/AxelWol/Thinoda/releases/latest/download/SHA256SUMS-x86_64-unknown-linux-gnu.txt
wget "https://github.com/AxelWol/Thinoda/releases/download/v<version>/thinoda_<version>_amd64-x86_64-unknown-linux-gnu.deb"
sha256sum -c SHA256SUMS-x86_64-unknown-linux-gnu.txt --ignore-missing
sudo apt install ./thinoda_<version>_amd64-x86_64-unknown-linux-gnu.deb

# Portable alternative: AppImage (needs FUSE 2: libfuse2t64 on 24.04+, libfuse2 on 22.04)
chmod +x thinoda_<version>_x86_64-x86_64-unknown-linux-gnu.AppImage
./thinoda_<version>_x86_64-x86_64-unknown-linux-gnu.AppImage
```

For ARM64, use `SHA256SUMS-aarch64-unknown-linux-gnu.txt` and the
`thinoda_<version>_arm64-aarch64-unknown-linux-gnu.deb` download instead.
The portable download is
`thinoda_<version>_aarch64-aarch64-unknown-linux-gnu.AppImage`; it needs
`libfuse2t64` on Ubuntu 24.04.

If version 0.1.0 stops with `Library libxkbcommon-x11.so could not be loaded`,
install the windowing libraries it did not declare yet:
`sudo apt install libxkbcommon-x11-0 libvulkan1`.

## Languages
Settings > General > Language is an accessible drop-down with **Auto**, English,
Deutsch, Español, Français, Dansk, Nederlands, Português (Portugal),
Português (Brasil), Italiano and Polski. Selection changes the UI and future topic
placeholders immediately, independently of light/dark appearance, and is preserved
on restart. Auto recognizes regional OS locales (including `pt-BR` separately from
`pt-PT`); unsupported OS languages use English. Existing document text is never
rewritten on a language change.

Menus, settings, sidebars, template/category titles, built-in theme/shape names,
application notification text, print previews and searchable offline help use the
same embedded catalogs on every advertised architecture. Brazilian Portuguese
shares common Portuguese phrases and has explicit regional vocabulary overrides.
Mind-map starter template content remains English and editable; Boards template
text follows the UI language when the board is created. Format/product names,
user-created names, technical diagnostic details and OS/driver messages retain
their original spelling/language.

Both Windows NSIS targets include translated standard pages and all custom
installer controls. Both macOS app/DMG targets declare the supported bundle
localizations; Finder's drag-to-Applications installation has no custom installer
wizard. Linux DEB and AppImage launchers include translated desktop descriptions;
package-manager interfaces belong to the host distribution. Native file/print
dialogs, Finder and package managers follow the host OS language and installed
language packs, not Thinoda's override. No claim is made that Thinoda translates
those system-owned controls. WinGet publishing remains paused.

## Features

- Sankey starter diagrams cover budget/energy flows, staged alluvial categories,
  conditional probabilities and circular recycling. Select a topic and use
  **Data > Weights** to edit shared link weights, inspect totals and unallocated
  mass, add/remove links, or arrange floating flow cards. Names, notes and
  hyperlinks remain ordinary topic data. Native files retain editable semantics;
  draw.io uses a versioned Thinoda extension with an explicit compatibility warning.
  See [Sankey design and limits](docs/SANKEY.md).
  Six localized starters include **Blank Sankey**, **Budget flow**, **Energy flow**,
  **Learning stages**, **Delivery scenarios**, and **Recycling loop**, with notes
  explaining their normalized reference basis. Unset links are dashed; zero has
  no band. Numeric edits retain invalid drafts for correction/cancellation and
  commit on completion. Probability mode changes reject precision loss or
  unallocated source supply that an absolute graph cannot preserve. The Parents
  list offers upstream conditional editing navigation. Alluvial flows are aggregate
  transitions, not complete cohort paths.
  Weighted nodes cannot be rotated or hidden under collapsed ancestors; remove
  their semantic links first. Ribbons use automatic routing/ports, not connector
  waypoints or markers. Layout is basic, without crossing minimization. The color
  legend is inspector-only; exports retain numeric labels. Physical touch/pen,
  high-DPI devices and external-viewer appearance still require exploratory QA.
- **Smart Objects and Timelines (v1):** **Smart Objects** on the board toolbar adds bounded,
  editable chart and event-timeline views to a board. Each object owns a typed
  table. The Format Panel’s **Data** tab contains the chart or timeline settings.
  Choose **Edit data…** there, directly in the right-click menu, or under
  **Actions** in the floating selection menu. The resizable editor supports cell
  edits, row/column changes, role bindings, diagnostics and a live draft preview.
  Chart definitions are versioned and pinned in the document; timeline events
  use the same table and link rules. Apply commits one undoable edit, and native
  files retain the data.
  SVG, raster, PDF and Office exports render a static view; hover details are
  unavailable there and export preflight identifies omitted timeline details
  and the captured local date for an enabled today marker. Thinoda's draw.io
  extension and XMind private snapshot preserve Thinoda-specific semantics;
  other editors may show only the visual shape projection. This is not a claim
  of PowerPoint, Excel, draw.io or XMind feature fidelity.
- **Live Pitch** presents saved slides and crops inside the app. Previous/Next
  buttons, arrows/Page Up/Page Down/Space, Home/End and First/Last buttons navigate;
  Escape or Exit Pitch closes only the player. Choose None, Fade, Slide, Push or
  Zoom transitions. **Reduce motion is on by default** on every target; uncheck
  it explicitly to animate. Build topics reveals visible topics in parent-first
  order using Next, then advances the slide; Previous reverses the steps.
  Playback choices are session-only, never change the workbook or exported
  PDF/PNG slides, and use the same localized, themed controls on native and web.
  The [vector presentation redesign](docs/PRESENTATIONS.md) documents focused
  slides, live framing, visual authoring and editable PowerPoint handoff.
- Mind map, logic, brace, org, tree, timeline, fishbone and matrix structures; floating topics,
  relationships, boundaries, summaries, markers, labels, notes, links, to-dos, numbering
- Structural numbering (Style > Numbering) labels a parent's children 1, 2, 3 /
  I, II, III / i, ii, iii / A, B, C / a, b, c from a chosen start value,
  optionally tiered (II.1). Labels appear on the
  map, in the Outliner, images, PDF, print and Pitch; titles, search and text
  exports keep the plain title. XMind numbering is not imported or exported.
- **Local images (XV4, partial):** select one topic, then Insert > Local Image
  (menu/ribbon/command palette or topic insert menu). PNG and JPEG files are
  embedded, not linked to the source file. Data > Local Image shows the selected
  topic and filename, with Replace/Remove, proportional Image width, Image below
  topic and Reset Size. Reset fits within 160 × 100 map units without upscaling;
  resizing is capped at 1024 units per side. Dropping PNG/JPEG files into the
  app inserts them on the single selected topic. Drag the selected image's
  lower-right handle for a proportional outline preview; release inside the
  canvas commits one undoable resize, and Escape cancels. A focused handle
  supports arrow keys (Shift for larger steps); the inspector width control
  remains the keyboard/touch alternative. Files are limited to 8 MiB, 4096 pixels per side
  and 4 megapixels; invalid replacements leave the old image intact.
  Map/thumbnail/live Pitch use cached, aspect-preserving previews up to 512 pixels;
  SVG/PNG/JPEG/PDF, print and Pitch exports use original embedded bytes. Native v3,
  recovery, clipboard, sheet copy/merge and undo retain original bytes and sizing.
  All shipped languages and Light/Dark/System use the same controls. Browser
  picker results are bound to their original document/sheet/topic/revision;
  canceled or stale requests cannot insert into another selection.
  Thinoda imports and exports the verified bounded XMind PNG/JPEG topic-image
  resource subset (`xap:resources/...` plus manifest entries); this is not a
  claim of installed-XMind-app compatibility. Other editable non-native formats
  reject embedded resources rather than discard them; visual output also
  rejects malformed, missing, unsupported or legacy path/URL images. No URL is
  fetched and no image file is opened automatically.
- **Local attachment topics (XV4, partial):** select one topic and choose
  Insert > Attachment to pick a local file (1 byte–8 MiB). A child topic with a
  paperclip title is inserted and selected; source bytes are embedded unchanged,
  not linked. Any file type can be stored, but nothing is interpreted, executed,
  fetched or opened. Data > Attachment shows the sanitized filename and byte
  size, with a separate **Save/Download attachment** action. Desktop asks for a
  save destination; web prompts for a name and offers a browser download.
  Save only files you trust. No external application is launched, and insertion
  never saves or opens the file automatically. Undo/redo, native `.thinoda` v3,
  recovery and resource-aware branch/sheet clipboard retain bytes and per-topic
  names; normal Delete removes the topic. Limits remain 32 MiB/sheet,
  64 MiB/workbook, 128 resource entries and 16 MiB encoded sheet clipboard.
  Topic deletion can retain unreferenced embedded blobs in the saved archive;
  it is not secure erasure. Retained blobs still count toward limits and export
  restrictions; automatic resource cleanup is not implemented yet.
  All ten languages and Light/Dark/System share this workflow. Printing and
  visual exports show attachment topic labels, never their file contents;
  export preflight discloses that omission. Other non-native exports still refuse
  attachment bytes. Save as `.thinoda` to retain the files. Direct proportional resize handles and
  safe Outliner image previews are implemented. The current worktree imports and
  exports only the bounded PNG/JPEG topic-image pattern verified against
  `xmind-sdk-js` 2.2.33 at commit
  `d35e820a2d09995c69bbb452d4edc42b09a13946` (`xap:resources/{componentID}`,
  manifest `file-entries`). The official `xmind-model` 1.1.12 schema requires
  only `src`; omitted dimensions are derived proportionally from bounded image
  bytes, and omitted alignment defaults to top. Explicit alignments other than
  top/bottom and external URL/path references are rejected, not silently
  rewritten or resolved. Thinoda's private round trip retains exact bytes,
  display size and top/bottom placement. XMind attachment package interchange
  remains unsupported because its schema is unverified; no installed XMind app
  compatibility test was run, so app interoperability is not claimed.
- Map > Theme > Global Font and Style > Text > Font Family use installed system
  font faces, not just stored names. Per-topic Auto inherits the map font.
  Canvas layout, painting, inline editing and Map Shot share the selected face;
  unavailable families warn and keep their requested names. Native files retain
  the settings, and public XMind JSON/XML receive the effective font names.
  Fonts are not embedded or redistributed; install them on each target machine.
- Native Windows/macOS/Linux builds also discover installed fonts on demand for
  characters missing from the configured face, including mixed Japanese, Chinese
  and Korean titles and text drafts. Configured fonts keep priority; document font
  names and undo history are unchanged. Coverage depends on installed fonts (for
  example, `fonts-noto-cjk` on Ubuntu); this does not install or download fonts.
  Browser builds do not gain access to OS fonts through this native fallback.
  Native Settings > Editor > Default CJK font optionally puts an installed face
  after configured fonts and before automatic discovery. Auto removes this
  preference; choose a face covering your script. It does not override existing
  glyphs or change document fonts/history. Browser builds omit this control.
  Native IME acceptance and exact vector-export font matching remain separate work.
- Map > Branches offers automatic or explicit map-wide stroke width (0.5-16).
  Per-topic line widths still override it. Confirm numeric drafts with Enter or
  blur; Escape cancels. Invalid values leave the map and undo history unchanged.
- Outliner, Zen mode, command palette (Ctrl+Shift+P), XMind-compatible shortcuts.
  Escape exits Zen after closing any active editor, search or popup first;
  it does not rely on F11, which browsers may reserve for fullscreen.
- Search & Replace uses the shared resizable nonmodal dialog with
  minimize/expand, maximize/restore and close actions. Query, replacement and
  options survive resizing/minimizing; closing clears search dimming without
  changing the document. Options and replacement labels are aligned, and the
  search lens, hint and typed query are vertically centered in both themes.
  It grows to show controls when space permits; short/high-scale windows retain
  bounded scrolling and keyboard focus reveal.
- Settings > Editor > Show alignment guides optionally shows nearby matching
  topic-group edges/centers during free-placement dragging. It is off by default,
  does not snap positions, and does not change document styles or Undo history.
- Style, Data, Map and Symbols sidebars reveal newly focused controls during keyboard
  navigation. Focus elsewhere does not scroll the inspector, and manual scrolling
  is preserved until focus changes.
- The searchable keyboard-shortcut reference scrolls within short/high-scale
  windows while keeping Close visible. Global bindings come from the dispatch
  table, with platform-specific hints in the reference and command palette.
  Main/context menu hints use the same command-aware binding lookup and platform
  formatter, including nested Select/Arrange actions. Hints follow the current
  Map/Outliner view; the reference names that view and lists only its bindings.
  Outline retains its existing topic-row focus rules and Ctrl/Cmd+Y redo.
  Intercepted bindings are not advertised: Fit Map remains clickable and appears
  unassigned because Ctrl/Cmd+Shift+H currently opens Find & Replace.
  Bindings remain read-only.
- The command palette keeps search visible above scrollable results on small
  windows. Arrow keys reveal the selected result; Escape closes without clearing
  the map selection or changing a pending title edit.
- Save/Save As/Export require an active map. Save All also works from Home for
  background documents and keeps Home open afterward. In-progress topic titles
  are committed before Save All or save-on-close checks; cancelling close keeps
  that text as an undoable edit. Save All pauses for file conflicts or save
  consent, then resumes automatically; a pending Quit waits for every save.
  Cancel or a save failure stops the batch without closing. Earlier successful
  saves stay saved; the remaining documents keep their edits.
- **Print** in the main menu / **Ctrl+P** (Command+P on macOS) opens a themed,
  localized paper preview of the current sheet, including offscreen topics.
  Choose A4/A3/Letter/Legal, portrait/landscape, 0–40 mm margins, 150/300 dpi,
  light/dark map colors, optional map background and grayscale. The complete map
  fits one page; collapsed branches remain collapsed. The UI theme and printed
  map colors are independent (default: light map on white paper to save ink).
  **Continue to print…** opens native printer selection and OS/driver preferences:
  Windows **PrintDlg** with **Properties**, macOS **AppKit NSPrintPanel / NSPrintOperation**,
  Linux **GTK 3 PrintOperation** with installed desktop print backends (normally CUPS).
  No browser, external document viewer, shell command or automatic default-printer
  submission is used. Dialogs run modally on the main/window thread; the map cannot
  be edited until they return. Native controls use the OS/desktop language, theme
  and accessibility, independently of Thinoda's language and light/dark preview.
  Available advanced options (copies, duplex, trays, quality, etc.) depend on the
  installed printer driver/backend; Thinoda does not emulate unsupported options.
  Cancellation is reported separately from errors. “Submitted” means the OS
  accepted the job, **not** confirmation that a physical page was printed.
  **Save print PDF…** still writes a paper-sized PDF without a printer.
  The complete preview raster, including its margins and colors, is centered and
  uniformly fitted inside the selected printable area, avoiding hardware-edge
  clipping when the driver reports correct bounds. Paper/orientation changes in
  the OS dialog scale this fixed page, not reflow the map. To change the source
  layout, cancel and change Thinoda's preview settings. Hardware margins can
  slightly reduce the printed page; differing paper aspect ratios add whitespace.
  GTK also respects the selected page-setup margins and reported hardware margins;
  backends without hardware-margin information use the selected page setup.
  Source **150/300 dpi** controls raster detail; device DPI/quality and additional
  scaling, N-up, color management or grayscale are driver settings. Thinoda's
  grayscale pixels remain grayscale regardless of a color driver setting.
  Output uses the complete-sheet export renderer, not the GPU viewport, with
  lossless native raster data / high-quality JPEG in PDF. Large maps may need A3
  or 300 dpi; multi-page tiling is not implemented. Real dialog/driver behavior
  needs native smoke testing on each OS; tests never submit actual print jobs.
  Linux (including AppImage) loads the host's GTK 3 and its CUPS print backend,
  rather than bundling a partial GTK stack. Physical printers require these
  installed system libraries and a configured printer (Ubuntu:
  `libgtk-3-0`, which includes the CUPS backend, with a working CUPS configuration).
  Missing runtimes/symbols are reported as errors. The winit
  window is not a GtkWindow: its event loop is blocked during the GTK modal dialog,
  but some compositors may not group that dialog under Thinoda's taskbar window.
- Help > Quick Start / User Guide provides searchable offline translated guidance
  for editing, styles, file recovery, interchange and privacy. It works without an
  open map and does not edit the canvas behind it. Send Feedback opens GitHub's
  public issue chooser without uploading files; Project News opens commit history.
- Help > About > Legal documents provides the complete licence, third-party
  notices and Impressum offline. The selectable original texts are unchanged;
  the viewer uses the application's language and light/dark appearance.
  CommonMark/GFM headings, emphasis, lists, links, code and striped tables are
  formatted with 1.5× natural text line height. Wide tables can scroll horizontally;
  Copy copies the exact original Markdown. Links between bundled legal documents
  stay offline. Remote images are not fetched (alternative text is shown), and
  raw HTML is displayed as inert text rather than executed.
- F1 opens a searchable keyboard reference with category and unassigned-command
  filters. Map/insertion hints and aliases come from dispatch, including Redo
  Ctrl/Cmd+Y, Subtopic Insert, Delete Backspace and priority keys. These contextual
  bindings are not active in every view or focused text field.
  Cut/Copy/Paste shortcut metadata describes existing clipboard events; it does
  not add new palette actions or intercept clipboard keys.
  It is read-only; custom rebinding and conflict editing are not yet available.
  Ctrl+Q requests normal window closing,
  retaining the save prompt for unsaved documents.

- **Browse templates** (classic Home) offers rendered previews of the original templates.
  Select a card, then Create, or double-click a card to create immediately.
  Cancel returns to Projects (the previous document in classic mode) without
  changing any document. The last eight used template IDs are stored locally, separately
  from recent files. Ctrl+N still creates a blank map directly.
  Section chevrons open a category directly; All templates returns to the
  overview. Each view retains its own scroll position. Navigation clears the
  pending selection and never creates or changes a map.
  The main menu's New from Template submenu uses the same nine localized
  categories, with each template directly selectable in its category.
  Scenario maps include problem solving, architecture, workshops, research,
  language learning, retrospectives, everyday planning, comparisons and creative
  production. Gallery titles are localized in every supported UI language; mind-map starter content
  is English and editable. These are original Thinoda maps, not XMind template copies.
  The Boards category starts maps with a hidden central topic: Blank Canvas,
  Multi-root Map (three independent trees), Brainstorm Wall, Retrospective Board,
  Kanban Board, Business Model Canvas, Flowchart, SWOT Board, Affinity Diagram,
  Eisenhower Matrix, Meeting Board, Swimlane, Venn Diagram, Empathy Map and
  Storyboard. Frames, cards and shapes are created in the current UI language.
  Storyboard starts with three empty image cards; select a card and use
  **Insert > Local Image** to embed a picture. Affinity, Eisenhower, Meeting,
  Swimlane, Empathy and Storyboard frames are visual guides; they do not
  automatically group or categorize content, assign roles or schedule tasks.
  Storyboard scenes have no timing or slide semantics. Venn labels and
  translucent circles are independent and do not assign set membership.
- Freeform boards combine independent topic trees with cards, shapes, connectors,
  frames and ink. Use **Board > Hide central topic** to turn a map into a
  rootless board, or **Show central topic** to bring it back; existing content
  is retained. The floating toolbox starts as icons with tooltips; use its top
  arrow to expand action labels or collapse them again. Pen and highlighter
  expose color, width, opacity and stroke type controls, while erasers expose
  their radius. Selected-topic actions move to avoid visible cards, frame
  titles and toolbars. If they cannot fit, use the main menu or the topic's
  context menu instead. **Board** is a first-level main-menu category. Board
  commands provide grid, snapping, grouping, locking, arrangement and a minimap.
- Selecting a table cell on a board or map shows on-canvas table handles: **+**
  inserts a row below or a column to the right, row/column handles resize by
  dragging or arrow keys, and **×** deletes the cell's row or column. Tab moves
  between handles and Enter/Space activates them. Deletion keeps at least one
  row and one column, shrinks merged cells that span the deleted track, selects
  the neighbouring cell and is one undo step; locked tables show no handles.
- Open **Layers** from **View > Panels**, **Board > Canvas settings** or the board toolbar. Drag the
  panel's title or empty background to move it; its last position is remembered.
  At least six layer rows fit when the window has room, with scrolling in
  smaller windows.
- Main Menu keeps ten familiar categories. **Edit > Arrange** groups hierarchy,
  alignment and matrix actions. **Edit > Styles** holds style transfers.
  **Board** separates creation, drawing, selection, ordering, alignment, layout,
  grid and canvas settings. **View > Slides** groups editing and playback.
  **Tools** includes the command palette and attachment download. On phones,
  **Back** returns one level without closing the main or canvas context menu.
- In **Export**, the four project formats and PDF are direct choices. Find
  other destinations in Images, Documents, More map formats and Data. Choose
  More map formats for PNG/SVG with embedded draw.io data, not plain images.
- Right-click a topic for Topic/Subtopic, clipboard and editing actions.
  **Collapse / Expand** appears on branches. FIM nodes offer **Edit FIM node**
  and **Add FIM child** directly. **Structure** has Parent Topic, Select,
  branch moves and sorting. **Add** contains notes, links, tasks and attachments.
  **View** includes the command palette. **Board** holds drawing tools, Grid,
  Align and Zones. On a board
  object, Align and Zones are direct groups; Board includes layout, locking
  and layer order. Right-click a cell and choose **Table** for row and column
  operations. Blank canvas keeps Floating Topic at the clicked point, Paste
  and Tools up front. Destructive commands stay separate at the end.
- Settings > Editor > **Menu usage** can optionally count context-menu use on
  desktop. It is off by default; counts stay in the local `menu_usage.json`,
  are never uploaded and never reorder menus. Show or clear them there. Native
  files use version 6 when board
  features are present; other formats may show an itemized warning before
  exporting content they cannot retain. Frame clipping is visual, not secure
  redaction.
- Copy/Paste Style (Ctrl+Alt+C/V) shares explicit topic-style overrides across open
  documents; Reset Style restores automatic theme inheritance. Multi-topic paste/reset
  is one undo step and does not replace text or hierarchy.
- Style > Quick Styles previews four original presets and named styles saved from
  one topic or card's resolved appearance. Saved colors and typography stay fixed
  across themes; content and hierarchy are never copied. Apply to selected
  topics, cards and shapes in one undo step, or use the command palette. The
  existing Shape/Text color controls also work with supported board objects;
  locked and unsupported items are skipped, and the custom fill-color picker
  remains available. Save from Style, **Edit > Styles** or **Styles** in the topic context menu; Remove
  requires confirmation. The local profile holds up to 32 unique names (1-80
  characters); duplicate names are rejected, not silently replaced. Reset Style
  restores automatic theme inheritance.
- Map > Custom Themes offers a staged editor with actual-renderer previews, a
  built-in base, 1-16 palette colors, light/dark backgrounds, fonts and defaults
  for central, main, sub, floating and Summary topics. Apply Theme changes the
  sheet in one undo step; Save to Library stores a separate named profile copy
  without changing the map. Up to 32 unique themes can be saved, edited or removed
  with confirmation. Themes are embedded in documents; library removal does not
  change existing maps. Explicit topic and map overrides take precedence; Reset
  Style inherits role defaults, and selecting a built-in theme removes custom
  defaults. Optional recent-theme reuse also supports custom themes.
  Native files and unchanged Thinoda XMind snapshots preserve authoring data.
  Public XMind export materializes supported light-mode topic properties, not an
  editable XMind theme registry or verified native visual parity.
- Indent/Outdent in **Edit > Arrange**, the topic's **Structure** menu and the command palette moves one topic
  under its previous sibling or after its parent while retaining its annotations.
- **View > Outliner** shows the topic hierarchy with branch guides and one row
  of commands for adding, editing, moving, indenting and deleting topics.
  **Tab** adds a child and **Enter** adds a sibling. On a board without topics,
  choose **Floating Topic** to start. Check a To-Do to complete its subtree,
  click a task percentage for **Task Planning**, or open a note without leaving
  the outline. To-Dos and scheduled progress are independent.
  The status bar offers **Expand All** and **Collapse All** instead of map zoom.
  In classic mode on Windows and macOS the Outliner replaces the main ribbon
  and shares its Ctrl+F1 collapse preference. Main Menu and Quick Access remain available.
  Alt+1 through Alt+8 opens the matching command category without leaving Outliner.
  Studio, web and Zen views keep the inline outline controls. Format and
  Symbols are available from **View > Panels**; the Notes/Hyperlink shortcuts open
  the Data inspector.
- Insert > Notes / Hyperlink opens the selected topic's inspector field using the
  existing Ctrl+Shift+N / Ctrl+K shortcuts. These commands require one selected
  topic; they commit an in-progress topic-title edit before switching views.
  Previous/Next Sheet (Ctrl+PageUp/Down) wraps between sheets and commits pending title edits.
- **Tree Table** (Map > Structure > Tree Table) opens a compact hierarchical
  task editor with title, start, due, inclusive working-day duration and progress
  cells. Click a cell or use Tab/arrows and Enter/F2; Enter/Apply commits one
  undo step, Escape discards, and Tab applies then advances. Invalid values stay
  visible without changing the map. Opening the table does not create tasks.
  Computed dates and dependencies use the existing scheduling engine; Data >
  Task Planning and Work Calendar provide the full editor. Independent To-Do
  state is unchanged. Map/Outliner/Gantt share topic selection and saved task data.
  Columns and ascending sibling sort are local settings, never topic reorderings;
  collapse is view-only. A horizontal scrollbar keeps columns usable in narrow
  windows. Unapplied cells are discarded after selection/document/sheet/revision
  changes and are not saved. Map image/PDF/print still render the **map**, not a
  table; use Gantt export for scheduled-task output. See [the table guide](docs/TREE-TABLE.md).
- **View > Gantt Chart** opens a separate desktop window or an in-app web
  window for the same sheet. Choose a topic to plan the first task, or use
  **Add task** for another. Select a task name to edit its dates and dependencies.
  Names, dates and progress stay visible as you scroll the timeline. Shading
  follows the sheet's **Work Calendar**. Drag a bar to move it or its right
  edge to change its duration. See [task planning and Gantt](docs/WEB.md#task-planning-and-gantt).
- Notes include bold/italic selection tools, bulleted/numbered lists and an opt-in
  offline Markdown preview. Formatting is stored as source text, preserving existing
  notes and their save/recovery/undo behavior; other views and exports may show the
  markup. Preview limits never truncate the editable source, and links/images are
  not opened or fetched. Structured rich text and full topic-equation parity remain planned.
  The distinct **Bold notes** / **Italic notes** actions do not change topic styles;
  repeating an action on its selected text removes the surrounding emphasis markers.
  List actions keep the formatted lines selected: repeat to remove their markers,
  or choose the other list type to convert without stacking prefixes. Existing
  indentation is retained.
  Enable **Markdown preview** to use **Copy note as plain text**: copy visible
  text without emphasis markup or link/image destinations, while keeping the
  saved note untouched. Code, image alternative text, checklist state and table
  cell boundaries are retained. The same preview limits apply; oversized notes
  are never silently truncated for copying.
  FreeMind/Freeplane import retains a bounded supported HTML note subset as editable
  Markdown, including styles and nested lists. Unsupported HTML/styles/spacing still
  require loss confirmation and readable plain conversion. Legacy plain notes are
  never inferred as Markdown; see the [notes interchange guide](docs/XMIND-USER-GUIDE.md#note).
- **Equation preview in notes** is a bounded, offline authoring slice. Select a topic
  and open Notes in its inspector (in Map or Outliner), then choose **Edit notes
  equation**. Fractions (`\frac{a}{b}`), superscripts (`x^{2}`), subscripts
  (`x_{i}`), combined scripts, groups, ASCII letters/digits and basic operators
  render as text and vector fraction bars, not a source-only image.
  Apply commits one undoable edit; invalid drafts cannot replace the saved block.
  **Cancel equation edit** / Escape discard only the equation scratch draft.
  Editing an existing block and removing it are explicit actions. Nonempty plain
  notes must first be explicitly formatted as Markdown; opening them never converts
  their syntax. One `thinoda-math-v1` fenced block is kept at the note's end.
  Source is limited to 512 bytes, 128 parser nodes and eight nested groups; this is
  **not general LaTeX or chemical notation**. There is no map/Outliner-row equation,
  frame resizing, external font loading or TeX execution.
  Save as `.thinoda` for source-preserving reopen/recovery/copy. Scratch drafts
  are not recovery documents; apply first. Native v4 and sheet clipboard v3 already
  preserve the Markdown source envelope, so no additional schema field/version
  is introduced. Older source-aware readers may display the fence as code.
  SVG/PDF/PNG/JPEG and live presentation SVG/PNG/PDF/PowerPoint exports show a
  separate Notes equations section built from vector glyphs and fraction rules;
  presentation exports include only equations belonging to visible slide topics.
  Print uses the same SVG rendering. XMind preserves the complete source through
  Thinoda's private workbook snapshot. CSV/OPML retain the exact fenced text only
  after the existing Markdown-format-loss consent; OPML reopens it as literal
  plain text, not a rendered equation. **Other foreign formats, Gantt and Map Shot
  remain blocked** rather than silently omitting equation content. Unselected
  sheets do not block single-sheet visual exports; XMind validates its full
  workbook. Malformed/incomplete equation blocks are rejected before replacing
  output. The reserved `thinoda-math-v1` marker in declared Markdown is treated
  conservatively, even when malformed or mentioned in prose; remove it from the
  note source when it is not intended as an equation. Pasted LF, CRLF and CR
  fence line endings are accepted without rewriting surrounding note text.
- **Markdown text (preview)** for topic titles, board cards/shapes/connector
  labels, table cells and relationship labels: turn on **Markdown** in the Styles
  context menu (or the relationship panel). Bold, italic, strikethrough, code,
  link text and `$...$` math (the notes equation subset) render on the canvas
  and in SVG/PNG/JPEG/WebP/GIF/PDF/print and PowerPoint; other LaTeX stays
  literal. The exact source is saved (native format 58, board clipboard 47),
  searched and replaced. XMind keeps source plus Thinoda's private snapshot;
  text and office formats export the source after loss consent; draw.io refuses
  markup for now. See [the markup concept](docs/MARKUP-ISSUE-183.md).
- Sheet menu and sheet-tab context menu offer Copy/Paste of complete sheets through
  the OS clipboard (including across Thinoda instances), and Save Sheet As for a
  separate `.thinoda`/`.xmind` copy without changing the source save state.
  The **+** button after the last sheet tab, and **New Sheet from Template…** in both
  menus, add a sheet to the open file: choose a template from its group or search for
  it. A mind map is preselected, and adding the sheet is one undo step.
  **Sheet > New Sheet from Topic** (also under **Structure** on a topic) copies a branch with its owned annotations and internal
  relationships; relationships to topics outside the branch remain in the original sheet.
  **Settings > General > Confirm sheet deletion** asks before removing a sheet.
  Closing the question or switching the target leaves the sheet intact.
- Select submenu offers visible siblings, descendants, inversion and central-topic
  navigation. Arrange offers natural child-title sorting and floating-topic edge/
  center alignment or equal center spacing, each in one undo step.
  Distribute as Matrix (Rows First, Columns First or Auto) places two or more
  floating topics, cards, shapes or groups in a grid anchored at the selection's
  top-left; rows follow vertical order and columns horizontal order. Move an item
  and distribute again to reassign it. Locked items stay in place; interior empty
  cells are not kept.
  Sorting is rejected if it would split a Summary/boundary's source membership.
- Tools > Merge Map Files appends complete `.thinoda`/`.xmind` sheets in one undo step.
  All inputs must load successfully; source files stay untouched and destination
  metadata is retained. External image references are not embedded.
- Tools > Map Shot (F7) captures the visible map using native GPU readback, without
  app chrome, selection outlines or search dimming. Drag a crop or enter pixel
  coordinates; square crops and a configurable frame are available. Copy an image
  to the system clipboard or save PNG; Escape/Cancel discards the capture without
  changing the map. Use Export for the complete sheet, including offscreen topics.
- Tools > Create Masked Copy opens a separate unsaved preview with generic sheet,
  topic and relationship names, removing notes, labels, links, images, markers,
  custom font names, boundary titles and metadata. Inspect every sheet before
  saving/exporting; structure, colors and task states remain, so anonymity is not
  guaranteed. The original document and its save destination are retained.
- Floating editing toolbar with a `+` insert menu, selection-aware topic toolbar, child/sibling plus connectors,
  and contextual right-click actions
- Drawing with a finger, pen or mouse never opens a dialog. Lifting the pen finishes the
  stroke; if the system interrupts it, the part already drawn is kept as one undo step.
  Resting a second finger after a short dot drops the dot. Only a stroke restored after
  a crash asks what to do with it.
- Phones and tablets get taller buttons, lists and fields. Below 600 points, both
  layouts open Format, Symbols and the AI chat under the map instead of beside it, and
  fold the board tools into one button. Computers keep their compact controls, also
  with a touch screen.
- Touch navigation in the shared desktop/web canvas: drag empty background with
  one finger to pan; use two fingers to pan and pinch simultaneously, keeping the
  map point under the gesture center. Pinch uses the same 10%-500% map-zoom limits
  as other zoom controls. Trackpad scroll and pinch can also apply together.
  Adding a second finger cancels a pending topic/relationship drag; navigation
  remains separate from editing until all fingers lift. Canceled touch input
  discards pending drops rather than moving topics. Mouse background dragging
  retains rubber-band selection; keyboard and visible navigation controls remain
  available. Tap a topic to select it, double-tap to edit its title, or hold one
  finger for context actions. Multitouch holds cannot open context menus, even
  after returning to one finger until all contacts lift.
  Full device/gesture acceptance is still in progress; see
  [touch and trackpad coverage](docs/WEB.md#touch-and-trackpad-coverage).
- Hierarchy drags show a translucent visible subtree, including owned Summary trees,
  boundaries and internal relationships, while dimming its source. Valid parents
  are highlighted; self/descendant and outside-canvas drops are rejected visibly.
  Escape, popups and stale document/selection changes cancel without edits.
  Viewport-edge auto-pan keeps the ghost under the pointer. Dropping on a parent
  appends once and expands it; blank drops detach to floating by default.
  Map > Advanced Layout > Flexible Floating Topics lets floating roots overlap
  topics without attaching, and prevents attached topics from detaching into blank
  space. Move mixed floating/attached selections separately in this mode. The
  per-sheet setting is undoable and defaults off for existing maps.
  Outer quarters of attached topics select before/after sibling slots,
  with a highlighted insertion line and proposed connector. Split-map root drops
  choose the pointer's left/right side; Style > Branch side offers Auto/Left/Right
  for main topics. Explicit sides survive balancing and sibling additions. Native
  files and unchanged Thinoda XMind snapshots retain them; public XMind side interchange
  and exact native gesture/visual comparison remain open.
- Insert > Labels, the topic/context menus and Data > Edit labels open the same
  anchored editor. Add comma-separated labels, reuse current-sheet suggestions or
  remove chips; Apply commits once, while Escape/Cancel/outside click discards the
  draft. Labels are trimmed and deduplicated case-sensitively, retaining order by
  default. Optional Auto sort uses Unicode code-point order; its local preference
  is remembered only on Apply. Existing labels containing commas remain intact.
- Select relationship lines, boundary outlines or Summary braces to delete them with
  Delete or a context action, with undo/redo. Covered branches remain intact; deleting
  a Summary removes its own summary topic and children.
- Selected relationships retain their line color beneath a selection overlay.
  Drag round endpoints onto topics to reconnect, or square Bezier controls to reshape.
  Previews do not change the map until release; Escape cancels, and each change undoes
  once. Focused controls move by 1 map unit with arrows (Shift: 10); endpoint arrows
  cycle visible topics. Style also edits the title, endpoints, color and relative
  control coordinates, with Reset curve restoring automatic routing. Native files
  and unchanged Thinoda-exported XMind files preserve custom routing; public XMind
  curve-control interoperability remains unfinished.
- Relationship creation connects exactly two selected topics immediately. With one
  source selected, pick an existing target or click blank canvas to create a connected
  floating topic and edit its title. Creation and connection undo together; Escape
  cancels picking, and failed connections leave no orphan topic.
- Nested **To-Do** checklists show completed/total progress in Map, Outline and
  Style. Only deepest To-Do items count; plain grouping topics are traversed,
  intermediate checkboxes are not double-counted, and scheduled Tasks stay
  independent. A parent checkbox reflects its descendants (a dash means partial
  completion); clicking it completes or reopens existing subtree checkboxes in
  one Undo step. Style also provides explicit **Complete subtree To-Dos** and
  **Reopen subtree To-Dos** buttons. Adding a parent checkbox preserves its
  children; removing it does not remove theirs. Derived counts are not saved
  as labels or title text: native save/recovery retains the existing booleans.
  SVG/PNG/PDF and shared graphical presentation/print paths include the count
  badge; this does not add checklist interoperability to text or XMind exports.
- Find (Ctrl+F) in the active sheet or all sheets, including optional notes/labels,
  with sheet-aware navigation. Replace (Ctrl+H) updates topic titles in one undo step,
  including replacements across all sheets; notes and labels are search-only.
  When **Include notes** is enabled, formatted Markdown notes are searched as visible
  text (emphasis/list syntax and link destinations are excluded). Notes too large
  for bounded projection fall back to complete original-text search; saved notes
  remain unchanged.
  Controls wrap and scroll into view with keyboard focus in narrow/short windows;
  replacement drafts survive resizing. The compact card may temporarily cover
  the inspector. Outline shortcuts yield while search is open, so Tab navigates
  controls rather than adding topics.
  Find also offers **Filters** for markers, labels, priority, independent To-Do
  completion (including derived parent progress) and scheduled Task completion.
  Values within one group match any;
  different selected groups must all match. Priority checks both topic markers
  and scheduled Task priority. **View All Notes** lists note previews with
  sheet/topic names; its search text matches notes only. Results are read-only,
  with explicit topic buttons to navigate; Replace is disabled in notes mode.
  The first 100 rows are listed; Previous/Next traverses all matches.
  **Dim others** preserves matching topics and ancestor context in both views.
  **Clear search and filters** removes criteria without changing documents,
  history or saved folding. Explicit result navigation retains the existing
  undoable ancestor expansion for a collapsed target.
  In Outline, structural shortcuts apply only to topic rows; toolbar/sidebar
  focus keeps its own keyboard behavior, while non-text Undo/Redo stays available.
- Shared right sidebar: Format Panel for Style/Data/Map/Stencils and the smiley for grouped Symbols;
  click the active selector again to hide/reopen it. Map theme previews wrap to fit,
  and the format tabs stay visible while their contents scroll independently.
  Stencils offers searchable built-in sections, imported draw.io XML libraries and
  a scratchpad for reusing selected board items. Click a stencil to insert it or
  drag it onto the canvas; the existing left-hand Shape library is unchanged.
  Unsupported draw.io content can be simplified or omitted with a warning.
  Style reflects the selected topic's resolved properties, including inherited/custom
  colors with checked swatches and hex values; Map controls apply to the entire sheet.
  Every color control offers the theme colors of the sheet, the standard colors and a
  **Custom color** with hex code and gradient, whether in an inspector, a context menu,
  the label toolbar, a zone, the theme editor or Map Shot.
  Data groups Local Image, Attachment, Hyperlink, Labels, Notes and notes equations
  in both Map and Outliner. Notes/Hyperlink shortcuts open Data directly.
  Each has its own titled group with dividers and consistent spacing; Markdown
  preview stays in Notes, separate from Equation. Topic headings are not repeated.
  Style retains Task Planning and To-Do controls; Data does not mean scheduling dates.
  **Enlarge notes editor** and **Enlarge equation editor** open standard resizable
  nonmodal windows with minimize/maximize/restore/close headers. Notes keeps the
  existing formatting and preview tools; enlarging an equation retains its scratch
  source. The ordinary editor is disabled while its enlarged editor is active.
  **Apply notes** / **Apply notes equation** commits one undoable edit. Cancel
  discards staged changes; closing a changed draft asks first. Save/recovery includes applied
  changes only, not unapplied dialog scratch. Leaving Data, changing selection or
  changing the source document/revision invalidates the staged editor without
  applying elsewhere. The map remains interactive; use Apply before other edits.
- Symbol colors: choose a color (picker or keyboard-editable hex) before inserting
  from either Symbols surface. Placed symbols expose individual color, default-color
  reset, measured contrast and **Remove Symbol** controls in the Symbols panel;
  right-click a particular canvas symbol for the same editor/removal action.
  Canceled or multitouch releases cannot apply symbol insertion/removal or
  default-color/contrast actions; swiping the Symbols inspector only scrolls.
  In that context menu, **Symbol color** opens a scrollable color submenu that
  remains usable in short windows; the sidebar opens the same choices as a popup.
  Changes are undoable, keep the one-per-category semantics and preserve legacy
  default rendering. Contrast uses WCAG relative luminance against the composited
  topic fill/sheet background (including boundary overlays): graphics require 3:1,
  month/week labels 4.5:1. **Improve contrast** explicitly applies black or white;
  no automatic theme-driven document recoloring or overall WCAG compliance is claimed.
  Insertion feedback uses the primary topic; each candidate tooltip reports the
  lowest ratio across the selected topics, so mixed backgrounds may still warn.
  Native files, topic/sheet clipboard, duplication and unchanged XMind files reopened
  in Thinoda retain colors. XMind has no supported per-marker color field: other
  XMind applications show standard icons, and external edits invalidate the private
  Thinoda payload and can discard custom colors. PNG/JPEG/SVG/PDF and printing
  render custom colors (text glyph appearance still depends on available fonts).
  FreeMind, OPML, Markdown, plain text, TextBundle, Word, Excel and CSV cannot
  preserve these colors: GUI export requires confirmation **before** opening a save
  dialog, and the I/O API refuses by default. CLI conversion must explicitly pass
  `--allow-symbol-color-loss` to produce these lossy formats. External plain-text
  clipboard content has no color fields; internal topic clipboard retains full fidelity.
- CSV and OPML retain formatted notes as complete Markdown source, not displayed
  rich text. Export requires a separate, cancelable confirmation before choosing
  a destination; CLI conversion requires `--allow-note-format-loss` and I/O callers
  must set `ExportOptions.allow_note_format_loss`. Neither `--allow-lossy` nor
  symbol-color consent substitutes for this acknowledgement. The original workbook
  remains unchanged; save as Thinoda to retain note-format metadata.
- The Map structure selector opens a viewport-bounded, scrollable preview gallery
  with nine collapsible families covering all 17 existing structures. Original sample
  maps use the actual canvas renderer in light/dark mode; layout changes preserve rich
  content and selection, fit the view and undo in one step.
- New-map Clarity theme: plain bold center, colored main topics, pale subtopics and
  thin connectors inspired by the supplied visual references; existing saved themes
  and per-topic style overrides remain unchanged.
- Dialogs share a themed title strip, named controls, scrollable content
  and wrapping actions. Resizable tools offer Maximize/Restore. Nonmodal tools
  can also minimize. A changed slide, calendar, task, Zone, custom theme,
  saved prompt or keyboard profile asks **Keep editing** or **Discard draft**
  on implicit dismissal; explicit Cancel discards the edit.
- Close **Recover Unsaved Work** to leave copies for later. **Discard All**
  requires a separate confirmation. When some storage cannot be checked,
  Thinoda offers **Keep recovery data** instead.
- Task Planning start/due dates and Work Calendar exceptions have localized calendar
  pickers alongside typed `YYYY-MM-DD` input. Scheduling calendars disable non-working
  dates and honor dated exceptions. Arrow keys move between available days, Page
  Up/Down changes month, Enter selects and Escape closes the calendar without closing
  Planning. Today uses the device's local date; Apply remains one undoable edit.
- Settings icon tabs for General, Editor, AI and Cloud. Editor preferences independently
  control the topic toolbar and add buttons, set initial map zoom and optionally reuse
  the last structure/theme for new blank maps without changing named templates.
  The navigation rail becomes wrapping tabs in short or narrow windows.
  **Keyboard Shortcuts** opens a searchable reference with **Edit mappings**.
  **Work Calendar** edits the current sheet. Closing either returns to the
  previous Settings page.
  Settings switches, segmented choices and color swatches reject canceled or
  multitouch releases, including delayed synthesized clicks. Ordinary clicks and
  keyboard activation remain available.
  Style, structure, theme and template preview cards use the same protection;
  rejected double taps cannot create a map from a template.
  The zoom menu offers 10–500% presets, the current value and Fit Map.
  The Statistics button shows the topic and word count of the current sheet; its menu
  adds Unicode characters. Header and status bar controls share one height, icon size
  and set of hover, selected and disabled states in every layout.
  Sheet tabs and bottom controls scroll independently in narrow windows; New Sheet
  follows the last sheet name and stays visible. Fixed left/right arrows browse sheet names without switching the
  active sheet, and disable at either end. Names are clipped away from the arrows,
  New Sheet and status controls. Long tab names are shortened visually, with full
  names in tooltips. Touch/mouse dragging, mouse wheels, horizontal scrolling and
  keyboard focus keep the actions reachable; focused or newly active sheets reveal
  themselves without pinning manual browsing. On small screens the status controls
  also scroll independently, rather than covering sheet names.
  Open-document tabs use fixed arrows and a pinned New Tab button; each Close Tab
  button scrolls with its file name. Names use the available header width, with
  full paths in tooltips. Browsing does not switch documents, and the narrow header
  prioritizes tabs over quick-action icons that remain available in the main menu.
  Canceled or multitouch releases cannot switch/create sheets, trigger rename,
  scroll arrows or sheet context actions. Single-finger holds still open the
  sheet menu; ordinary taps and keyboard navigation remain available.
  Status view/zoom/Fit actions and Zoom/Statistics opening also reject canceled
  or multitouch releases, including zoom-menu presets and Fit.
  The sidebar remembers its Format/Symbols family and last Style/Data/Map tab across
  restarts, independently of whether the panel is hidden.
  The bottom bar shows the current Map/Outliner view; click it or use
  Ctrl+Shift+O (Command+Shift+O on macOS) to switch without discarding a title draft.
  Deep Outline trees scroll in both directions. Keyboard selection and focused
  title editors reveal themselves without pinning manual scrolling; scroll
  positions are scoped to each document and sheet. One-finger swipes scroll the
  Outline without selecting or editing rows. Multitouch/canceled releases cannot
  activate its disclosure buttons, topic rows or editing toolbar, including when
  the synthesized pointer release arrives after the last touch contact.
  On narrow screens, the Outliner drops command captions before scrolling
  the strip separately from topics. Short inline views drop the selection
  summary to leave space for editing.
- Import: XMind, FreeMind/Freeplane, OPML, Markdown, text, TextBundle, Word
  (`.docx`), MindManager `.mmap`, standalone `.xmmap`, PowerPoint `.pptx`,
  draw.io and FIM XDF2/XDF3 XML. [PowerPoint import](docs/PRESENTATIONS.md#opening-powerpoint)
  turns supported slide text into branches and live slides **in a new copy**.
  It does not preserve PowerPoint layout, media, speaker notes or animations.
- FIM documents open in the right-facing tree layout. The fourth **FIM** tab
  exposes identities, occurrence cardinalities, shared definitions, rules,
  code lists and ordered source metadata. Structure shows F/G/C/R badges and
  cardinalities. Map selection highlights the corresponding FIM entry with an
  accent-color outline in light and dark mode. XML source data stays separate
  from visual annotations;
  save `.thinoda` to retain the complete source and presentation bindings.
  Validated same-dialect XDF export requires both semantic checks and the
  official exchange schemas. Installation asks before downloading the pinned
  schema archives from XRepository; documents are never uploaded, and installed
  bundles work offline. Local ZIP installation is available as well.
  Invalid inputs can be retained as repair drafts, but cannot be exported as
  valid XDF. Cross-dialect conversion is explicitly refused rather than
  silently discarding data. See [FIM architecture and verification](docs/FIM-CONCEPT.md).
- DOCX import builds a topic hierarchy from paragraphs, heading styles and
  numbered-list depth; TextBundle imports its Markdown document. Both show a
  conversion confirmation when detected content is omitted; DOCX also warns
  that page formatting is not retained. The confirmation previews the first
  eight converted topics and total count. The original source is preserved,
  and external relationships are never fetched or executed.
  This does not preserve Word page layout, embedded resources or all Markdown
  formatting.
- XMind reopening honors edits made by other applications rather than silently
  restoring a stale private snapshot. Unchanged Thinoda exports retain lossless
  reopening; supported public theme defaults and inline overrides are imported.
  If public content or embedded images changed, or an unreadable older snapshot
  is ignored, reopening can omit private-only board objects and their connector
  markers.
- draw.io diagrams can be imported as converted copies and exported as `.drawio`
  or editable `.drawio.svg` / `.drawio.png` images. The editable image exports
  contain **only the current sheet**, both in the preview and in the embedded
  diagram. Their embedded data can include content outside the visible preview:
  the image is **not redacted**. Conversion may simplify or omit features; review
  the warnings and retain the original file and a `.thinoda` copy. Classic,
  open and block arrows, diamonds, ovals, half-circles and bar connector markers,
  including thin variants where available, support independent start and end
  sizes from 0 to 999. Classic and block arrows, diamonds and ovals can be
  filled or hollow independently; open arrows, half-circles and bars remain
  open and retain their fill setting when changed directly to a fillable draw.io marker.
  Unsupported marker shapes, sizes outside
  that range, and unsupported fill values trigger a formatting warning.
  Supported fixed connector points, offsets and perimeter settings are retained
  for attached shapes and topics. Hover a rectangle, rounded rectangle, ellipse,
  double ellipse, diamond or rectangular topic to reveal connection crosses;
  drag from or drop onto a cross to fix an attachment. Hold Shift while connecting
  to fix an arbitrary point, Alt to leave a free point without grid snapping, or
  Alt+Shift to attach without fixing. Enter or Space toggles a focused endpoint,
  and Home/End cycle visible default points. Unsupported constraints and
  possible position differences are reported. Export requires consent if a
  fixed point may move or if an unexported collapsed topic detaches it.
  Existing Thinoda triangle arrows retain
  their appearance in native files; exporting them for draw.io warns that their
  appearance is approximated.
  Import converts supported CSS named, RGB/RGBA, HSL/HSLA, HWB and hex colors
  into editable sRGB colors. It warns about explicit unresolved or
  theme-dependent colors and invalid or out-of-range opacity and stroke-width
  values. Adaptive colors can be flattened and inherited colors can fall back
  to Thinoda defaults; the warning does not imply that all unsupported
  appearance is detected.
  Unrecognized draw.io shapes or standalone named styles become editable
  rectangle placeholders and are identified in the import or paste warning.
  Named styles combined with an explicit shape can also lose formatting.
  The original stencil and style data are not retained; keep the source file.
  Shape and connector labels use a fixed 12-unit canvas font at normal zoom.
  Import warns when a nonempty label's source size differs or cannot be
  determined; draw.io's default connector-label size is 11. Named text and
  label styles also warn when their inherited alignment or other effects
  cannot be preserved. Separate connector-label cells are joined into the
  connector text with a warning because their individual styles and positions
  are not retained.
  HTML labels are converted to editable plain text, including common block
  breaks and semicolon-terminated character references. Rich formatting and
  inline links are not retained. Unsupported markup, unresolved references,
  and common whitespace that HTML may collapse trigger warnings, but some
  layout differences remain unreported; the source HTML is never executed.
  Keep the original file.
  Export and **Copy as draw.io** write size 12 for labeled board connectors;
  flattened relationship labels use size 12 as well. Text styling and wrapping
  can still differ.
  Import follows draw.io's grid visibility and size, enabling snapping when the
  grid is enabled. Unsupported grid sizes are adjusted with a warning. A direct
  Thinoda export and reimport preserves its independent grid and snapping
  settings, but draw.io may discard those Thinoda-specific settings when saving.
  Export warns when dot grids or independent snapping can differ; keep a
  `.thinoda` copy. Line-grid appearance is approximate.
  An explicit draw.io page color is imported as the sheet's canvas background.
  Import warns when a finite page, adaptive or translucent color, gradient, or
  background image cannot be represented faithfully. Export uses matching
  `light-dark` color alternatives so the current draw.io editor keeps explicit
  colors in both themes; older viewers may not support that syntax.
  Translucent backgrounds require export confirmation because the editors can
  blend them over different colors.
  Ordinary folded draw.io notes import as editable flat sticky cards with a
  warning; notes used as containers or images can be simplified differently.
  Export and **Copy as draw.io** report that flat cards can gain folded corners.
  Standalone double ellipses retain their editable inner outline and automatic
  or custom inset. Invalid insets and unresolved or adaptive colors are
  reported; **Export** and **Copy as draw.io** warn that appearance can differ.
  Import warns when a connected double ellipse uses a different perimeter.
  Existing fixed perimeter attachments on double ellipses may move slightly
  because they now follow the analytic ellipse rather than its flattened outline.
  Shape-label wrapping and full draw.io text styling are not yet preserved, and
  double ellipses used as containers still become frames with a warning.
  Flowchart annotation brackets import as editable open-sided rectangles with
  a formatting warning; their original stencil identity and exact appearance
  are not preserved.
  Flowchart process stencils import as editable square-cornered processes with
  a formatting warning; their rounded corners are not preserved. Native
  processes export as square rectangles with a Thinoda identity marker, which
  other editors may remove. Export and **Copy as draw.io** warn when a visible
  zero-width or zero-height process outline may disappear in draw.io.
  Unsupported content can prevent export. Editable image export is not Save As
  or lossless save-back.
  Import also recognizes legacy URI- or base64-encoded SVG diagrams and older
  PNG diagram metadata.
  HTML exports with one embedded draw.io viewer, including older compressed or
  URI-encoded viewers, can also be opened or dropped as converted copies;
  Thinoda never runs their scripts or loads remote URLs.
  Remote-only viewers and HTML containing multiple diagrams are not imported.
  **File > Import draw.io link…** also accepts self-contained published `#R`
  links or fragments, decodes them locally without contacting the URL, and
  opens an unsaved converted copy. Remote-reference links such as `#U` are not
  supported; ordinary paste does not invoke this import.
  Pasting draw.io diagram text inserts the first page as one undoable edit.
  A persistent warning reports possible omissions and counts omitted container
  frames and additional pages; content-conversion warnings describe the first
  page, and pasted container children become free items.
  Connector attachments that cannot be retained are also reported. Malformed
  or out-of-range connector and ink points are discarded instead of being
  replaced with invented coordinates; a shape with malformed geometry and its
  children are omitted with a warning. If the first page has no pasteable
  items, the paste is rejected and later pages are not pasted. Formatting-only
  paste warnings are temporary; omission and detachment warnings remain visible
  until dismissed, subject to the normal notification queue limit.
  See [draw.io support and limitations](docs/DRAWIO.md).
- Export: XMind, PNG, JPEG, SVG, PDF, editable vector PowerPoint `.pptx`, Word, Excel,
  CSV, Markdown, OPML, TextBundle, and a bounded native MindManager `.mmap`
  subset. PowerPoint export lets you step through the deck preview, reuses all
  slide visibility/framing and offers 16:9 or 4:3. Enable **Include full-sheet
  visuals** to prepend an overview containing the map, shapes, cards, tables,
  Smart Objects, stencil objects, connectors, ink and photos, even without saved
  slides. The overview uses editable native text/shapes/paths where possible;
  clipped overviews use SVG with a PNG fallback. Saved viewport slides retain
  their raster clipping behavior. Word and TextBundle offer the same opt-in
  full-sheet SVG illustration with a bounded PNG fallback alongside the editable
  outline; the illustration is not editable diagram data. Word keeps equation
  note prose editable and renders the formulas in the illustration's appendix.
  Markdown, CSV, Excel and other outline/data exports are unchanged.
  CLI conversion uses `--include-sheet-visuals`; the existing `--allow-lossy`
  acknowledgement is still required when the export reports losses.
  Image, PDF and PowerPoint
  exports follow the resolved light or dark app appearance, including the
  system theme; PowerPoint's preview reflects the exported page theme.
  Text, shapes and connecting paths are separate editable objects; original
  photos remain images.
  Retained valid Smart View/stencil definitions no longer block visual output;
  unknown unsupported resources are still refused. Native-object PowerPoint/LibreOffice
  opening acceptance is separate from schema validation. MindManager conversion uses
  explicit loss/sheet-scope warnings and protects imported source files;
  [supported features and verification limits](docs/MINDMANAGER.md).
- Graphical exports share font-measured title wrapping and reserve whitespace
  inside node borders, including multiline text and shaped nodes. PDF export
  preserves vector shapes, connectors and outlined text instead of embedding a
  page-sized bitmap, so zooming stays sharp. Outlined PDF text is not selectable.
  This works on Windows, macOS, Linux and the web; raster scale only affects
  PNG/JPEG. The separate **Save print PDF...** path remains paper-sized raster output.
- Crash safety: atomic saves and a local recovery journal for unsaved work.
  Thinoda warns when recovery snapshots cannot be prepared or written; save
  important work and keep backups rather than relying on recovery alone.
- Cloud folders: opens/saves local files in OneDrive, iCloud Drive, Dropbox,
  Google Drive, Box and Nextcloud sync folders. A separate backup folder can be
  selected outside detected sync roots; this is not a claim that provider rename,
  in-place save or version-history behavior has been live-tested.
- Integrated cloud accounts are **disabled by default** while publisher
  registrations are pending. Native packages and the web site do not enable the
  opt-in `integrated-cloud-services` Cargo feature. Local sync folders, backups
  and durable browser storage remain available. See
  [publisher setup and feature gate](docs/CLOUD-AUTH-SETUP.md).
- With that feature deliberately enabled, optional cloud accounts in Settings:
  select a provider and **Connect**, then
  authorize Thinoda in the provider's browser sign-in. OAuth registration belongs
  to the publisher build, not ordinary users: there are no client, drive, folder
  or redirect ID fields in the normal OAuth screen. **No Thinoda publisher OAuth
  apps are registered yet.** Unconfigured builds explain that provider sign-in
  is not enabled before launching anything or looking up account credentials.
  [Publisher/self-hosted build setup](docs/CLOUD-AUTH-SETUP.md) prepares native
  OneDrive, Dropbox and Google Drive, and web OneDrive/Dropbox. Box sign-in and
  Google Drive web sign-in remain unavailable with the current public-client
  architecture, even if IDs are supplied; no client secret is embedded.
  Native sign-in uses the system browser and a loopback callback. Web OAuth
  redirects the current tab and requires local work to be saved first; a valid,
  unexpired callback bound to the requested one-time PKCE transaction automatically
  completes that sign-in. Unsolicited or mismatched callbacks never exchange tokens.
  Account folders are selected automatically. OneDrive uses only the app folder
  and does not broaden access if discovery fails; lookup may create that folder
  but transfers no document content. Other providers use their default roots.
  WebDAV still needs a server address and defaults to Nextcloud browser Login
  Flow v2; an explicit app-password option supports other WebDAV servers.
  Connect and Disconnect require explicit consent. Credentials are kept in the
  OS keychain or per-tab session storage, never the settings file.
  Merely opening Settings or the cloud browser does not contact an account.
  **List folder**, **Open**, **Save**, **Upload**, versions and sharing are
  explicit actions, with indeterminate progress and cooperative cancellation.
  Remote Open imports named bytes into a new document without a local file path.
  Save conditionally replaces the downloaded revision; conflicts never trigger
  an automatic overwrite. A separate cloud-conflict dialog lets you cancel the
  save or explicitly open the remote version as a separate document without
  replacing your edits; a canceled save also cancels its Save All/close attempt.
  Newer edits made during upload stay dirty. Successful local Save As removes
  that document's cloud Save destination.
  Where account access is available, Upload creates a new `.thinoda` file in the chosen folder on WebDAV, Dropbox,
  OneDrive and Box, using the adapter's create-only operation rather than an
  existing-file replacement. An occupied name is rejected without automatic
  overwrite, rename or retry. Successful creation records the returned file ID
  and revision for subsequent conditional Saves. Google Drive Upload creates a
  distinct new file ID and may create another file with the same name. Its
  existing upload confirmation shows the filename, destination and an explicit
  duplicate-name warning before transmission; it does not claim name-missing
  semantics or replace a sibling. Subsequent Save conditionally updates only
  the returned file ID. Google Drive creation is bounded to 5,000,000 bytes.
  Uploading a local document is a copy and does not mark
  that local file saved. There is no cloud autosave or automatic reconnect.
  Disconnect preserves open edits and does not delete remote files or revoke
  provider-side grants; reconnecting does not retarget old cloud documents.
  Versions are metadata-only on Graph/Box. Share-link creation is separately
  consented, organization-only on OneDrive or existing-collaborator access on
  Box; no link is opened or copied automatically. Other adapters clearly mark
  those capabilities unavailable. iCloud Drive remains local-folder-only.
  Live accounts, keychain behavior and browser sign-in have **not** been verified
  end to end; registrations, provider permissions and file-size limits can
  prevent operations. See [cloud storage plan](docs/CLOUD-STORAGE.md).
- Browser document storage: Settings offers explicit usage/quota checks and a
  persistent-storage request. A browser may decline persistence; clearing site
  data still removes its documents. These actions do not connect a cloud account.
- AI assistant (optional): brainstorm subtopics, break down into to-dos, explain, summarize,
  generate a whole map — with any OpenAI-compatible server
  Replies use the selected UI language (Auto follows the OS locale) and fall back to
  English when the model cannot write it; *Translate* keeps the target language you ask for.
- AI on boards and objects (#180): the same commands work on selected cards, shapes,
  connectors, containers and table cells; *AI: Generate Diagram…* creates a new board
  sheet laid out by Thinoda. Models return a bounded, typed proposal that is listed for
  review; only the changes you accept are applied, as one undo step. Notes and
  attachments are never sent, positions are never taken from the model, and FIM sheets
  are read-only (answers are shown, not applied). See [AI issue #180 plan](docs/AI-ISSUE-180.md).

## AI setup (LM Studio)

**Optional local conversations (XV9):** AI Chat remains session-only by default.
For a saved file, **AI Chat → Local chat history → Enable local history** offers
named threads and confirmed 7/30/90-day pruning, per-file forgetting and global
deletion. Only completed exchanges in named threads are persisted; existing
session messages, drafts, map-context snapshots and credentials are not copied.
Prompts/replies may contain sensitive data; local history is **not encrypted**.
Nothing is sent on restore, and transcripts are never included in maps or
exports. Save As, moved/copied files and recovery do not inherit history.
See [AI-HISTORY.md](docs/AI-HISTORY.md) for identity, limits, browser Web Lock
requirements, failures and manual acceptance boundaries.

1. Start LM Studio, load a chat model (e.g. `google/gemma-4-e4b`) and enable the local server.
2. In Thinoda open **Settings › AI Assistant**, set *Server URL* to `http://127.0.0.1:1234/v1`
   (or a LAN server such as `http://192.168.1.216:1234/v1`), leave *Model* empty for automatic
   selection and click **Test Connection**. The test lists chat models and installed
   text-embedding models (e.g. `text-embedding-nomic-embed-text-v1.5`); a blank or
   unavailable *Embedding model* is filled with the first one found.
3. Select a topic and press **Ctrl+Shift+I** or use the **AI** menu.

OpenAI (`https://api.openai.com/v1` + API key, or env
`THINODA_AI_API_KEY`) work the same way. API keys saved in Settings are kept in the operating
system credential store (Windows Credential Manager, macOS Keychain, or Linux Secret Service),
not in `settings.toml`.

### Generation providers and native CLIs

At the top of **Settings › AI**, **Generation provider** selects **None**, **Ollama**, **OpenAI API**
(the existing OpenAI-compatible implementation), **GitHub Copilot CLI**,
**Claude CLI**, or **OpenAI Codex CLI**. Old preferences default to OpenAI API.
API endpoint, chat model, embedding model and credentials are preserved when
switching; each CLI has its own optional model override.

For local Ollama, start Ollama and install a chat model using `ollama pull <model>`.
Select **Ollama**, keep **Server URL** at `http://127.0.0.1:11434/v1`, and enter the
installed model name (or leave it empty for automatic discovery). **Test Connection**
lists installed models. Ollama has separate endpoint, chat and embedding model
preferences; switching back restores the API settings. No saved API key or
`THINODA_AI_API_KEY` is sent to Ollama. Install and explicitly select an embedding
model for semantic tools. Browser use requires Ollama to allow the web app's origin
through `OLLAMA_ORIGINS`; browser mixed-content/local-network restrictions may also apply.

**AI › AI settings**, the last menu item after a divider, opens the AI settings
tab directly; native ribbons offer the same action in a separate group. AI actions
in menus, ribbons and context menus are disabled when AI is off, **None** is selected,
the endpoint or credential configuration is invalid, or a matching connection test
failed (including unavailable models). Empty HTTP chat model fields are valid automatic
selection, not missing configuration. Claude/Codex actions require a successful
**Check CLI status** reporting authentication; unsupported, unknown or browser CLI
configurations remain disabled. **AI settings** stays available to fix configuration.

Claude and Codex generation routes chat, map, transform and Pitch requests to
their native CLI. Install the CLI using its official instructions and ensure it
is on the `PATH` visible to Thinoda; restart Thinoda after installation. Settings
checks the CLI asynchronously, and offers **Check CLI status**, a copyable
`claude auth login` / `codex login` command and official installation/login links.
Thinoda does not start interactive login or installation and does not store CLI
tokens. Status is the CLI's own report, not a subscription, access or token-expiry
verification. Older versions with unsupported checks are shown as unknown.

**Copilot is currently a blocked integration**, not a working generation provider:
the official command reference has no non-inference authentication-status command
and no documented invocation that disables all user MCP servers and hooks without
changing its credential/configuration home. Thinoda can detect its installation,
shows unknown authentication and offers `copilot login` help, but refuses generation
rather than launch uncontrolled user integrations or silently fall back to the API.

CLI responses are buffered, not live token streaming. Claude uses print mode with
tools, customizations, MCP and non-managed hooks disabled; Codex uses ephemeral
`exec`, read-only sandbox, no approvals, ignored user configuration, and disabled
shell, MCP, hooks, apps, agents and web search. Both use an empty temporary working
directory, stdin prompts, bounded stdout/stderr and a 1–300 second request timeout.
Unsupported versions fail with an update/login hint; administrative policy may
still impose restrictions. Windows native executables and standard npm
Claude/Codex `.cmd`/`.bat` installations are supported by invoking the known Node
entry point directly, **not by running the batch wrapper**. Arbitrary batch
wrappers or nonstandard npm layouts are rejected.

**Ollama embeddings use the Ollama endpoint and embedding model**; CLI providers
use the separate OpenAI-compatible API settings. **Test Connection** tests the
displayed API and discovers its
models without asking a CLI to perform inference. In browsers, a persisted CLI
selection remains selected but generation reports native CLIs unavailable;
there is no automatic fallback. Switch explicitly to OpenAI API to generate in
the browser.

Official references:
[Claude CLI](https://code.claude.com/docs/en/cli-reference),
[Codex CLI](https://developers.openai.com/codex/cli/reference/),
[Copilot CLI](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference).

## Build & test

JavaScript tooling and PWA tests use **Node.js 24**, selected by the root
`.node-version` file. There are no npm dependencies or Node runtime requirements
for the shipped desktop app itself (optional npm-installed CLI providers require
their own Node runtime); the web app runs WebAssembly/JavaScript in the browser.

```sh
cargo run -p thinoda-app            # start the app
cargo run -p thinoda-app --example isolated_native # disposable desktop acceptance profile
cargo xtask ci                    # fmt + clippy + all tests
node --test crates/thinoda-web/tests/pwa.test.cjs # Node.js 24
cargo test -p thinoda-app --features gpu-tests --lib map_shot_gpu_readback # requires a GPU adapter
cargo xtask package               # installers in target/packages
thinoda --convert map.xmind map.md  # CLI conversion
```
The `isolated_native` example calls the production desktop entry point with a
temporary `THINODA_HOME`, set before services or threads start. Settings, recovery
and single-instance state are isolated from your normal Thinoda profile. Its
printed home directory is removed on normal exit; save any evidence outside it
before closing. Explicitly opened/saved external files and the OS credential
store are not isolated: use test maps only, leave AI disabled and do not enter
credentials. This is a manual native acceptance host, not an automated UI test.

Web app (WebAssembly, needs `rustup target add wasm32-unknown-unknown` and
[Trunk](https://trunkrs.dev)): `cd crates/thinoda-web && trunk serve`, or
`trunk build --release` for the static site. Browser alternatives for files,
printing, recovery and the AI key are described in [docs/WEB.md](docs/WEB.md).
Linux build dependencies: `pkg-config libfontconfig1-dev libgtk-3-dev libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev
libxcb-xfixes0-dev libwayland-dev`.
Native printing also needs a C compiler (MSVC on Windows, Xcode/Clang and the
AppKit SDK on macOS, GCC/Clang on Linux). Job-free native Linux integration checks:
`python3 -m unittest discover -s .github/scripts -p test_native_printing.py -v`.
They compile the bridge without a GTK link and check missing-display errors.
With `xvfb-run` installed they open the real GTK printer dialog and **only cancel**
it. Rust geometry, conversion, thread checks, modal UI and EN/DE tests never send jobs.

Release packaging is ordered: macOS Intel first; Windows x64/ARM64 and Linux x86
next (in parallel); Linux ARM64 after Linux x86; Apple Silicon after Windows and
both Linux builds. Publication requires all six targets to pass. A shared reusable
packaging workflow preserves signing, notarization, verification and per-target
checksums. JavaScript GitHub Actions use their Node 24 runtime versions (including
the nested Pages uploader); shell-only composite actions do not require Node.
The current hosted runners support these actions; self-hosted runners would need
at least Actions Runner 2.327.1 (2.329.0 for authenticated Git in container actions).

The live AI test uses `THINODA_AI_TEST_URL` (or the known LM Studio hosts) and is skipped when no
server answers or when `THINODA_AI_SKIP_LIVE=1`.

CPU performance baseline:
```sh
cargo run --release -p thinoda-core --example layout_benchmark -- --topics 10000 --samples 30
cargo test -p thinoda-core --example layout_benchmark
```
The benchmark reports JSON p50/p95/max layout, undoable leaf-rename and undo times
for balanced and wide maps. Use `--output` to save a report and
`--layout-budget-ms` to fail on a chosen p95 limit. This uses approximate text
measurement without a GPU or viewport and is **not** a 60-fps claim. CI uploads
per-platform reports; see [the plan](docs/PLAN.md) for the measured Windows baseline
and remaining GPU profiling work.

`cargo test -p thinoda-io --test import_mutations` runs deterministic truncation,
byte-mutation, structured XML/JSON and oversized-ZIP-entry smoke checks. Every
accepted import must validate and round-trip through native storage. These
bounded tests run with the workspace suite; they do not replace long-running,
coverage-guided fuzzing. The separate nightly `cargo-fuzz` targets and bounded CI
smoke commands are documented in [`fuzz/README.md`](fuzz/README.md).

## Packages
| Platform | Formats | Command |
|---|---|---|
| Windows x64 | NSIS installer (`.exe`) | `cargo xtask package --target x86_64-pc-windows-msvc --formats nsis` |
| Windows ARM64 | NSIS installer (`.exe`) | `cargo xtask package --target aarch64-pc-windows-msvc --formats nsis` |
| macOS | `.app`, `.dmg` | `cargo xtask package --formats app,dmg` |
| Ubuntu LTS | `.deb`, AppImage | `cargo xtask package --formats deb,appimage` |

Run each command on its corresponding operating system with the required Rust
target and native build tools installed. Commands without `--target` build for
the host architecture. These commands build packages; they do not install the app.
macOS packaging signs the complete `.app` bundle before creating its DMG. The
release workflow verifies both downloadable formats with `codesign --verify
--deep --strict`, checks the DMG with `hdiutil verify`, and verifies and smoke-tests
an app copied from the mounted DMG before uploading any macOS artifacts.
Confirmed Apple ticket connection loss and codesign's "A timestamp was expected
but was not found" failure receive up to five attempts with 15/30/60/120-second
backoff. Other signing/notarization failures and exhausted retries still fail;
timestamps, signature verification and notarization remain mandatory.

## Releasing
Versions follow [Semantic Versioning](https://semver.org) and are automated by
[release-please](https://github.com/googleapis/release-please):

1. Merge pull requests to `main` with
   [Conventional Commit](https://www.conventionalcommits.org) titles:
   `feat:` bumps minor, `fix:` bumps patch and `feat!:` or `BREAKING CHANGE:` bumps
   major. While Thinoda is `0.x`, breaking changes bump minor.
2. The **Release Please** workflow keeps an open release PR up to date. It bumps
   the version in `Cargo.toml` and `Cargo.lock` and adds the entries to
   [CHANGELOG.md](CHANGELOG.md).
3. Merging the release PR tags `vX.Y.Z` and creates the GitHub release. It then
   runs the release workflow to build and test all six targets and attach the
   installers and checksums.

One-time repository setting: **Settings > Actions > General > Allow GitHub
Actions to create and approve pull requests** must be enabled for release-please.
Commits pushed with `GITHUB_TOKEN` do not trigger other workflows, so the release
PR's lockfile commit does not run CI by itself. Close and reopen the PR or push
another commit to get CI checks.

Pushing a `v*` tag manually also runs the release workflow, which builds every
package and publishes a GitHub release.
To rebuild and publish an existing tag, use **Actions > Release > Run workflow**
and enter the tag. Existing release notes are preserved and matching assets are
reused. If rebuilt assets differ, select **Replace existing release assets whose
contents differ** to explicitly replace them; otherwise publication stops without
overwriting them.
The workflow uses native Windows x64/ARM64, macOS Apple silicon/Intel and Ubuntu
22.04 x64/24.04 ARM64 runners, testing each target before packaging with
cargo-packager 0.11.8.
Running it without a tag produces artifacts only.
Downloads have target-specific filenames and SHA-256 manifests; macOS `.app`
bundles are provided as `.app.tar.gz` to preserve permissions and symlinks, alongside
the `.dmg`. Workflow artifacts are retained for 30 days. Installers are attached
only after all six builds succeed and every installer matches its checksum manifest;
a Release Please release can appear before its downloads are ready.
Windows installers are not configured with production code-signing certificates.
macOS releases require these repository Actions secrets (also forwarded by Release Please):

| Secret | Value |
| --- | --- |
| `MACOS_CERT_P12` | Base64-encoded Developer ID Application `.p12` certificate and private key |
| `MACOS_CERT_PASSWORD` | Password used to export the `.p12` |
| `MACOS_SIGN_IDENTITY` | `Developer ID Application: Your Name (TEAMID)` |
| `KEYCHAIN_PASSWORD` | Random password for the temporary build keychain |
| `APPLE_API_KEY_P8` | Base64-encoded App Store Connect `.p8` API key |
| `APPLE_API_KEY_ID` | App Store Connect API key ID |
| `APPLE_API_ISSUER` | App Store Connect issuer ID |

Both macOS runners import the certificate into a temporary keychain. The pinned
packager signs the executable and complete app bundle with hardened runtime and
secure timestamps, then notarizes and staples the app before embedding it in the
signed DMG. The workflow also notarizes and staples the DMG before creating downloads
and checksums. Extracted and installed apps must pass signature, stapling and
Gatekeeper checks before upload. Missing credentials or rejected notarization fail
the release; credentials are removed even on failure. Confirmed Apple CloudKit
connection-loss errors during app packaging, stapling or ticket/Gatekeeper
validation get up to five attempts with 15/30/60/120-second backoff.
DMG retries reuse the accepted submission instead
of resubmitting it. Other errors and exhausted retries still fail the release;
signature, stapling and Gatekeeper checks are never bypassed. Local `cargo xtask package`
builds retain ad-hoc signing and do not require these secrets.

Release DMGs are created directly as compressed HFS+ images from a temporary
staging directory, rather than customizing an attached writable image. The staged
signed app, Applications shortcut, volume icon and license are closed before
creation; the embedded license prompt is added before signing/notarizing the DMG.
This removes the old `create-dmg` writable-mount/eject race without opening Finder
or changing system-wide indexing settings. As before, CI does not customize a
Finder window layout.

Download verification attaches only read-only, hidden volumes and executes the
installed copy, never the app on the volume. Cleanup correlates the exact image
path with its device using `hdiutil info -plist`, including partial attach failure.
Busy detaches log scoped `lsof` diagnostics and retry after 2/4/8/16 seconds; only
that owned read-only device may then be force-detached. Pre-existing, unexpected
or ambiguous attachments are not touched. A remaining attachment or failed
cleanup fails the job; verification errors are not converted into success.
Native macOS tests cover license resources, installation/signature preservation,
and no leftover attachment after successful and failed checks.

## Docs
[Plan](docs/PLAN.md) · [Backlog](docs/BACKLOG.md) · [Architecture](docs/ARCHITECTURE.md) ·
[Studio review](docs/THINODA-STUDIO.md) · [Design system](DESIGN.md) · [Web app](docs/WEB.md) ·
[XMind research](docs/XMIND-RESEARCH.md) · [User-guide checklist](docs/XMIND-USER-GUIDE.md)

## Project
[Changelog](CHANGELOG.md) · [Code of conduct & contributing](CODE_OF_CONDUCT.md) ·
[Security policy](SECURITY.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) ·
[Impressum](IMPRESSUM.md)

## License
Copyright © 2026 Axel Wolters. Licensed under the
[European Union Public Licence v1.2 (EUPL-1.2)](LICENSE.md).
