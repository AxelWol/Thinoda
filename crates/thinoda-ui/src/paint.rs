//! Craft painters for controls whose input and AccessKit identity belong to Thinoda.

use crate::tokens::Design;
use craft_ui::{
    primitives::{FocusKind, FocusRing, PaintShape, Rule, Surface},
    runtime::env::Direction,
    style::{
        Corners, FocusLook, RuleLook, RuleWidth, State, SurfaceEdge, SurfaceStyle, UiTokens,
        Variant, rgba_color,
    },
};
use egui::{Color32, CornerRadius, Pos2, Rect, Response, Stroke, Ui};

pub(crate) fn surface(
    ui: &Ui,
    rect: Rect,
    radius: CornerRadius,
    corners: Corners,
    fill: Color32,
    edge: SurfaceEdge,
) {
    let style = SurfaceStyle {
        fill,
        radius,
        edge,
        shadow: None,
    };
    ui.painter().extend(Surface::shapes(
        &style,
        None,
        rect,
        corners,
        Direction::Ltr,
        ui.pixels_per_point(),
    ));
}

impl Design {
    pub fn focus_ring(&self, ui: &Ui, rect: Rect, radius: CornerRadius) {
        let look = FocusLook::new(
            Stroke::new(self.tokens.stroke.thick, self.palette.text),
            0.0,
        );
        ui.painter().extend(FocusRing::shapes(
            &look,
            FocusKind::Ring,
            &PaintShape::Rect(rect, radius),
            ui.pixels_per_point(),
        ));
    }

    pub fn divider(&self, ui: &Ui, start: Pos2, end: Pos2) {
        let look = RuleLook {
            color: rgba_color(self.tokens.color.line.divider),
            width: RuleWidth::Hairline,
        };
        ui.painter()
            .extend(Rule::shapes(&look, start, end, ui.pixels_per_point()));
    }

    /// Paint a toolbar action or selectable tab, returning the ink for its content.
    pub fn tool_face(&self, ui: &Ui, rect: Rect, response: &Response, selected: bool) -> Color32 {
        let state = if !response.enabled() {
            State::Disabled
        } else if response.is_pointer_button_down_on() {
            State::Pressed
        } else if response.hovered() {
            State::Hover
        } else {
            State::Rest
        };
        let look = Variant::GHOST.resolve(&self.tokens);
        let radius = UiTokens::corner(self.tokens.shape.radius.control);
        let (fill, edge) = if selected {
            let edge = Stroke::new(self.tokens.stroke.thin, self.palette.selection_edge());
            (self.palette.accent_soft, SurfaceEdge::Border(edge))
        } else {
            (rgba_color(look.fill.get(state)), SurfaceEdge::None)
        };
        if selected || fill != Color32::TRANSPARENT {
            surface(ui, rect, radius, Corners::All, fill, edge);
        }
        if response.enabled() && response.has_focus() {
            self.focus_ring(ui, rect, radius);
        }
        if selected && response.enabled() {
            self.palette.accent_on_soft
        } else {
            rgba_color(look.text.get(state))
        }
    }
}
