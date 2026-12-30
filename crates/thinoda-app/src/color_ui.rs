//! Connects the shared [`ColorPicker`] to document colors, the document theme and the UI
//! language. Every color control of the app is created here.

use std::{hash::Hash, sync::Arc};

use egui::{
    Color32, Context, Response, Ui,
    containers::menu::{MenuButton, MenuConfig},
};
use thinoda_core::{Color, Document, Sheet};
use thinoda_ui::{ColorChoice, ColorLabels, ColorPicker, widgets};

use crate::{
    i18n::t,
    ui::{SWATCHES, detached_menu, detached_menus},
};

fn slot() -> egui::Id {
    egui::Id::unique("thinoda_theme_colors")
}

/// Offer the theme colors of the visible sheet in all pickers drawn afterwards.
pub(crate) fn install_theme_colors(ctx: &Context, sheet: Option<&Sheet>) {
    let colors: Arc<[Color32]> = sheet
        .map(|sheet| thinoda_canvas::theme_swatches(&sheet.theme))
        .unwrap_or_default()
        .into();
    ctx.data_mut(|data| data.insert_temp(slot(), colors));
}

fn rgba(color: Color) -> thinoda_ui::color_picker::Rgba {
    [color.r, color.g, color.b, color.a]
}

/// A choice in document terms: `None` stands for the automatic or absent color.
fn chosen(choice: ColorChoice) -> Option<Color> {
    match choice {
        ColorChoice::Auto => None,
        ColorChoice::Color([r, g, b, a]) => Some(Color::rgba(r, g, b, a)),
    }
}

/// The [`Picker::owner`] of a control for `target` on the visible sheet. Topic and object
/// ids repeat on other sheets and in other documents, so a target alone is not enough.
pub(crate) fn sheet_owner(doc: &Document, target: impl Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique((
        doc.instance_id(),
        doc.active_index(),
        doc.state_id(),
        target,
    ))
}

#[must_use]
pub(crate) struct Picker(ColorPicker<'static>);

/// `key` identifies the control on its surface and `name` is the translated property name.
/// `current` is `None` for an automatic or mixed value.
pub(crate) fn picker(ui: &Ui, key: &'static str, name: &str, current: Option<Color>) -> Picker {
    let theme = ui
        .data(|data| data.get_temp::<Arc<[Color32]>>(slot()))
        .unwrap_or_default();
    Picker(
        ColorPicker::new((key, name), name, current.map(rgba))
            .labels(ColorLabels {
                theme: t("Theme colors"),
                standard: t("Standard colors"),
                custom: t("Custom color"),
                hex: t("Hex code"),
                invalid: t("Invalid color"),
                mixed: t("Mixed"),
            })
            .standard(&SWATCHES)
            .theme(theme),
    )
}

impl Picker {
    /// What is edited, usually a [`sheet_owner`]; a pending edit is dropped when it changes.
    pub(crate) fn owner(self, owner: impl Hash + std::fmt::Debug) -> Self {
        Self(self.0.owner(owner))
    }

    /// The visible color while the value itself is automatic.
    pub(crate) fn start(self, color: Color) -> Self {
        Self(self.0.start(rgba(color)))
    }

    /// Offer to remove the color; `label` is an English key such as "Auto" or "None".
    pub(crate) fn auto(self, label: &'static str, selected: bool) -> Self {
        Self(self.0.auto(t(label), selected))
    }

    /// The well's text when the property has no color at all.
    pub(crate) fn empty(self, label: &'static str) -> Self {
        Self(self.0.empty(t(label)))
    }

    pub(crate) fn opaque(self) -> Self {
        Self(self.0.opaque())
    }

    /// For app colors that do not belong to a document.
    pub(crate) fn without_theme(self) -> Self {
        Self(self.0.theme(Arc::default()))
    }

    pub(crate) fn named_swatches(self) -> Self {
        Self(self.0.named_swatches())
    }

    pub(crate) fn row(self, ui: &mut Ui) -> Option<Option<Color>> {
        self.0.row(ui).map(chosen)
    }

    pub(crate) fn panel(self, ui: &mut Ui) -> Option<Option<Color>> {
        self.0.panel(ui).map(chosen)
    }

    /// A text button that opens the panel, for toolbars that name their properties. Only
    /// clicks outside close it: hex field and gradient need several clicks.
    pub(crate) fn menu(self, ui: &mut Ui, label: &str) -> (Response, Option<Option<Color>>) {
        let mut picked = None;
        let panel = |ui: &mut Ui| {
            ui.set_width(232.0);
            picked = self.panel(ui);
        };
        let mut button = MenuButton::new(label).config(
            MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        );
        if !widgets::touch_activation_allowed(ui.ctx()) {
            button.button = button.button.sense(egui::Sense::hover());
        }
        let response = if detached_menus(ui.ctx()) {
            let response = ui.add(button.button);
            detached_menu(ui, response, panel).response
        } else {
            button.ui(ui, |ui| crate::ui::scroll_menu(ui, panel)).0
        };
        (response, picked)
    }

    pub(crate) fn well(self, ui: &mut Ui) -> (Response, Option<Option<Color>>) {
        let (response, choice) = self.0.well(ui);
        (response, choice.map(chosen))
    }
}

/// In a menu the well is an entry that already shows its name.
fn captioned<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    if egui::containers::menu::is_in_menu(ui) {
        add(ui)
    } else {
        widgets::property_row(ui, name, add)
    }
}

/// A captioned color well for forms. Returns whether `color` changed.
pub(crate) fn color_field(
    ui: &mut Ui,
    key: &'static str,
    name: &str,
    owner: impl Hash + std::fmt::Debug,
    color: &mut Color,
) -> bool {
    let picked = captioned(ui, name, |ui| {
        picker(ui, key, name, Some(*color)).owner(owner).well(ui).1
    });
    if let Some(Some(value)) = picked {
        *color = value;
        return true;
    }
    false
}

/// Like [`color_field`] with an automatic value named by the English key `automatic`;
/// `fallback` is the color it currently shows.
pub(crate) fn optional_color_field(
    ui: &mut Ui,
    key: &'static str,
    name: &str,
    owner: impl Hash + std::fmt::Debug,
    color: &mut Option<Color>,
    fallback: Color,
    automatic: &'static str,
) -> bool {
    let picked = captioned(ui, name, |ui| {
        picker(ui, key, name, *color)
            .owner(owner)
            .start(color.unwrap_or(fallback))
            .auto(automatic, color.is_none())
            .well(ui)
            .1
    });
    if let Some(value) = picked {
        *color = value;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use egui::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    use super::*;

    #[test]
    fn detached_color_menus_keep_the_panel_outside_their_accessibility_subtree() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(500.0, 900.0))
            .build_ui_state(
                |ui, state: &mut Option<Color>| {
                    if let (_, Some(color)) = picker(ui, "test", "Fill", *state).menu(ui, "Fill") {
                        *state = color;
                    }
                },
                None,
            );
        crate::ui::force_detached_menus(&h.ctx);
        h.run_steps(3);
        let anchor = h.get_by_role_and_label(Role::Button, "Fill");
        let id = anchor.accesskit_node().id();
        anchor.click();
        h.run_steps(5);
        let hex = SWATCHES[0].to_hex();
        let label = hex[..7].to_uppercase();
        let swatch = h.get_by_role_and_label(Role::ColorWell, &label);
        let mut parent = swatch.parent();
        while let Some(node) = parent {
            assert_ne!(node.accesskit_node().id(), id);
            parent = node.parent();
        }
        swatch.click();
        h.run_steps(3);
        assert_eq!(*h.state(), Some(crate::ui::to_color(SWATCHES[0])));
    }
}
