//! # thinoda-canvas
//!
//! The interactive mind-map canvas for egui (rendered on the GPU through eframe's wgpu
//! backend). It draws a [`thinoda_core::Layout`] and turns pointer/keyboard input into
//! document edits:
//!
//! * pan (scroll / middle- or right-drag / Space+drag), zoom (Ctrl+wheel, pinch)
//! * click / Ctrl+click / rubber-band selection
//! * inline title editing (double-click, F2, Space, or just start typing)
//! * drag & drop to re-parent topics or create floating topics
//! * collapse badges, To-Do checkboxes, link icons
//! * relationship creation mode
//! * pressure-optional pen and highlighter, object/pixel erasers, and lasso
//! * XMind keyboard shortcuts via [`Action`]
//!
//! Ink tools use persistent [`MapView`] state: select a [`BoardTool`] and
//! configure [`MapView::ink_settings`] before showing [`MapCanvas`]. Inspect
//! [`CanvasOutput::ink_errors`] every frame for structured rejected samples
//! and failures; [`CanvasOutput::ink_outcomes`] reports completed/canceled
//! gestures. A failed stroke remains available through
//! [`MapView::pending_ink_samples`] until successfully retried or explicitly
//! canceled. Enter retries released gestures and Escape cancels them when the
//! canvas owns keyboard focus; hosts can also call [`MapView::retry_ink`],
//! [`MapView::retry_ink_with_finish_options`], or [`MapView::cancel_ink`].
//! Interrupted pointer input is retained rather than implicitly discarded;
//! [`MapView::settle_ink`] finishes such a stroke without asking the user.
//! Hosts should treat pending gestures and unacknowledged rejected samples as
//! unsaved input, and prevent save/export, sheet resets, and close operations
//! from omitting them. When a canvas is hidden, call [`MapView::suspend_ink`]
//! with its document and owning viewport's context, and retain its structured
//! errors. Continue calling it while [`MapView::needs_ink_input_tracking`]
//! is true so later pointer releases cannot leave input stuck. Suspension
//! preserves this frame's owned samples and releases the gesture for explicit
//! retry or cancellation; later input belongs to the new UI owner. The
//! samples and captured settings are available for a host-provided recovery UI
//! or diagnostic copy.

mod actions;
#[cfg(test)]
mod font_tests;
pub mod format_menu;
pub mod ink_controller;
pub mod ink_input;
mod label_text;
mod measure;
pub mod minimap;
pub mod pen_input;
mod relationship_editing;
mod render;
mod shape_effects;
mod smart_object;
mod smart_part_input;
mod topic_drag;
#[cfg(test)]
mod topic_ordering_tests;
pub mod touch_input;
mod view;

pub use actions::{Action, BoardAction, FloatingArrangement, apply_action, apply_board_action};
pub use measure::EguiMeasure;
pub use minimap::MinimapLabels;
pub use render::{
    PaintOptions, THUMBNAIL_MIN_LABEL_SIZE, Xf, automatic_board_stroke, board_label_colors,
    color32, paint_map, paint_marker_colored, paint_thumbnail, resource_preview_texture,
};
pub use smart_object::paint_smart_preview;
pub use view::{
    AddControlLabels, BoardLabelTarget, BoardLabels, BoardTool, CanvasOutput, CardTitleFormat,
    CardTitleInlineValues, CardTitleStyle, MapCanvas, MapView, NewTopicTitles, ObjectSelection,
    ShapeDrop, StencilDrop, TitleEditContinuation, protect_ime_candidate_keys, shortcut_bindings,
};

/// Shared palette for text and object formatting controls.
pub const FORMAT_SWATCHES: [egui::Color32; 12] = [
    egui::Color32::from_rgb(0x2E, 0x7C, 0xF6),
    egui::Color32::from_rgb(0x00, 0xA8, 0x9D),
    egui::Color32::from_rgb(0x2B, 0xB6, 0x73),
    egui::Color32::from_rgb(0xF5, 0xA6, 0x23),
    egui::Color32::from_rgb(0xF2, 0x6B, 0x3A),
    egui::Color32::from_rgb(0xE8, 0x45, 0x5C),
    egui::Color32::from_rgb(0xA3, 0x5B, 0xE0),
    egui::Color32::from_rgb(0x5B, 0x6B, 0xE0),
    egui::Color32::from_rgb(0x33, 0x33, 0x33),
    egui::Color32::from_rgb(0x88, 0x88, 0x88),
    egui::Color32::from_rgb(0xEE, 0xEE, 0xEE),
    egui::Color32::WHITE,
];

/// Enough for the built-in themes, and a bound for large custom palettes.
const MAX_THEME_SWATCHES: usize = 12;

/// The opaque colors of the document theme, offered before the [`FORMAT_SWATCHES`].
pub fn theme_swatches(settings: &thinoda_core::theme::ThemeSettings) -> Vec<egui::Color32> {
    let theme = thinoda_core::theme::Theme::for_settings(settings);
    let mut colors = Vec::new();
    for color in theme.palette.into_iter().chain([theme.central_fill]) {
        let color = color32(color);
        if color.is_opaque() && !colors.contains(&color) && colors.len() < MAX_THEME_SWATCHES {
            colors.push(color);
        }
    }
    colors
}
