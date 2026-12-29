//! The one button of the header and the status bar.
//!
//! Every control of a bar has the same height, icon size, text size, corner and states:
//! quiet at rest, tinted on hover, accented while selected or while its menu is open. An
//! icon, a label and a menu arrow are only contents, never a different kind of button.

use std::sync::Arc;

use egui::{
    Align2, FontId, Galley, Popup, Pos2, Response, Role, Sense, TextWrapMode, Ui, WidgetInfo,
    WidgetText, vec2,
};

use crate::{
    icons,
    tokens::{Design, Tokens},
    widgets::touch_activation_allowed,
};

/// The metrics shared by all controls of one bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// Studio header with touch-sized targets.
    Header,
    /// Classic, denser header.
    Toolbar,
    /// Status bar.
    Status,
}

impl Bar {
    pub const fn height(self) -> f32 {
        match self {
            Self::Header => 44.0,
            Self::Toolbar => Tokens::ICON_BUTTON,
            Self::Status => 24.0,
        }
    }

    /// [`Self::height`], or a height that fingers hit on phones and tablets.
    pub fn height_in(self, ctx: &egui::Context) -> f32 {
        if !crate::widgets::touch_device(ctx) {
            return self.height();
        }
        match self {
            Self::Header => 44.0,
            Self::Toolbar => 40.0,
            Self::Status => 36.0,
        }
    }

    pub const fn icon(self) -> f32 {
        match self {
            Self::Header | Self::Toolbar => icons::SIZE_TOOLBAR,
            Self::Status => icons::SIZE_SMALL,
        }
    }

    pub const fn text(self) -> f32 {
        match self {
            Self::Header => 14.0,
            Self::Toolbar | Self::Status => 13.0,
        }
    }

    const fn padding(self) -> f32 {
        match self {
            Self::Header => 12.0,
            Self::Toolbar | Self::Status => 8.0,
        }
    }

    const fn gap(self) -> f32 {
        match self {
            Self::Header => 8.0,
            Self::Toolbar | Self::Status => 4.0,
        }
    }

    /// Status text that is not a control, on the same baseline and in the same size.
    pub fn label(self, ui: &mut Ui, text: impl Into<String>) -> Response {
        let color = Design::of(ui.ctx()).palette.text_muted;
        ui.add(
            egui::Label::new(egui::RichText::new(text).size(self.text()).color(color))
                .wrap_mode(TextWrapMode::Extend),
        )
    }

    /// Like [`Self::label`], shortened with an ellipsis (and a tooltip) beyond `width`.
    pub fn label_within(self, ui: &mut Ui, text: impl Into<String>, width: f32) -> Response {
        let color = Design::of(ui.ctx()).palette.text_muted;
        ui.scope(|ui| {
            ui.set_max_width(width);
            ui.add(
                egui::Label::new(egui::RichText::new(text).size(self.text()).color(color))
                    .truncate(),
            )
        })
        .inner
    }

    /// A short rule between groups of controls, never taller than the controls.
    pub fn divider(self, ui: &mut Ui) {
        let design = Design::of(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(9.0, self.height_in(ui.ctx())), Sense::hover());
        let rect = rect.shrink2(vec2(0.0, self.height_in(ui.ctx()) * 0.2));
        design.divider(ui, rect.center_top(), rect.center_bottom());
    }
}

/// A button described by its contents. `name` is its accessible name and default tooltip.
#[derive(Clone, Debug)]
pub struct BarButton<'a> {
    name: &'a str,
    icon: Option<&'a str>,
    text: Option<&'a str>,
    hint: Option<&'a str>,
    selected: Option<bool>,
    menu: bool,
    arrow: bool,
    max_width: f32,
}

impl<'a> BarButton<'a> {
    pub fn icon(icon: &'a str, name: &'a str) -> Self {
        Self {
            name,
            icon: Some(icon),
            text: None,
            hint: None,
            selected: None,
            menu: false,
            arrow: true,
            max_width: f32::INFINITY,
        }
    }

    pub fn text(text: &'a str, name: &'a str) -> Self {
        Self {
            icon: None,
            text: Some(text),
            ..Self::icon("", name)
        }
    }

    /// Show a label next to the icon.
    pub fn label(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }

    /// Tooltip, if it should say more than the name.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = Some(hint);
        self
    }

    /// Makes the button a toggle or tab with an accented state.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Mark the button as opening a menu: it gets an arrow next to a label and stays
    /// accented while the menu is open.
    pub fn menu(mut self) -> Self {
        self.menu = true;
        self
    }

    /// An entry of a menu bar: like [`Self::menu`], without the arrow.
    pub fn menu_bar(mut self) -> Self {
        self.menu = true;
        self.arrow = false;
        self
    }

    /// Truncate the label instead of growing beyond `width`.
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = width;
        self
    }

    fn arrow(&self) -> bool {
        self.menu && self.arrow && self.text.is_some()
    }

    /// Everything but the text: padding, icon, menu arrow and the gaps between them.
    fn fixed_width(&self, bar: Bar) -> f32 {
        let icon = if self.icon.is_some() { bar.icon() } else { 0.0 };
        let arrow = if self.arrow() { icons::SIZE_SMALL } else { 0.0 };
        let gaps = f32::from(self.icon.is_some() && self.text.is_some()) + f32::from(self.arrow());
        2.0 * bar.padding() + icon + arrow + bar.gap() * gaps
    }

    fn galley(&self, ui: &Ui, bar: Bar) -> Option<Arc<Galley>> {
        self.text.map(|text| {
            WidgetText::from(egui::RichText::new(text).size(bar.text())).into_galley(
                ui,
                Some(TextWrapMode::Truncate),
                (self.max_width - self.fixed_width(bar)).max(0.0),
                egui::TextStyle::Button,
            )
        })
    }

    fn width_of(&self, ui: &Ui, text: Option<&Galley>, bar: Bar) -> f32 {
        let height = bar.height_in(ui.ctx());
        text.map_or(height, |text| {
            (self.fixed_width(bar) + text.size().x.ceil()).max(height)
        })
        .min(self.max_width)
    }

    /// The width [`Self::show`] will use, to plan a row before drawing it.
    pub fn width(&self, ui: &Ui, bar: Bar) -> f32 {
        self.width_of(ui, self.galley(ui, bar).as_deref(), bar)
    }

    pub fn show(self, ui: &mut Ui, bar: Bar) -> Response {
        let arrow = self.arrow();
        let text = self.galley(ui, bar);
        let width = self.width_of(ui, text.as_deref(), bar);
        // A rejected touch gesture must not open a menu either.
        let sense = if self.menu && !touch_activation_allowed(ui.ctx()) {
            Sense::hover()
        } else {
            Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, bar.height_in(ui.ctx())), sense);
        let enabled = ui.is_enabled();
        response.widget_info(|| match self.selected {
            Some(selected) => WidgetInfo::selected(Role::Button, enabled, selected, self.name),
            None => WidgetInfo::labeled(Role::Button, enabled, self.name),
        });
        if ui.is_rect_visible(rect) {
            let open =
                self.menu && Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
            let ink = Design::of(ui.ctx()).tool_face(
                ui,
                rect,
                &response,
                open || self.selected == Some(true),
            );
            let glyph = |center: Pos2, symbol: &str, size: f32| {
                if crate::fonts::ensure_icon_symbol(ui.ctx(), symbol) {
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        symbol,
                        FontId::proportional(size),
                        ink,
                    );
                }
            };
            match (&text, self.icon) {
                (None, Some(icon)) => glyph(rect.center(), icon, bar.icon()),
                (Some(text), icon) => {
                    let mut left = rect.left() + bar.padding();
                    let middle = rect.center().y;
                    if let Some(icon) = icon {
                        glyph(
                            egui::pos2(left + bar.icon() / 2.0, middle),
                            icon,
                            bar.icon(),
                        );
                        left += bar.icon() + bar.gap();
                    }
                    if self.icon.is_none() && !arrow {
                        left = rect.center().x - text.size().x / 2.0;
                    }
                    ui.painter().galley(
                        egui::pos2(left, middle - text.size().y / 2.0),
                        text.clone(),
                        ink,
                    );
                    if arrow {
                        let x = rect.right() - bar.padding() - icons::SIZE_SMALL / 2.0;
                        glyph(
                            egui::pos2(x, middle),
                            icons::CHEVRON_DOWN,
                            icons::SIZE_SMALL,
                        );
                    }
                }
                (None, None) => {}
            }
        }
        let elided = text.is_some_and(|text| text.elided);
        match self.hint {
            Some(hint) => response.on_hover_text(hint),
            None if self.text.is_none() || elided || self.text != Some(self.name) => {
                response.on_hover_text(self.name)
            }
            None => response,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    const BARS: [Bar; 3] = [Bar::Header, Bar::Toolbar, Bar::Status];

    #[test]
    fn long_status_text_is_shortened_within_its_room() {
        let mut h = Harness::builder()
            .with_size(vec2(400.0, 60.0))
            .build_ui(|ui| {
                ui.horizontal(|ui| {
                    Bar::Status.label_within(ui, "Not saved yet", 200.0);
                    Bar::Status.label_within(ui, "A long message about unsaved changes", 90.0);
                });
            });
        h.run_steps(2);
        let short = h.get_by_role_and_label(Role::Label, "Not saved yet").rect();
        let long = h
            .get_by_role_and_label(Role::Label, "A long message about unsaved changes")
            .rect();
        assert!(short.width() > 50.0 && short.width() < 200.0, "{short:?}");
        assert!(long.width() <= 90.5, "{long:?}");
        assert!((short.center().y - long.center().y).abs() < 0.6);
    }

    /// The painted extent of every icon must share the center line of the bar.
    #[test]
    fn icons_are_painted_on_the_center_line() {
        for bar in BARS {
            let mut h = Harness::builder()
                .with_size(vec2(200.0, 60.0))
                .build_ui(move |ui| {
                    ui.horizontal(|ui| {
                        // These glyphs are symmetric within their square.
                        for icon in [icons::MENU, icons::ADD, icons::CLOSE] {
                            BarButton::icon(icon, icon).show(ui, bar);
                        }
                    });
                });
            h.run_steps(3);
            let mut checked = 0;
            for shape in &h.output().shapes {
                let egui::Shape::Text(text) = &shape.shape else {
                    continue;
                };
                let button = h
                    .get_by_role_and_label(Role::Button, text.galley.text())
                    .rect();
                let ink = text.galley.mesh_bounds.translate(text.pos.to_vec2());
                assert!(
                    (ink.center().y - button.center().y).abs() <= 1.0,
                    "{bar:?}: icon {ink:?} in {button:?}"
                );
                checked += 1;
            }
            assert_eq!(checked, 3);
        }
    }

    #[test]
    fn every_kind_of_button_has_the_height_and_center_of_its_bar() {
        for bar in BARS {
            for dark in [false, true] {
                let mut h = Harness::builder()
                    .with_size(vec2(900.0, 60.0))
                    .build_ui(move |ui| {
                        ui.ctx().set_visuals(if dark {
                            egui::Visuals::dark()
                        } else {
                            egui::Visuals::light()
                        });
                        ui.horizontal_centered(|ui| {
                            for button in [
                                BarButton::icon(icons::UNDO, "Icon"),
                                BarButton::icon(icons::MENU, "Icon menu").menu(),
                                BarButton::text("100%", "Text"),
                                BarButton::text("100%", "Text menu").menu(),
                                BarButton::icon(icons::MAP, "Labeled").label("Map"),
                                BarButton::icon(icons::EXPORT, "Labeled menu")
                                    .label("Export")
                                    .menu(),
                                BarButton::icon(icons::FORMAT, "Selected").selected(true),
                            ] {
                                let planned = button.width(ui, bar);
                                let response = button.show(ui, bar);
                                assert_eq!(response.rect.width(), planned);
                            }
                            ui.add_enabled_ui(false, |ui| {
                                BarButton::icon(icons::REDO, "Disabled").show(ui, bar)
                            });
                            bar.divider(ui);
                            bar.label(ui, "Saved");
                        });
                    });
                h.run_steps(3);
                let center = h
                    .get_by_role_and_label(Role::Button, "Icon")
                    .rect()
                    .center()
                    .y;
                for name in [
                    "Icon",
                    "Icon menu",
                    "Text",
                    "Text menu",
                    "Labeled",
                    "Labeled menu",
                    "Selected",
                    "Disabled",
                ] {
                    let rect = h.get_by_role_and_label(Role::Button, name).rect();
                    assert!((rect.height() - bar.height()).abs() < 0.1, "{bar:?} {name}");
                    assert!((rect.center().y - center).abs() < 0.6, "{bar:?} {name}");
                }
                for name in ["Icon", "Icon menu", "Selected"] {
                    let rect = h.get_by_role_and_label(Role::Button, name).rect();
                    assert!((rect.width() - bar.height()).abs() < 0.1, "square: {name}");
                }
                let label = h.get_by_role_and_label(Role::Label, "Saved").rect();
                assert!(
                    (label.center().y - center).abs() <= 1.0,
                    "{bar:?}: {label:?}"
                );
                assert!(
                    h.get_by_role_and_label(Role::Button, "Disabled")
                        .accesskit_node()
                        .is_disabled()
                );
                assert_eq!(
                    h.get_by_role_and_label(Role::Button, "Selected")
                        .accesskit_node()
                        .toggled(),
                    Some(egui::accesskit::Toggled::True)
                );
            }
        }
    }

    #[test]
    fn long_labels_are_truncated_to_the_given_width() {
        let mut h = Harness::new_ui(|ui| {
            BarButton::text("A document title that is far too long", "Files")
                .menu()
                .max_width(120.0)
                .show(ui, Bar::Header);
        });
        h.run_steps(2);
        let rect = h.get_by_role_and_label(Role::Button, "Files").rect();
        assert!(rect.width() <= 120.0, "{rect:?}");
    }

    #[test]
    fn menu_opens_with_pointer_and_keyboard() {
        for keyboard in [false, true] {
            let mut h = Harness::new_ui(|ui| {
                let response = BarButton::icon(icons::EXPORT, "Export")
                    .menu()
                    .show(ui, Bar::Status);
                Popup::menu(&response).show(|ui| ui.label("Content"));
            });
            h.run_steps(2);
            assert!(h.query_by_label("Content").is_none());
            if keyboard {
                h.get_by_role_and_label(Role::Button, "Export").focus();
                h.run_steps(2);
                h.key_press(egui::Key::Enter);
            } else {
                h.get_by_role_and_label(Role::Button, "Export").click();
            }
            h.run_steps(3);
            h.get_by_label("Content");
        }
    }
}
