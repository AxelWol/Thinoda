//! ArtCraft's design tokens projected onto Thinoda's document-independent UI.

use std::sync::{Arc, LazyLock};

use craft_theme::{
    AppDefaults, AppSizes, ColorToken, Contrast, Mode, Radius, Rgba, Size, SizeValue, Space,
    SuiteChoice, SystemAppearance, ThemeId, ThemePair, contrast_ratio, ensure_contrast,
    resolve_selection, text_contrast_min,
};
use craft_ui::style::{UiTokens, Variant, rgba_color};
use egui::{Color32, Context, Id, Theme, Ui};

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
    pub accent_on_soft: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
    /// Background of the mind-map canvas.
    pub canvas: Color32,
    pub shadow: Color32,
    primary: (Color32, Color32),
    selection_edge: Color32,
}

/// Default Thinoda accent (a friendly blue, close to XMind's selection color).
pub const DEFAULT_ACCENT: Color32 = Color32::from_rgb(0x2E, 0x7C, 0xF6);

/// Studio chrome, separate from the user's accent and the document's artwork.
pub const INK: Color32 = Color32::from_rgb(18, 45, 63);
pub const MINT: Color32 = Color32::from_rgb(108, 235, 198);
pub const PAPER: Color32 = Color32::from_rgb(236, 248, 251);

#[cfg(test)]
pub(crate) fn luminance(color: Color32) -> f32 {
    let linear = egui::Rgba::from(color);
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

pub(crate) fn ink_on(color: Color32) -> Color32 {
    if contrast_ratio(color.into(), Rgba::BLACK) >= contrast_ratio(color.into(), Rgba::WHITE) {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Resolve only on appearance changes, not for each control in a frame.
pub(crate) struct Design {
    pub tokens: UiTokens,
    pub palette: Palette,
    pub icon_series: [Color32; 8],
}

impl Design {
    fn resolve(mode: Mode, accent: Color32) -> Self {
        let defaults = AppDefaults {
            theme: ThemePair::same(ThemeId::suite_default()),
            mode: mode.into(),
            size: Size::Comfortable,
            // Keep tab and status controls in their slots and inspector captions on
            // the same line when switching between the Data and Style panels.
            sizes: AppSizes {
                all: [
                    ("size.control.md".into(), SizeValue::Number(26.0)),
                    ("typography.caption.size".into(), SizeValue::Number(11.0)),
                ]
                .into(),
                ..Default::default()
            },
        };
        let shown = resolve_selection(
            &SuiteChoice::default().with_defaults(&defaults),
            SystemAppearance::default(),
            mode,
            &defaults,
            None,
            &mut |id| {
                let mut theme = craft_theme::builtins()
                    .iter()
                    .find(|t| t.id == *id)?
                    .clone();
                // Use Craft's dark neutral ramp instead of the suite's fixed mid-grey
                // surfaces. Derive interaction states and outlines from the same ramp.
                for role in [
                    ColorToken::SurfaceBackground,
                    ColorToken::SurfaceCanvas,
                    ColorToken::SurfacePanel,
                    ColorToken::SurfaceSunken,
                    ColorToken::StateHover,
                    ColorToken::StatePressed,
                    ColorToken::StateSelected,
                    ColorToken::LineBorder,
                    ColorToken::LineDivider,
                    ColorToken::LineControlEdge,
                ] {
                    theme.pins.dark.colors.remove(&role);
                }
                // Keep the exact document accent. Let Craft derive its tints and legible inks.
                theme.seeds.accent = accent.into();
                for pins in [&mut theme.pins.light, &mut theme.pins.dark] {
                    pins.colors.insert(ColorToken::AccentSolid, accent.into());
                    pins.colors.remove(&ColorToken::AccentText);
                    pins.colors.remove(&ColorToken::AccentSoft);
                    pins.colors.remove(&ColorToken::TextOnAccent);
                }
                Some(theme)
            },
        );
        let contrast = shown.appearance.contrast;
        let tokens = UiTokens::new(
            Arc::new(shown.resolved.tokens),
            contrast,
            shown.appearance.size,
        );
        let c = &tokens.color;
        let primary = Variant::PRIMARY.resolve(&tokens);
        // ArtCraft pins some shades even when they fall below Thinoda's contrast floors.
        let readable = |ink, minimum| {
            let backgrounds = [
                c.surface.background,
                c.surface.panel,
                c.surface.sunken,
                c.state.hover,
                c.accent.soft,
            ];
            rgba_color(
                backgrounds
                    .into_iter()
                    .fold(ink, |fg, bg| ensure_contrast(fg, bg, minimum)),
            )
        };
        let (text_min, edge_min) = match mode {
            Mode::Dark => (text_contrast_min(Contrast::High), 4.5),
            Mode::Light => (text_contrast_min(contrast), 3.0),
        };
        let text = |ink| readable(ink, text_min);
        let palette = Palette {
            dark: mode == Mode::Dark,
            bg: rgba_color(c.surface.background),
            surface: rgba_color(c.surface.panel),
            surface_alt: rgba_color(c.surface.sunken),
            border: rgba_color(c.line.border),
            control_border: readable(c.line.control_edge, edge_min),
            text: text(c.text.normal),
            text_muted: text(c.text.muted),
            accent,
            accent_text: ink_on(accent),
            accent_soft: rgba_color(c.accent.soft),
            accent_on_soft: rgba_color(ensure_contrast(c.accent.on_soft, c.accent.soft, text_min)),
            danger: text(c.status.bad.fg),
            success: text(c.status.good.fg),
            warning: text(c.status.warn.fg),
            canvas: rgba_color(c.surface.canvas),
            shadow: rgba_color(c.surface.shadow),
            primary: (rgba_color(primary.fill.rest), rgba_color(primary.text.rest)),
            selection_edge: readable(c.accent.border, edge_min),
        };
        let icon_series = c.data.series.map(text);
        Self {
            tokens,
            palette,
            icon_series,
        }
    }

    pub fn for_theme(theme: Theme, accent: Color32) -> Arc<Self> {
        static LIGHT: LazyLock<Arc<Design>> =
            LazyLock::new(|| Arc::new(Design::resolve(Mode::Light, DEFAULT_ACCENT)));
        static DARK: LazyLock<Arc<Design>> =
            LazyLock::new(|| Arc::new(Design::resolve(Mode::Dark, DEFAULT_ACCENT)));
        match theme {
            Theme::Light if accent == DEFAULT_ACCENT => Arc::clone(&LIGHT),
            Theme::Dark if accent == DEFAULT_ACCENT => Arc::clone(&DARK),
            Theme::Light => Arc::new(Self::resolve(Mode::Light, accent)),
            Theme::Dark => Arc::new(Self::resolve(Mode::Dark, accent)),
        }
    }

    pub fn id(theme: Theme) -> Id {
        Id::unique("thinoda_ui_design").with(theme)
    }

    pub fn of(ctx: &Context) -> Arc<Self> {
        let theme = ctx.theme();
        ctx.data(|d| d.get_temp::<Arc<Self>>(Self::id(theme)))
            .unwrap_or_else(|| Self::for_theme(theme, DEFAULT_ACCENT))
    }
}

impl Palette {
    pub fn light(accent: Color32) -> Self {
        Self::for_theme(Theme::Light, accent)
    }

    pub fn dark(accent: Color32) -> Self {
        Self::for_theme(Theme::Dark, accent)
    }

    pub fn for_theme(theme: Theme, accent: Color32) -> Self {
        Design::for_theme(theme, accent).palette
    }

    /// Palette of the context's current theme (uses the accent stored by [`crate::install`]).
    pub fn of(ctx: &Context) -> Self {
        Design::of(ctx).palette
    }

    pub fn of_ui(ui: &Ui) -> Self {
        Self::of(ui.ctx())
    }

    pub fn primary(self) -> (Color32, Color32) {
        self.primary
    }

    /// Keep the accent tint even when a custom accent is too faint for an outline.
    pub fn selection_edge(self) -> Color32 {
        self.selection_edge
    }
}

/// Sizes used across the design system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens;

impl Tokens {
    pub const RADIUS_S: u8 = Radius::R4.px() as u8;
    pub const RADIUS_M: u8 = Radius::R8.px() as u8;
    pub const RADIUS_L: u8 = Radius::R12.px() as u8;
    pub const SPACE_XS: f32 = Space::S2.px();
    pub const SPACE_S: f32 = Space::S4.px();
    pub const SPACE_M: f32 = Space::S8.px();
    pub const SPACE_L: f32 = Space::S16.px();
    pub const ICON_BUTTON: f32 = 28.0;
    pub const TOOLBAR_HEIGHT: f32 = 44.0;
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
                check(p.accent_on_soft, p.accent_soft);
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
