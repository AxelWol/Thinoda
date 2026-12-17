//! Design tokens: semantic colors, radii and spacing.

use egui::{Color32, Context, Theme, Ui};

/// Semantic color palette for one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Window / panel background.
    pub bg: Color32,
    /// Raised surfaces (cards, toolbars, popups).
    pub surface: Color32,
    /// Alternative surface (hover, inputs, segmented track).
    pub surface_alt: Color32,
    pub border: Color32,
    /// A field boundary conveys interaction, unlike a decorative separator.
    pub control_border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    /// Background of the mind-map canvas.
    pub canvas: Color32,
    pub shadow: Color32,
}

/// Default Thinoda accent (a friendly blue, close to XMind's selection color).
pub const DEFAULT_ACCENT: Color32 = Color32::from_rgb(0x2E, 0x7C, 0xF6);

/// Studio chrome, separate from the user's accent and the document's artwork.
pub const INK: Color32 = Color32::from_rgb(18, 45, 63);
pub const MINT: Color32 = Color32::from_rgb(108, 235, 198);
pub const PAPER: Color32 = Color32::from_rgb(236, 248, 251);

pub(crate) fn luminance(color: Color32) -> f32 {
    let linear = egui::Rgba::from(color);
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

fn accent_ink(accent: Color32) -> Color32 {
    let light = luminance(accent) + 0.05;
    if light / 0.05 > 1.05 / light {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

impl Palette {
    pub fn light(accent: Color32) -> Self {
        Self {
            dark: false,
            bg: Color32::from_rgb(0xF5, 0xF6, 0xF8),
            surface: Color32::WHITE,
            surface_alt: Color32::from_rgb(0xEE, 0xF0, 0xF3),
            border: Color32::from_rgb(0xE1, 0xE4, 0xE8),
            control_border: Color32::from_rgb(0x75, 0x82, 0x8F),
            text: Color32::from_rgb(0x1F, 0x23, 0x28),
            text_muted: Color32::from_rgb(0x48, 0x5D, 0x6B),
            accent,
            accent_text: accent_ink(accent),
            accent_soft: accent.gamma_multiply(0.14),
            danger: Color32::from_rgb(0xB4, 0x23, 0x30),
            success: Color32::from_rgb(0x16, 0x6B, 0x43),
            warning: Color32::from_rgb(0x88, 0x4C, 0x00),
            canvas: Color32::WHITE,
            shadow: Color32::from_black_alpha(40),
        }
    }

    pub fn dark(accent: Color32) -> Self {
        Self {
            dark: true,
            bg: Color32::from_rgb(0x18, 0x18, 0x1B),
            surface: Color32::from_rgb(0x24, 0x24, 0x28),
            surface_alt: Color32::from_rgb(0x2E, 0x2E, 0x33),
            border: Color32::from_rgb(0x3A, 0x3A, 0x40),
            control_border: Color32::from_rgb(0x82, 0x90, 0x9C),
            text: Color32::from_rgb(0xEC, 0xEC, 0xEF),
            text_muted: Color32::from_rgb(0xB2, 0xC3, 0xCE),
            accent,
            accent_text: accent_ink(accent),
            accent_soft: accent.gamma_multiply(0.25),
            danger: Color32::from_rgb(0xFF, 0x6B, 0x6E),
            success: Color32::from_rgb(0x4C, 0xC3, 0x6B),
            warning: Color32::from_rgb(0xFF, 0xB0, 0x2E),
            canvas: Color32::from_rgb(0x1E, 0x1E, 0x1E),
            shadow: Color32::from_black_alpha(120),
        }
    }

    pub fn for_theme(theme: Theme, accent: Color32) -> Self {
        match theme {
            Theme::Dark => Self::dark(accent),
            Theme::Light => Self::light(accent),
        }
    }

    /// Palette of the context's current theme (uses the accent stored by [`crate::install`]).
    pub fn of(ctx: &Context) -> Self {
        let accent = ctx
            .data(|d| d.get_temp::<Color32>(accent_id()))
            .unwrap_or(DEFAULT_ACCENT);
        Self::for_theme(ctx.theme(), accent)
    }

    pub fn of_ui(ui: &Ui) -> Self {
        Self::of(ui.ctx())
    }

    pub fn primary(self) -> (Color32, Color32) {
        if self.dark { (MINT, INK) } else { (INK, PAPER) }
    }

    /// Keep the accent tint even when a custom accent is too faint for an outline.
    pub fn selection_edge(self) -> Color32 {
        let a = luminance(self.accent) + 0.05;
        let b = luminance(self.surface_alt) + 0.05;
        if a.max(b) >= 3.0 * a.min(b) {
            self.accent
        } else {
            self.text_muted
        }
    }
}

pub(crate) fn accent_id() -> egui::Id {
    egui::Id::unique("thinoda_ui_accent")
}

/// Sizes used across the design system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens;

impl Tokens {
    pub const RADIUS_S: u8 = 4;
    pub const RADIUS_M: u8 = 8;
    pub const RADIUS_L: u8 = 12;
    pub const SPACE_XS: f32 = 2.0;
    pub const SPACE_S: f32 = 4.0;
    pub const SPACE_M: f32 = 8.0;
    pub const SPACE_L: f32 = 16.0;
    pub const ICON_BUTTON: f32 = 28.0;
    pub const TOOLBAR_HEIGHT: f32 = 44.0;
    pub const FONT_BODY: f32 = 13.0;
    pub const FONT_SMALL: f32 = 11.0;
    pub const FONT_HEADING: f32 = 15.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_have_contrast() {
        fn check(text: Color32, background: Color32) {
            let a = luminance(text);
            let b = luminance(background);
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio}");
        }
        for accent in [
            DEFAULT_ACCENT,
            Color32::BLACK,
            Color32::WHITE,
            Color32::YELLOW,
            Color32::from_gray(117),
        ] {
            for p in [Palette::light(accent), Palette::dark(accent)] {
                check(p.accent_text, p.accent);
                let (fill, text) = p.primary();
                check(text, fill);
                for surface in [p.bg, p.surface, p.surface_alt] {
                    for edge in [p.control_border, p.selection_edge()] {
                        let a = luminance(edge) + 0.05;
                        let b = luminance(surface) + 0.05;
                        assert!(a.max(b) / a.min(b) >= 3.0, "{edge:?} on {surface:?}");
                    }
                    check(p.text, surface);
                    check(p.text_muted, surface);
                    check(p.danger, surface);
                    check(p.warning, surface);
                    check(p.success, surface);
                }
            }
        }
    }
}
