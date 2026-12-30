//! Installs the ArtCraft design system without taking over Thinoda's event loop.

use crate::tokens::{Design, Tokens};
use craft_theme::Elevation;
use craft_ui::style::{UiTokens, rgba_color};
use egui::{
    Color32, Context, FontId, Margin, Shadow, Stroke, TextStyle, Theme, ThemePreference, Visuals,
    style::WidgetVisuals,
};
use serde::{Deserialize, Serialize};

/// User preference for light/dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    /// Follow the operating system.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn preference(self) -> ThemePreference {
        match self {
            ThemeMode::System => ThemePreference::System,
            ThemeMode::Light => ThemePreference::Light,
            ThemeMode::Dark => ThemePreference::Dark,
        }
    }
}

/// Height of buttons, lists and fields on phones and tablets.
pub const TOUCH_CONTROL_HEIGHT: f32 = 36.0;
const TOUCH_INTERACT_RADIUS: f32 = 8.0;

/// Applies the design system (both light and dark variants) and the theme preference.
pub fn install(ctx: &Context, mode: ThemeMode, accent: Color32) {
    let touch = crate::widgets::touch_device(ctx);
    for theme in [Theme::Light, Theme::Dark] {
        let design = Design::for_theme(theme, accent);
        let t = &design.tokens;
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals(theme, &design);
            style.spacing.item_spacing = egui::vec2(t.space.gap.stack, t.space.gap.row);
            style.spacing.button_padding = egui::vec2(t.space.pad.control, Tokens::SPACE_S);
            style.spacing.interact_size.y = t.size.control.md;
            if touch {
                // Taller controls, and a tap next to a small icon still reaches it.
                style.spacing.interact_size.y = TOUCH_CONTROL_HEIGHT;
                style.interaction.interact_radius = TOUCH_INTERACT_RADIUS;
            }
            style.spacing.menu_margin = Margin::same(t.space.gap.inline as i8);
            style.spacing.window_margin = Margin::same(t.space.pad.regular as i8);
            style.animation_time = style
                .animation_time
                .min(t.motion.open.millis as f32 / 1000.0);
            let ty = t.typography;
            for (role, font) in [
                (TextStyle::Body, FontId::proportional(ty.body.size)),
                // egui's button painter uses Body; keep tab and menu measurements identical.
                (TextStyle::Button, FontId::proportional(ty.body.size)),
                (TextStyle::Small, FontId::proportional(ty.caption.size)),
                (TextStyle::Heading, FontId::proportional(ty.heading.size)),
                (TextStyle::Monospace, FontId::monospace(ty.mono.size)),
            ] {
                style.text_styles.insert(role, font);
            }
        });
        ctx.data_mut(|data| data.insert_temp(Design::id(theme), design));
    }
    ctx.set_theme(mode.preference());
}

fn shadow(elevation: Elevation) -> Shadow {
    Shadow {
        offset: elevation.offset.map(|offset| offset.round() as i8),
        blur: elevation.blur.round() as u8,
        spread: elevation.spread.round() as u8,
        color: Color32::from_black_alpha((elevation.alpha * 255.0).round() as u8),
    }
}

fn visuals(theme: Theme, design: &Design) -> Visuals {
    let mut v = theme.default_visuals();
    let p = design.palette;
    let t = &design.tokens;
    let c = &t.color;
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(t.stroke.thin, p.border);
    v.window_corner_radius = UiTokens::corner(t.shape.radius.window);
    v.menu_corner_radius = UiTokens::corner(t.shape.radius.surface);
    v.window_shadow = shadow(t.elevation.floating);
    v.popup_shadow = shadow(t.elevation.popup);
    v.extreme_bg_color = p.surface_alt;
    v.text_edit_bg_color = Some(p.surface_alt);
    v.faint_bg_color = rgba_color(c.state.hover);
    v.code_bg_color = p.surface_alt;
    v.weak_text_color = Some(p.text_muted);
    v.hyperlink_color = rgba_color(c.accent.text);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(t.stroke.thin, p.accent_on_soft);
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;

    let widget = |fill, border, ink, width| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(t.stroke.thin, border),
        fg_stroke: Stroke::new(width, ink),
        corner_radius: UiTokens::corner(t.shape.radius.control),
        expansion: 0.0,
    };
    let w = &mut v.widgets;
    w.noninteractive = widget(p.surface, p.border, p.text, t.stroke.thin);
    w.inactive = widget(p.surface_alt, p.control_border, p.text, t.stroke.thin);
    w.hovered = widget(
        rgba_color(c.state.hover),
        p.text_muted,
        p.text,
        t.stroke.medium,
    );
    w.active = widget(
        rgba_color(c.state.pressed),
        p.selection_edge(),
        p.text,
        t.stroke.medium,
    );
    w.open = widget(
        rgba_color(c.state.selected),
        p.selection_edge(),
        rgba_color(c.text.on_selected),
        t.stroke.thin,
    );
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Palette,
        tokens::{DEFAULT_ACCENT, luminance},
    };

    #[test]
    fn dark_chrome_keeps_text_and_controls_legible_across_states() {
        let ctx = Context::default();
        for accent in [DEFAULT_ACCENT, Color32::BLACK, Color32::WHITE] {
            install(&ctx, ThemeMode::Dark, accent);
            let style = ctx.global_style();
            let v = &style.visuals;
            let check = |ink: Color32, fill: Color32, minimum| {
                let ratio = craft_theme::contrast_ratio(ink.into(), fill.into());
                assert!(ratio >= minimum, "{ink:?} on {fill:?}: {ratio}");
            };
            for fill in [v.panel_fill, v.window_fill, v.extreme_bg_color] {
                assert!(
                    luminance(fill) < 0.025,
                    "dark surface is too bright: {fill:?}"
                );
                check(v.text_color(), fill, 7.0);
                check(v.weak_text_color(), fill, 7.0);
                check(v.widgets.inactive.bg_stroke.color, fill, 4.5);
            }
            for state in [
                v.widgets.inactive,
                v.widgets.hovered,
                v.widgets.active,
                v.widgets.open,
            ] {
                check(state.text_color(), state.bg_fill, 7.0);
                check(state.bg_stroke.color, state.bg_fill, 3.0);
            }
            check(v.selection.stroke.color, v.selection.bg_fill, 7.0);
        }
    }

    #[test]
    fn install_sets_both_themes() {
        let ctx = Context::default();
        install(&ctx, ThemeMode::Dark, Color32::RED);
        assert_eq!(ctx.theme(), Theme::Dark);
        assert_eq!(Palette::of(&ctx).accent, Color32::RED);
        install(&ctx, ThemeMode::Light, Color32::RED);
        assert_eq!(ctx.theme(), Theme::Light);
        assert!(!ctx.global_style().visuals.dark_mode);
    }

    #[test]
    fn system_changes_swap_the_whole_design_without_reinstalling_or_leaking_accents() {
        let ctx = Context::default();
        let other = Context::default();
        install(&ctx, ThemeMode::System, Color32::BLUE);
        install(&other, ThemeMode::Dark, Color32::RED);
        for theme in [Theme::Light, Theme::Dark, Theme::Light] {
            let input = egui::RawInput {
                system_theme: Some(theme),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let p = Palette::of_ui(ui);
                assert_eq!(p.dark, theme == Theme::Dark);
                assert_eq!(p.accent, Color32::BLUE);
                assert_eq!(ui.visuals().window_fill, p.surface);
                assert_eq!(ui.visuals().text_color(), p.text);
                assert_eq!(ui.visuals().error_fg_color, p.danger);
                assert_eq!(ui.visuals().extreme_bg_color, p.surface_alt);
            });
            output.drop_without_applying_deltas();
        }
        assert_eq!(Palette::of(&other).accent, Color32::RED);
        assert_ne!(Palette::of(&ctx).primary(), Palette::of(&other).primary());
    }
}
