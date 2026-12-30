---
name: Thinoda
description: "Studio navigation around one editable project, from opening a file to exporting a copy."
colors:
  ink: "#122D3F"
  mint: "#6CEBC6"
  sky: "#83C4FF"
  gold: "#FFCF74"
  paper: "#ECF8FB"
  ink-hover: "#1D4053"
  default-accent: "#2E7CF6"
  light-bg: "#F5F6F8"
  light-surface: "#FFFFFF"
  light-surface-alt: "#EEF0F3"
  light-border: "#E1E4E8"
  light-control-border: "#75828F"
  light-text: "#1F2328"
  light-text-muted: "#485D6B"
  light-canvas: "#FFFFFF"
  dark-bg: "#18181B"
  dark-surface: "#242428"
  dark-surface-alt: "#2E2E33"
  dark-border: "#3A3A40"
  dark-control-border: "#82909C"
  dark-text: "#ECECEF"
  dark-text-muted: "#B2C3CE"
  dark-canvas: "#1E1E1E"
# One preview px represents one egui logical point, not a device pixel.
typography:
  projects:
    fontFamily: "Proportional"
    fontSize: "32px"
  projects-compact:
    fontFamily: "Proportional"
    fontSize: "25px"
  heading:
    fontFamily: "Proportional"
    fontSize: "18px"
  action:
    fontFamily: "Proportional"
    fontSize: "16px"
  title:
    fontFamily: "Proportional"
    fontSize: "15px"
  tool:
    fontFamily: "Proportional"
    fontSize: "14px"
  body:
    fontFamily: "Proportional"
    fontSize: "13px"
  small:
    fontFamily: "Proportional"
    fontSize: "11px"
rounded:
  s: "4px"
  m: "8px"
  l: "12px"
  strip: "14px"
spacing:
  xs: "2px"
  s: "4px"
  m: "8px"
  l: "16px"
components:
  open-light:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.action}"
    rounded: "{rounded.m}"
  open-dark:
    backgroundColor: "{colors.mint}"
    textColor: "{colors.ink}"
    typography: "{typography.action}"
    rounded: "{rounded.m}"
  starter-strip:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.strip}"
  quiet-action:
    typography: "{typography.tool}"
    rounded: "{rounded.m}"
  studio-header:
    height: "56px"
    padding: "6px 8px"
---
_Last updated: 2026-12-29 14:38:51 UTC (non-binding repository metadata)._ <!-- docs-stamp -->


# Design System: Thinoda

## Overview

**Creative North Star: "Project route book"**

Start with one project. XMind, MindManager, draw.io and PowerPoint are ways to
exchange work, not four separate launchers.

Studio puts navigation around the document. Moving between a map, an outline
and slides keeps the same workbook and edit history.

**Key Characteristics:**

- Open File… and three illustrated starters are direct actions.
- Recent files and format guidance use quiet, ruled lists.
- On narrow screens the canvas stays full width above the optional inspector.

## Colors

Use `brand.rs` in `thinoda-app` for the starter artwork and
`thinoda_ui::Palette::of_ui(ui)` for controls. The Rust implementation is
authoritative. CSS in `.impeccable/design.json` only illustrates egui states.

- **Deep ink** unifies the starter strip in both themes. **Paper** keeps labels legible.
- **Mint** marks Mind Map, **sky** Flowchart and **gold** New presentation.
  Match the action sign and focus stroke to the starter, not to a file type.
- **Theme neutrals** separate the page (`bg`), controls and panels (`surface`,
  `surface_alt`) and canvas. Use `text_muted` for paths and format notes.
- **User accent** drives links and selection. Use `accent_soft` for the fill
  and `selection_edge()` for the stroke. If a chosen accent would disappear
  against the controls, use the theme's contrasting edge. The default blue
  is not a fixed brand color.
- **Control edges** communicate that an empty field, checkbox or radio is
  interactive. Use `control_border` (3:1 or better), not the faint divider.

**The Document Rule.** Changing the interface theme must not restyle the artwork.

## Typography

**Body Font:** egui `FontFamily::Proportional`

Use `TextStyle` for shared controls. The workbook owns document typography.

### Hierarchy

- **Projects** (strong): switch to compact below 500 points of content width.
- **Heading** (`FONT_HEADING + 3` in `theme.rs`): use for sections and
  side-by-side starters. Stacked starters use the smaller action size.
- **Title** (file, template or format): pair names with muted details.
  Use **Tool** for labels beside icons.
- **Body** (`FONT_BODY`): use for ordinary labels and buttons.
  Reserve **Small** for secondary detail.

## Layout

Measure in egui logical points. Use the spacing steps in `thinoda-ui`’s
`tokens.rs`. Default item gaps are 8 × 6 and button padding is 8 × 4 (x × y).
Text and controls stay at least 4 points away from vertical dividers, scroll bars
and the edges of their surface; a page beside a divider starts 16 points after it.
Dialogs and side panels reserve the space of a visible scroll bar with
`widgets::reserve_scroll_bar_space`. The `content_spacing` test measures this in
every dialog and panel.

| Region | Wide | When space runs out |
| --- | --- | --- |
| Projects | Center up to 1080 with at least 40 on each side. | Below 620 available points, use 14-point margins. |
| Starters | Three equal columns. Keep Open File… by the heading. | Below 620 **content** points, stack three 88-point rows. Move link import below the strip, not Open. |
| Lists | Recent gets 55% beside Import and Export. | Below 700 content points, put format guidance after the files. |
| Inspector | Right panel, initially 280, adjustable from 240 to 420. | Below 600 **viewport** points, the optional bottom panel takes 56% of the height between header and status bar. Keep its close control and wrap the tabs. |

## Elevation & Depth

Separate fixed panels and rows with tone and one-point rules. Use the theme’s
`Palette::shadow` for floating surfaces: popups sit closer than windows.

## Shapes

Use medium corners for widgets and large corners for menus and windows. Round
the starter strip once around the outside. Curved branches, a decision diamond
and stacked slides distinguish the three actions without relying on color.

## Components

### Project start

- **Primary:** Open File… uses paper on ink in light mode and ink on mint
  in dark mode. Keep its minimum 144 × 46 target.
- **Secondary:** Browse templates and Blank Canvas stay unframed at rest.
- **Starter:** make the whole region a named button. Enter and Space activate
  the focused starter. See `ui::studio::start`.
- **Hover / Focus:** lighten the starter inset and change + to →. Focus adds
  a two-point stroke in the starter’s color.

### Bars: header and status bar

Every control of a bar is a `thinoda_ui::BarButton`. An icon, a label and a menu
arrow are contents of the same button, never a different kind of button. All
controls are quiet at rest, tinted on hover and accented while selected or
while their menu is open.

| Bar | Height | Icon | Text | Used by |
| --- | --- | --- | --- | --- |
| `Bar::Header` | 44 | 20 | 14 | Studio header; ribbon header with Quick Access |
| `Bar::Toolbar` | 28 | 20 | 13 | Classic header, Gantt toolbar |
| `Bar::Status` | 24 | 16 | 13 | Status bar |

On devices operated by finger (`thinoda_ui::widgets::touch_device`: iOS, Android
and browsers whose main pointer is coarse) `Bar::height_in` returns 40 for
`Bar::Toolbar` and 36 for `Bar::Status`; buttons, lists and fields are 36 high.
Lay out rows with `height_in`, not with `height`. The size is fixed at the start,
so controls never move under a finger.

- Text that is not a control uses `Bar::label`, or `Bar::label_within` to
  shorten it with an ellipsis. Separate groups with `Bar::divider`, not with
  frames.
- Use `.menu_bar()` for the entries of the wide classic menu bar. They behave
  like menus but have no arrow.
- Icons are centered on the text line by the font itself. Do not add offsets.
- Mark buttons that open a menu with `.menu()`. A labeled button then shows an
  arrow; an icon-only button does not.
- Name a control for assistive technology even if it shows a value. The zoom
  button shows “100%” and is called Zoom.
- **New Sheet** opens the template dialog. Keep it directly after the last sheet tab. The controls behind it
  do not move when sheets are added or renamed.

### Editor header

- **Navigation** uses 44 × 44 minimum tool targets in a 56-point header.
  Keep Save, Export and document switching reachable. Switch tabs to a Files
  menu when space is tight. Optional commands remain in Main Menu.
- **Export** distinguishes the converted source, the `.thinoda` working copy
  and the export scope: current sheet, all sheets or slides.

### Color control

`thinoda_ui::ColorPicker` is the only control for choosing a color. In the app,
create it with `color_ui::picker` or one of the field helpers, which add the
theme of the sheet and the translations. It always offers three things:

1. **Theme colors**, taken from the theme of the sheet.
2. **Standard colors**, the same twelve everywhere.
3. **Custom color**, a hex field and the gradient with channel fields.

Choose the presentation by the room available, not by the property:

- `row`: the name and a color button on one line, swatches below it across the
  whole width, for the properties people change most.
- `well`: only the color button, for dense forms.
- `panel`: the contents of the popup, for a menu that is already open.

A color that no palette contains gets a swatch of its own. Offer “Auto” or “Use
theme default” inside the panel with `.auto()`. A gradient drag or a series of
channel steps is one undo step; Escape and a canceled touch discard it. The
accent color of the app has no theme colors because it does not belong to a
sheet. A menu that hosts the control closes only on clicks outside.

### Dialogs and panels

- **Title:** carry the Projects ink strip into the window, with a mint glyph
  and paper title. Expose the title once. Use localized names for icon buttons.
  Minimize belongs to nonmodal tools only. Never collapse a modal over a
  blocked workspace. Keep Maximize/Restore on resizable editors.
- **Body:** put the object or file and the decision first. Use ruled headings
  between groups, not a stack of boxes. Use a side rail for Settings when
  at least 620 × 340 points are available; wrap tabs on smaller surfaces.
  Distinguish a link to another tool from a page selection.
- **Actions:** reserve solid ink or mint for the primary decision, not the
  selected tab. Measure actual translated labels. Right-align the primary,
  keep Cancel adjacent and separate destructive actions. Keep the footer
  outside the scroll area unless it would leave no useful body.
- **Dismissal:** never treat closing a warning as consent. In a changed
  staged editor, distinguish a request to close from an explicit Cancel.
  Closing a discard prompt means keep editing. Recheck the document and
  revision before applying a decision.

### Menus

Desktop, ribbon, native and Studio menus share command data. Keep the ten
root names and their order. Put common commands first and group the rest by
task. Keep static lists to 14 choices per level, and target-specific canvas
menus to 16 at the root with at most two nested groups. Use labeled ranges
for long lists of recovered documents. Below 560 points and in detached
menus on iOS, show one level of the command tree with **Back**, not a chain
of hover targets. Show the current tool or toggle and the active shortcut.
The [surface review](docs/THINODA-STUDIO.md#dialog-panel-and-menu-review)
records which controls stay direct and why.

## Do's and Don'ts

### Do

- **Do** check translated labels, scaling and keyboard focus in both themes.
- **Do** pass dialog actions to `add_enabled(…, widgets::secondary(…))`.
  `add_enabled_ui` squeezes the last button of a full row instead of wrapping it.
- **Do** check new dialogs with `tests/mobile_layout.rs`: phones upright and
  sideways, tablets, both layouts.
- **Do** keep the Outliner reachable and honor cancelled touches.

### Don't

- **Don't** place a framed button, a small button or a text glyph next to `BarButton`s.
- **Don't** offer swatches without a way to choose any other color.
- **Don't** squeeze the narrow canvas beside a permanent inspector.
- **Don't** promise editable exchange just because a file opens or a picture exports.
