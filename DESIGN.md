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
  light-text: "#1F2328"
  light-text-muted: "#485D6B"
  light-canvas: "#FFFFFF"
  dark-bg: "#18181B"
  dark-surface: "#242428"
  dark-surface-alt: "#2E2E33"
  dark-border: "#3A3A40"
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
_Last updated: 2026-12-15 14:04:49 UTC (non-binding repository metadata)._ <!-- docs-stamp -->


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
  and `accent` for the stroke. The default blue is not a fixed brand color.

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

| Region | Wide | When space runs out |
| --- | --- | --- |
| Projects | Center up to 1080 with at least 40 on each side. | Below 620 available points, use 14-point margins. |
| Starters | Three equal columns. Keep Open File… by the heading. | Below 620 **content** points, stack three 88-point rows. Move link import below the strip, not Open. |
| Lists | Recent gets 55% beside Import and Export. | Below 700 content points, put format guidance after the files. |
| Studio inspector | Right panel, initially 280, adjustable from 240 to 420. | Below 600 **viewport** points, the optional bottom panel takes 56% of the height between header and status bar. Keep its close control and wrap the tabs. |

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

### Editor header

- **Navigation** uses 44 × 44 minimum tool targets in a 56-point header.
  Keep Save, Export and document switching reachable. Switch tabs to a Files
  menu when space is tight. Optional commands remain in Main Menu.
- **Export** distinguishes the converted source, the `.thinoda` working copy
  and the export scope: current sheet, all sheets or slides.

## Do's and Don'ts

### Do

- **Do** check translated labels, scaling and keyboard focus in both themes.
- **Do** keep the Outliner reachable and honor cancelled touches.

### Don't

- **Don't** squeeze the narrow canvas beside a permanent inspector.
- **Don't** promise editable exchange just because a file opens or a picture exports.
