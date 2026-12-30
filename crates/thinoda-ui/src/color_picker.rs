//! One color control for every surface that edits a color.
//!
//! A [`ColorPicker`] always offers the same three things: the colors of the document
//! theme, the standard colors, and a free choice (hex field plus gradient picker). Only the
//! presentation depends on the room available:
//!
//! * [`ColorPicker::row`] – inspector rows: swatches for one-click choices and a color well.
//! * [`ColorPicker::well`] – dense forms: only the color well.
//! * [`ColorPicker::panel`] – the contents of the well's popup, also used directly by
//!   toolbars and menus that already are popups.

use std::{hash::Hash, sync::Arc};

use craft_ui::style::UiTokens;
use egui::{
    Atom, Button, Color32, Id, IdSalt, Key, Modifiers, Popup, PopupCloseBehavior, PopupKind,
    Response, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo,
    color_picker::{Alpha, color_picker_hsva_2d, show_color_at},
    containers::{
        SetOpenCommand,
        menu::{MenuConfig, SubMenuButton, is_in_menu},
    },
    ecolor::Hsva,
    vec2,
};

use crate::{
    icons,
    tokens::{Design, ink_on},
    widgets::{detached_menus, touch_activation_allowed},
};

/// Unmultiplied sRGB with alpha. Unlike [`Color32`] it survives a round trip at low alpha.
pub type Rgba = [u8; 4];

/// Side of one swatch: the WCAG 2.2 minimum target size.
pub const SWATCH: f32 = 24.0;
const SWATCH_GAP: f32 = 2.0;
const PANEL_WIDTH: f32 = 260.0;

/// Translated texts. The names of the colors themselves are their hex values.
#[derive(Clone, Copy, Debug)]
pub struct ColorLabels<'a> {
    pub theme: &'a str,
    pub standard: &'a str,
    pub custom: &'a str,
    pub hex: &'a str,
    pub invalid: &'a str,
    /// Shown by the well when there is no single color to show.
    pub mixed: &'a str,
}

impl Default for ColorLabels<'_> {
    fn default() -> Self {
        Self {
            theme: "Theme colors",
            standard: "Standard colors",
            custom: "Custom color",
            hex: "Hex code",
            invalid: "Invalid color",
            mixed: "Mixed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorChoice {
    /// The option named by [`ColorPicker::auto`], such as "Auto" or "None".
    Auto,
    Color(Rgba),
}

/// Formats a color the way it can be typed into the hex field.
pub fn to_hex([r, g, b, a]: Rgba) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

/// Accepts `RGB`, `RRGGBB` and `RRGGBBAA`, each with or without a leading `#`.
pub fn parse_hex(text: &str) -> Option<Rgba> {
    let text = text.trim();
    let digits = text
        .strip_prefix('#')
        .unwrap_or(text)
        .chars()
        .map(|c| c.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<Vec<_>>>()?;
    let byte = |i: usize| digits[i] * 16 + digits[i + 1];
    match digits.len() {
        3 => Some([digits[0] * 17, digits[1] * 17, digits[2] * 17, 255]),
        6 => Some([byte(0), byte(2), byte(4), 255]),
        8 => Some([byte(0), byte(2), byte(4), byte(6)]),
        _ => None,
    }
}

fn color32([r, g, b, a]: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// An unfinished gradient drag or channel edit. It is committed once, on release.
#[derive(Clone, Copy)]
struct Draft {
    owner: Id,
    value: Hsva,
    frame: u64,
    canceled: bool,
    /// Whether the color itself has changed, not only the hue of a gray.
    recolored: bool,
}

/// A typed color code that is not confirmed yet.
#[derive(Clone)]
struct HexDraft {
    owner: Id,
    text: String,
    frame: u64,
}

/// See the [module documentation](self).
#[derive(Clone, Debug)]
pub struct ColorPicker<'a> {
    key: Id,
    name: String,
    labels: ColorLabels<'a>,
    theme: Arc<[Color32]>,
    standard: &'a [Color32],
    owner: Id,
    current: Option<Rgba>,
    start: Rgba,
    auto: Option<(&'a str, bool)>,
    alpha: bool,
    named_swatches: bool,
}

impl<'a> ColorPicker<'a> {
    /// `key` distinguishes the pickers of one surface. `name` is the translated name of the
    /// property. `current` is `None` for an automatic or mixed value.
    pub fn new(
        key: impl Hash + std::fmt::Debug,
        name: impl Into<String>,
        current: Option<Rgba>,
    ) -> Self {
        let key = Id::unique(("color-picker", key));
        Self {
            key,
            name: name.into(),
            labels: ColorLabels::default(),
            theme: Arc::default(),
            standard: &[],
            owner: key,
            current,
            start: current.unwrap_or([255; 4]),
            auto: None,
            alpha: true,
            named_swatches: false,
        }
    }

    pub fn labels(mut self, labels: ColorLabels<'a>) -> Self {
        self.labels = labels;
        self
    }

    pub fn standard(mut self, colors: &'a [Color32]) -> Self {
        self.standard = colors;
        self
    }

    /// Colors of the document theme, listed before the standard colors.
    pub fn theme(mut self, colors: Arc<[Color32]>) -> Self {
        self.theme = colors;
        self
    }

    /// The edited object and its revision. An unfinished edit never moves to another owner.
    pub fn owner(mut self, owner: impl Hash + std::fmt::Debug) -> Self {
        self.owner = Id::unique((self.key, owner));
        self
    }

    /// Where the free choice starts, usually the visible color when `current` is `None`.
    pub fn start(mut self, start: Rgba) -> Self {
        self.start = start;
        self
    }

    /// Adds an option without a color of its own.
    pub fn auto(mut self, label: &'a str, selected: bool) -> Self {
        self.auto = Some((label, selected));
        self
    }

    /// For properties that cannot store transparency.
    pub fn opaque(mut self) -> Self {
        self.alpha = false;
        self
    }

    /// What the well shows without a current color, if that does not mean a mixed selection.
    pub fn empty(mut self, label: &'a str) -> Self {
        self.labels.mixed = label;
        self
    }

    /// Announce swatches with the property name, for surfaces that show several properties.
    pub fn named_swatches(mut self) -> Self {
        self.named_swatches = true;
        self
    }

    fn changed(&self, color: Rgba) -> Option<ColorChoice> {
        let color = if self.alpha {
            color
        } else {
            [color[0], color[1], color[2], 255]
        };
        (self.current != Some(color)).then_some(ColorChoice::Color(color))
    }

    /// A preset replaces the hue but keeps a chosen, still visible transparency.
    fn preset(&self, [r, g, b, _]: Rgba) -> Option<ColorChoice> {
        let alpha = self.current.map_or(255, |color| color[3]);
        self.changed([r, g, b, if alpha == 0 { 255 } else { alpha }])
    }

    fn presets(&self) -> (Vec<Rgba>, Vec<Rgba>) {
        let mut theme: Vec<Rgba> = Vec::new();
        for color in self.theme.iter().map(Color32::to_srgba_unmultiplied) {
            if !theme.contains(&color) {
                theme.push(color);
            }
        }
        let standard = self
            .standard
            .iter()
            .map(Color32::to_srgba_unmultiplied)
            .filter(|color| !theme.contains(color))
            .collect();
        (theme, standard)
    }

    fn swatch_name(&self) -> Option<&str> {
        self.named_swatches.then_some(self.name.as_str())
    }

    /// Whether `color` is one of the offered presets, ignoring its transparency.
    fn offers(&self, [r, g, b, a]: Rgba) -> bool {
        a > 0
            && self
                .theme
                .iter()
                .chain(self.standard)
                .any(|color| color.to_srgba_unmultiplied() == [r, g, b, 255])
    }

    /// The swatch to mark: a preset stays marked when only its transparency changed.
    fn selected(&self) -> Option<Rgba> {
        self.current.map(|color| match color {
            [r, g, b, _] if self.offers(color) => [r, g, b, 255],
            _ => color,
        })
    }

    /// The captioned color well with swatches for quick choices below it. Inside a menu,
    /// where another popup would close the menu, the free choice unfolds in place.
    pub fn row(&self, ui: &mut Ui) -> Option<ColorChoice> {
        ui.vertical(|ui| {
            let in_menu = is_in_menu(ui);
            let mut free = if in_menu {
                crate::widgets::caption(ui, &self.name);
                None
            } else {
                let name = format!("{} · {}", self.name, self.labels.custom);
                crate::widgets::property_row(ui, &self.name, |ui| self.popup_well(ui, &name).1)
            };
            let (theme, standard) = self.presets();
            let colors: Vec<_> = self
                .current
                .filter(|color| !self.offers(*color))
                .into_iter()
                .chain(theme)
                .chain(standard)
                .collect();
            let picked = swatches(ui, self.key, &colors, self.selected(), self.swatch_name())
                .and_then(|color| self.preset(color));
            if in_menu {
                free = self.unfolding(ui, false);
            }
            picked.or(free)
        })
        .inner
    }

    /// The color well: a button showing the current color that opens the [`Self::panel`].
    pub fn well(&self, ui: &mut Ui) -> (Response, Option<ColorChoice>) {
        if !is_in_menu(ui) {
            return self.popup_well(ui, &self.name);
        }
        if detached_menus(ui.ctx()) {
            // A submenu would be unreachable under its button, so unfold in place.
            let folded = egui::CollapsingHeader::new(self.name.as_str())
                .id_salt((self.key, "well"))
                .show(ui, |ui| self.contents(ui, true));
            return (folded.header_response, folded.body_returned.flatten());
        }
        // A root popup would replace the menu that contains this well.
        let mut button = SubMenuButton::new(self.name.as_str());
        button.sub_menu = button
            .sub_menu
            .config(MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside));
        let (response, inner) = button.ui(ui, |ui| self.scrolling_panel(ui));
        (response, inner.and_then(|inner| inner.inner))
    }

    fn popup_well(&self, ui: &mut Ui, name: &str) -> (Response, Option<ColorChoice>) {
        let touch_allowed = touch_activation_allowed(ui.ctx());
        let slot = IdSalt::new("color-well");
        let arrow = IdSalt::new("color-well-arrow");
        let automatic = self.auto.filter(|(_, selected)| *selected);
        let shown = self.current.or(automatic.map(|_| self.start));
        let text = match (self.current, automatic) {
            (Some(color), _) => to_hex(color),
            (None, Some((label, _))) => label.to_owned(),
            (None, None) => self.labels.mixed.to_owned(),
        };
        let mut button = Button::new((
            Atom::custom(slot, Vec2::splat(icons::SIZE_SMALL)),
            text.as_str(),
            Atom::custom(arrow, Vec2::splat(icons::SIZE_SMALL)),
        ))
        .min_size(vec2(0.0, SWATCH));
        if !touch_allowed {
            button = button.sense(Sense::hover());
        }
        let atoms = button.truncate().atom_ui(ui);
        let rect = atoms.rect(slot);
        let arrow = atoms.rect(arrow);
        let response = atoms.response;
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ColorWell, enabled, name);
            info.current_text_value = Some(text.clone());
            info
        });
        if let Some(arrow) = arrow
            && crate::fonts::ensure_icon_symbol(ui.ctx(), icons::CHEVRON_DOWN)
        {
            ui.painter().text(
                arrow.center(),
                egui::Align2::CENTER_CENTER,
                icons::CHEVRON_DOWN,
                egui::FontId::proportional(icons::SIZE_SMALL),
                ui.style().interact(&response).text_color(),
            );
        }
        if let Some(rect) = rect.filter(|rect| ui.is_rect_visible(*rect)) {
            let design = Design::of(ui.ctx());
            if let Some(color) = shown {
                show_color_at(ui.painter(), color32(color), rect.shrink(1.0));
            } else {
                // A diagonal slash marks a value without one color, as in design tools.
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_top()],
                    Stroke::new(design.tokens.stroke.thin, design.palette.text_muted),
                );
            }
            ui.painter().rect_stroke(
                rect,
                UiTokens::corner(design.tokens.shape.radius.sm),
                Stroke::new(design.tokens.stroke.thin, design.palette.control_border),
                StrokeKind::Inside,
            );
        }
        let popup = if detached_menus(ui.ctx()) {
            Popup::new(
                Popup::default_response_id(&response),
                ui.ctx().clone(),
                &response,
                response.layer_id,
            )
            .open_memory(response.clicked().then_some(SetOpenCommand::Toggle))
            .kind(PopupKind::Menu)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .style(MenuConfig::new().style)
        } else {
            Popup::menu(&response)
        };
        let inner = popup
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.scrolling_panel(ui));
        let response = response.on_hover_text(format!("{name}: {text}"));
        (response, inner.and_then(|inner| inner.inner))
    }

    fn scrolling_panel(&self, ui: &mut Ui) -> Option<ColorChoice> {
        let margin = egui::Frame::menu(ui.style()).total_margin().sum();
        let room = (ui.ctx().content_rect().size() - margin).max(Vec2::ZERO);
        ui.set_max_height(room.y);
        ScrollArea::vertical()
            .id_salt((self.key, "scroll"))
            .max_height(room.y)
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .max_width(PANEL_WIDTH.min(room.x))
            .show(ui, |ui| {
                // Leave the overlay scroll bar its own lane.
                let width = PANEL_WIDTH.min(room.x) - ui.spacing().scroll.bar_width;
                ui.set_width(width.max(1.0));
                self.contents(ui, true)
            })
            .inner
    }

    /// Every way to choose a color, for a popup that is already open.
    pub fn panel(&self, ui: &mut Ui) -> Option<ColorChoice> {
        self.contents(ui, false)
    }

    fn contents(&self, ui: &mut Ui, unfolded: bool) -> Option<ColorChoice> {
        let mut change = None;
        if let Some((label, selected)) = self.auto {
            let auto = ui
                .selectable_label(selected, label)
                .accessible_name(format!("{} · {label}", self.name));
            if auto.clicked() && touch_activation_allowed(ui.ctx()) && !selected {
                change = Some(ColorChoice::Auto);
            }
        }
        let (theme, standard) = self.presets();
        let captions = !theme.is_empty();
        // The current color leads the list it would be missing from.
        let current = self.current.filter(|color| !self.offers(*color));
        for (part, caption, colors) in [
            ("theme", self.labels.theme, theme),
            ("standard", self.labels.standard, standard),
        ] {
            let colors: Vec<_> = current
                .filter(|_| part == "standard")
                .into_iter()
                .chain(colors)
                .collect();
            if colors.is_empty() {
                continue;
            }
            if captions {
                crate::widgets::caption(ui, caption);
            }
            let key = self.key.with(part);
            if let Some(color) = swatches(ui, key, &colors, self.selected(), self.swatch_name()) {
                change = self.preset(color);
            }
        }
        self.unfolding(ui, unfolded).or(change)
    }

    fn unfolding(&self, ui: &mut Ui, unfolded: bool) -> Option<ColorChoice> {
        let custom = egui::CollapsingHeader::new(self.labels.custom)
            .id_salt((self.key, "custom"))
            .default_open(unfolded)
            .show(ui, |ui| self.free(ui));
        if custom.header_response.clicked() && custom.body_response.is_some() {
            custom.header_response.scroll_to_me(Some(egui::Align::Min));
        }
        custom.body_returned.flatten()
    }

    fn free(&self, ui: &mut Ui) -> Option<ColorChoice> {
        ui.spacing_mut().slider_width = ui.available_width().min(PANEL_WIDTH);
        let typed = self.hex_field(ui);
        let picked = self.gradient(ui);
        typed.or(picked).and_then(|color| self.changed(color))
    }

    /// Commits on Enter or when the field is left, and keeps an invalid entry visible. The
    /// entry ends with the field: a closed dialog never leaves it to the next one.
    fn hex_field(&self, ui: &mut Ui) -> Option<Rgba> {
        let id = ui.make_persistent_id((self.key, "hex"));
        let shown = to_hex(self.start);
        let frame = ui.ctx().cumulative_frame_nr();
        let draft = ui
            .data(|data| data.get_temp::<HexDraft>(id))
            .filter(|draft| draft.owner == self.owner && frame <= draft.frame.saturating_add(1))
            .map(|draft| draft.text);
        let mut text = draft.unwrap_or_else(|| shown.clone());
        let response = ui
            .horizontal(|ui| {
                let label = ui.label(self.labels.hex);
                ui.add(
                    TextEdit::singleline(&mut text)
                        .align(egui::Align2::LEFT_CENTER)
                        .id(id.with("input"))
                        .char_limit(9)
                        .hint_text("#RRGGBB")
                        .desired_width(90.0),
                )
                .labelled_by(label.id)
            })
            .inner;
        let color = parse_hex(&text).filter(|color| self.alpha || color[3] == 255);
        if color.is_none() {
            ui.colored_label(ui.visuals().error_fg_color, self.labels.invalid);
        }
        let canceled = !ui.is_enabled()
            || !touch_activation_allowed(ui.ctx())
            || ui.input(|input| input.key_pressed(Key::Escape));
        if response.lost_focus() && !canceled && color.is_some() {
            ui.data_mut(|data| data.remove::<HexDraft>(id));
            return color.filter(|_| text != shown);
        }
        ui.data_mut(|data| {
            if canceled || text == shown {
                data.remove::<HexDraft>(id);
            } else {
                data.insert_temp(
                    id,
                    HexDraft {
                        owner: self.owner,
                        text,
                        frame,
                    },
                );
            }
        });
        None
    }

    /// The gradient and channel editor. A drag or typed channel is one edit, and a canceled
    /// touch, Escape or a changed selection discards it.
    fn gradient(&self, ui: &mut Ui) -> Option<Rgba> {
        let id = ui.make_persistent_id((self.key, "draft"));
        let last = id.with("last");
        let frame = ui.ctx().cumulative_frame_nr();
        let pending = ui.data(|data| data.get_temp::<Draft>(id));
        let allowed = touch_activation_allowed(ui.ctx());
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let canceled = !ui.is_enabled()
            || !allowed
            || ui.input(|input| input.key_pressed(Key::Escape))
            || pending.is_some_and(|draft| {
                draft.canceled || draft.owner != self.owner || frame > draft.frame.saturating_add(1)
            });
        let mut value = pending.filter(|_| !canceled).map_or_else(
            || {
                let [r, g, b, a] = self.start;
                let mut value = Hsva::from_srgb([r, g, b]);
                value.a = f32::from(a) / 255.0;
                // Black, white and gray have no hue of their own: keep the chosen one.
                ui.data(|data| data.get_temp::<Hsva>(last))
                    .filter(|last| last.to_srgba_unmultiplied() == self.start)
                    .unwrap_or(value)
            },
            |draft| draft.value,
        );
        let alpha = if self.alpha {
            Alpha::OnlyBlend
        } else {
            Alpha::Opaque
        };
        let before = value;
        let changed = color_picker_hsva_2d(ui, &mut value, alpha);
        let color = value.to_srgba_unmultiplied();
        let pointer_down = ui.input(|input| input.pointer.primary_down());
        let editing = ui.ctx().text_edit_focused()
            && ui
                .memory(|memory| memory.focused())
                .and_then(|focused| ui.ctx().read_response(focused))
                .is_some_and(|response| is_within(ui, &response));
        let store = |draft: Option<Draft>| {
            ui.data_mut(|data| match draft {
                Some(draft) => {
                    data.insert_temp(id, draft);
                }
                None => {
                    data.remove::<Draft>(id);
                }
            });
        };
        let draft = Draft {
            owner: self.owner,
            value,
            frame,
            canceled,
            recolored: color != self.start || pending.is_some_and(|draft| draft.recolored),
        };
        if canceled {
            store(pointer_down.then_some(draft));
            return None;
        }
        if !changed && pending.is_none() {
            return None;
        }
        // A gamma round trip while unfolding is not an edit. It never touches hue and
        // saturation, which may change without changing a gray.
        let steered = value.h != before.h || value.s != before.s;
        if pending.is_none() && !draft.recolored && !steered {
            return None;
        }
        if pointer_down || editing && !enter {
            store(Some(draft));
            return None;
        }
        store(None);
        ui.data_mut(|data| data.insert_temp(last, value));
        // Once a channel has actually changed, returning it to the inherited value is an
        // explicit choice.
        draft.recolored.then_some(color)
    }
}

/// Whether `response` belongs to a widget inside `ui`.
pub fn is_within(ui: &Ui, response: &Response) -> bool {
    let mut current = response.clone();
    // Bound the walk in case conflicting widget IDs form a cycle.
    for _ in 0..1000 {
        let parent = current.parent_id();
        if parent == ui.unique_id() {
            return true;
        }
        if parent == current.id {
            return false;
        }
        let Some(response) = ui.ctx().read_response(parent) else {
            return false;
        };
        current = response;
    }
    false
}

/// A wrapped grid of swatches. Returns the activated color.
pub fn color_swatches(
    ui: &mut Ui,
    colors: &[Color32],
    selected: Option<Color32>,
) -> Option<Color32> {
    let selected = selected.map(|color| color.to_srgba_unmultiplied());
    let colors: Vec<_> = colors.iter().map(Color32::to_srgba_unmultiplied).collect();
    let custom = selected.filter(|color| !colors.contains(color));
    let colors: Vec<_> = custom.into_iter().chain(colors).collect();
    swatches(ui, Id::unique("color-swatches"), &colors, selected, None).map(color32)
}

fn swatches(
    ui: &mut Ui,
    key: Id,
    colors: &[Rgba],
    selected: Option<Rgba>,
    name: Option<&str>,
) -> Option<Rgba> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(SWATCH_GAP);
        for &color in colors {
            // The identity follows the color, so focus survives when a custom color appears.
            let id = ui.unique_id().with((key, color));
            if swatch(ui, id, color, selected == Some(color), name) {
                picked = Some(color);
            }
        }
    });
    picked
}

fn swatch(ui: &mut Ui, id: Id, color: Rgba, selected: bool, name: Option<&str>) -> bool {
    let hex = to_hex(color);
    let label = name.map_or_else(|| hex.clone(), |name| format!("{name} {hex}"));
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::ColorWell, enabled, selected, &label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let design = Design::of(ui.ctx());
        let (p, t) = (design.palette, &design.tokens);
        let radius = UiTokens::corner(t.shape.radius.sm);
        let fill = color32(color);
        if fill.is_opaque() {
            ui.painter().rect_filled(rect.shrink(2.0), radius, fill);
        } else {
            show_color_at(ui.painter(), fill, rect.shrink(2.0));
        }
        let edge = if selected {
            Stroke::new(t.stroke.thick, p.selection_edge())
        } else if response.hovered() {
            Stroke::new(t.stroke.thin, p.text_muted)
        } else {
            Stroke::new(t.stroke.thin, p.border)
        };
        ui.painter()
            .rect_stroke(rect.shrink(1.0), radius, edge, StrokeKind::Inside);
        if response.has_focus() && enabled {
            design.focus_ring(ui, rect, radius);
        }
        if selected {
            let ink = Stroke::new(2.0, ink_on(fill));
            let at = |x: f32, y: f32| rect.min + vec2(x, y) * SWATCH;
            ui.painter()
                .line_segment([at(0.27, 0.5), at(0.44, 0.68)], ink);
            ui.painter()
                .line_segment([at(0.44, 0.68), at(0.74, 0.32)], ink);
        }
    }
    let keyboard = enabled
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter)
                || input.consume_key(Modifiers::NONE, Key::Space)
        });
    let clicked = touch_activation_allowed(ui.ctx()) && response.clicked();
    response.on_hover_text(label);
    enabled && (clicked || keyboard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    const STANDARD: [Color32; 2] = [Color32::RED, Color32::BLUE];
    const THEME: [Color32; 2] = [Color32::GREEN, Color32::RED];

    #[derive(Default)]
    struct State {
        color: Option<Rgba>,
        changes: Vec<ColorChoice>,
        owner: u32,
        opaque: bool,
        hidden: bool,
    }

    impl State {
        fn apply(&mut self, choice: Option<ColorChoice>) {
            if let Some(choice) = choice {
                self.color = match choice {
                    ColorChoice::Auto => None,
                    ColorChoice::Color(color) => Some(color),
                };
                self.changes.push(choice);
            }
        }

        fn picker(&self) -> ColorPicker<'static> {
            let picker = ColorPicker::new("test", "Fill", self.color)
                .standard(&STANDARD)
                .theme(THEME.into())
                .owner(self.owner)
                .start(self.color.unwrap_or([0x10, 0x20, 0x30, 255]))
                .auto("Auto", self.color.is_none());
            if self.opaque { picker.opaque() } else { picker }
        }
    }

    fn well(state: State) -> Harness<'static, State> {
        let mut h = Harness::builder()
            .with_size(vec2(420.0, 700.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    let (_, choice) = state.picker().well(ui);
                    state.apply(choice);
                },
                state,
            );
        h.run_steps(3);
        h.get_by_role_and_label(Role::ColorWell, "Fill").click();
        h.run_steps(4);
        h
    }

    fn type_hex(h: &mut Harness<'_, State>, text: &str) {
        h.get_by_role_and_label(Role::TextInput, "Hex code").focus();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_role_and_label(Role::TextInput, "Hex code")
            .type_text(text);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(4);
    }

    #[test]
    fn hex_codes_round_trip_and_reject_other_text() {
        for (text, color) in [
            ("#FF8000", [255, 128, 0, 255]),
            ("ff8000", [255, 128, 0, 255]),
            (" #F80 ", [255, 136, 0, 255]),
            ("#11223344", [0x11, 0x22, 0x33, 0x44]),
        ] {
            assert_eq!(parse_hex(text), Some(color), "{text}");
            assert_eq!(parse_hex(&to_hex(color)), Some(color));
        }
        for text in [
            "", "#", "#12", "#12345", "#GGGGGG", "##FF8000", "ä12345", "+1+2+3",
        ] {
            assert_eq!(parse_hex(text), None, "{text}");
        }
    }

    #[test]
    fn well_offers_theme_standard_and_free_colors_and_stays_open() {
        let mut h = well(State::default());
        for caption in [
            "Theme colors",
            "Standard colors",
            "Custom color",
            "Hex code",
        ] {
            assert!(h.query_all_by_label(caption).next().is_some(), "{caption}");
        }
        // Red belongs to the theme and is not repeated among the standard colors.
        assert_eq!(
            h.query_all_by_role_and_label(Role::ColorWell, "#FF0000")
                .count(),
            1
        );
        assert_eq!(
            h.get_by_label("Fill · Auto").accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        h.get_by_role_and_label(Role::ColorWell, "#00FF00").click();
        h.run_steps(4);
        h.get_by_role_and_label(Role::ColorWell, "#0000FF").click();
        h.run_steps(4);
        h.get_by_label("Fill · Auto").click();
        h.run_steps(4);
        assert_eq!(
            h.state().changes,
            [
                ColorChoice::Color([0, 255, 0, 255]),
                ColorChoice::Color([0, 0, 255, 255]),
                ColorChoice::Auto,
            ]
        );
    }

    #[test]
    fn hex_field_commits_once_and_reports_invalid_text() {
        let mut h = well(State::default());
        type_hex(&mut h, "#12zz");
        h.get_by_label("Invalid color");
        assert!(h.state().changes.is_empty());
        type_hex(&mut h, "#12345680");
        assert_eq!(
            h.state().changes,
            [ColorChoice::Color([0x12, 0x34, 0x56, 0x80])]
        );
        assert!(h.query_by_label("Invalid color").is_none());
        // The new custom color becomes a swatch of its own, and a preset keeps its alpha.
        h.get_by_role_and_label(Role::ColorWell, "#12345680");
        h.get_by_role_and_label(Role::ColorWell, "#0000FF").click();
        h.run_steps(4);
        assert_eq!(h.state().color, Some([0, 0, 255, 0x80]));
    }

    #[test]
    fn opaque_properties_reject_transparency() {
        let mut h = well(State {
            opaque: true,
            ..Default::default()
        });
        type_hex(&mut h, "#12345680");
        h.get_by_label("Invalid color");
        assert!(h.state().changes.is_empty());
        type_hex(&mut h, "#123456");
        assert_eq!(h.state().color, Some([0x12, 0x34, 0x56, 255]));
    }

    #[test]
    fn hex_draft_does_not_move_to_another_owner() {
        let mut h = well(State::default());
        type_hex(&mut h, "#nothex");
        h.get_by_label("Invalid color");
        h.state_mut().owner = 1;
        h.run_steps(3);
        assert!(h.query_by_label("Invalid color").is_none());
        assert!(h.state().changes.is_empty());
    }

    /// A canceled dialog and its successor can use the same key and owner.
    #[test]
    fn hex_draft_ends_with_the_panel_that_showed_it() {
        let mut h = Harness::builder()
            .with_size(vec2(420.0, 700.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    if !state.hidden {
                        let choice = state.picker().panel(ui);
                        state.apply(choice);
                    }
                },
                State::default(),
            );
        h.run_steps(3);
        if h.query_by_role_and_label(Role::TextInput, "Hex code")
            .is_none()
        {
            h.get_by_label("Custom color").click();
            h.run_steps(20);
        }
        type_hex(&mut h, "#nothex");
        h.get_by_label("Invalid color");
        h.state_mut().hidden = true;
        h.run_steps(3);
        h.state_mut().hidden = false;
        h.run_steps(3);
        h.get_by_role_and_label(Role::TextInput, "Hex code");
        assert!(h.query_by_label("Invalid color").is_none());
        assert!(h.state().changes.is_empty());
    }

    #[test]
    fn row_shows_swatches_and_a_well_for_the_free_choice() {
        let mut h = Harness::builder()
            .with_size(vec2(420.0, 700.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    let choice = state.picker().row(ui);
                    state.apply(choice);
                },
                State {
                    color: Some([1, 2, 3, 255]),
                    ..Default::default()
                },
            );
        h.run_steps(3);
        // The current color is listed although no palette contains it.
        for hex in ["#010203", "#00FF00", "#FF0000", "#0000FF"] {
            h.get_by_role_and_label(Role::ColorWell, hex);
        }
        h.get_by_role_and_label(Role::ColorWell, "Fill · Custom color")
            .click();
        h.run_steps(4);
        type_hex(&mut h, "#ABCDEF");
        assert_eq!(h.state().color, Some([0xAB, 0xCD, 0xEF, 255]));
    }

    #[test]
    fn free_choice_works_inside_a_menu_without_closing_it() {
        let mut h = Harness::builder()
            .with_size(vec2(700.0, 800.0))
            .build_ui_state(
                |ui, state: &mut State| {
                    // Like every menu with a color panel, only clicks outside close it.
                    let config =
                        MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
                    let menu = egui::containers::menu::MenuButton::new("Menu").config(config);
                    menu.ui(ui, |ui| {
                        let choice = state.picker().row(ui);
                        state.apply(choice);
                        let (_, choice) = ColorPicker::new("sub", "Border", state.color)
                            .standard(&STANDARD)
                            .well(ui);
                        state.apply(choice);
                    });
                },
                State::default(),
            );
        h.run_steps(2);
        h.get_by_label("Menu").click();
        h.run_steps(4);
        h.get_by_label("Custom color").click();
        h.run_steps(30);
        type_hex(&mut h, "#ABCDEF");
        assert_eq!(h.state().color, Some([0xAB, 0xCD, 0xEF, 255]));
        h.get_by_label("Custom color").click();
        h.run_steps(30);
        h.get_by_label_contains("Border").click();
        h.run_steps(6);
        assert_eq!(
            h.query_all_by_label("Custom color").count(),
            2,
            "The submenu opens next to the menu instead of replacing it"
        );
    }

    fn drag(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(2);
        h.hover_at(to);
        h.run_steps(2);
        h.drop_at(to);
        h.run_steps(3);
    }

    /// The gradient square and the hue slider below it, found by their size.
    fn gradient_rects(h: &Harness<'_, State>) -> (egui::Rect, egui::Rect) {
        let wells = h.ctx.viewport(|viewport| {
            let mut rects: Vec<_> = viewport
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, widgets)| widgets.iter())
                .filter(|widget| widget.sense.senses_drag() && widget.rect.width() > 150.0)
                .map(|widget| widget.rect)
                .collect();
            rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
            rects
        });
        let square = wells
            .iter()
            .position(|rect| rect.height() > 100.0 && rect.height() < 300.0)
            .expect("gradient square");
        (wells[square], wells[square + 1])
    }

    #[test]
    fn a_hue_chosen_for_black_white_or_gray_applies_to_the_next_drag() {
        for color in [[0, 0, 0, 255], [255; 4], [128, 128, 128, 255]] {
            let mut h = well(State {
                color: Some(color),
                ..Default::default()
            });
            let (square, hue) = gradient_rects(&h);
            // Two thirds along the slider is blue.
            let blue = hue.left() + hue.width() * 2.0 / 3.0;
            drag(
                &mut h,
                egui::pos2(hue.left() + 20.0, hue.center().y),
                egui::pos2(blue, hue.center().y),
            );
            assert!(h.state().changes.is_empty(), "the color is still {color:?}");
            drag(
                &mut h,
                square.center(),
                square.right_top() + vec2(-2.0, 2.0),
            );
            let [r, g, b, _] = h.state().color.unwrap();
            assert!(b > 200 && r < 60 && g < 60, "{color:?} became {r},{g},{b}");
            assert_eq!(h.state().changes.len(), 1, "one drag is one edit");
        }
    }

    #[test]
    fn detached_wells_keep_the_panel_outside_their_accessibility_subtree() {
        for in_menu in [false, true] {
            let mut h = Harness::builder()
                .with_size(vec2(500.0, 900.0))
                .build_ui_state(
                    move |ui, state: &mut State| {
                        if in_menu {
                            let config = MenuConfig::new()
                                .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
                            egui::containers::menu::MenuButton::new("Menu")
                                .config(config)
                                .ui(ui, |ui| {
                                    let (_, choice) = state.picker().well(ui);
                                    state.apply(choice);
                                });
                        } else {
                            let (_, choice) = state.picker().well(ui);
                            state.apply(choice);
                        }
                    },
                    State::default(),
                );
            crate::widgets::force_detached_menus(&h.ctx);
            h.run_steps(3);
            if in_menu {
                h.get_by_label("Menu").click();
                h.run_steps(4);
            }
            let well = h.get_by_label("Fill");
            let anchor = well.accesskit_node().id();
            well.click();
            h.run_steps(30);
            for (role, label) in [
                (Role::Button, "Fill · Auto"),
                (Role::TextInput, "Hex code"),
                (Role::ColorWell, "#0000FF"),
            ] {
                let mut parent = h.get_by_role_and_label(role, label).parent();
                while let Some(node) = parent {
                    assert_ne!(node.accesskit_node().id(), anchor, "{label}");
                    parent = node.parent();
                }
            }
            type_hex(&mut h, "#ABCDEF");
            assert_eq!(h.state().color, Some([0xAB, 0xCD, 0xEF, 255]));
        }
    }
}
