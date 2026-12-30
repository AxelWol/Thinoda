//! # thinoda-ui
//!
//! Thinoda's shared UI on [ArtCraft](https://github.com/storytold/craft-libs) and [`egui`].
//! The app owns input, commands and document state. This crate provides:
//!
//! * [`tokens`] – resolves Craft's semantic colors, sizes and type roles with the app accent.
//! * [`theme`] – installs both appearances into an `egui::Context` and follows the OS
//!   light/dark preference.
//! * [`widgets`] – icon buttons, toolbar buttons, segmented tabs, toggles,
//!   property rows, sections, chips and search fields.
//! * [`bar`] – the one button of the header and status bars.
//! * [`color_picker`] – the one color control: theme colors, standard colors and free choice.
//! * [`toast`] – non-blocking notifications.
//! * [`palette`] – a fuzzy command palette.
//! * [`dialog`] – modal confirm dialogs, the shared resizable dialog frame
//!   and the icon tab bar.
//! * [`fonts`] – system symbol-font fallbacks.
//! * [`icons`] – glyph constants available in egui's built-in fonts.

pub mod bar;
pub mod color_picker;
pub mod date_picker;
pub mod dialog;
pub mod fonts;
pub mod icons;
mod paint;
pub mod palette;
pub mod ribbon;
pub mod theme;
pub mod toast;
pub mod tokens;
pub mod widgets;

pub use bar::{Bar, BarButton};
pub use color_picker::{ColorChoice, ColorLabels, ColorPicker};
pub use date_picker::{CalendarDate, CalendarLabels, DateFieldResponse, date_field, days_in_month};
pub use dialog::{
    Dialog, DialogButton, DialogLabels, DialogResponse, DialogState, confirm_dialog,
    confirm_dialog_with_labels, tab_bar,
};
pub use palette::{Command, CommandPalette, fuzzy_score};
pub use theme::{ThemeMode, install};
pub use toast::{ToastKind, Toasts};
pub use tokens::{Palette, Tokens};
