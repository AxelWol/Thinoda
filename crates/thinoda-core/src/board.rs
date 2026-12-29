//! Freeform board model: root modes, the canvas object layer (shapes, ink and free
//! connectors), cards on floating topics, limits and the editing helpers used by
//! the board UI. See `docs/FREEFORM.md`.
//!
//! Every new field defaults to the legacy behaviour and is skipped when serialising
//! default values, so maps without board content serialise byte-identically.

use crate::geometry::{Color, Rect, Vec2};
use crate::model::{PresentationSource, Sheet, Topic, TopicId, ZoneId, id_type, valid_position};
use crate::scene_hierarchy::{SceneHierarchy, SceneStructure};
pub use crate::shape_style::{FillPattern, ShapeDash, ShapeGradient};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

id_type!(CanvasObjectId);
id_type!(CanvasGroupId);

/// Objects per sheet.
pub const MAX_CANVAS_OBJECTS: usize = 20_000;
/// Groups per sheet (a group needs at least two board members).
pub const MAX_CANVAS_GROUPS: usize = MAX_CANVAS_OBJECTS / 2;
/// Cards with explicit grouping or locking state per sheet.
pub const MAX_CARD_STATES: usize = MAX_CANVAS_OBJECTS;
/// Points of one ink stroke.
pub const MAX_STROKE_POINTS: usize = 20_000;
/// Ink points of all strokes of a sheet.
pub const MAX_TOTAL_INK_POINTS: usize = 2_000_000;
/// Explicit bend or control points of one connector.
pub const MAX_CONNECTOR_WAYPOINTS: usize = 1_024;
/// Explicit connector points across one sheet.
pub const MAX_TOTAL_CONNECTOR_WAYPOINTS: usize = 200_000;
/// Absolute limit for board coordinates and sizes.
pub const MAX_BOARD_COORDINATE: f32 = 1_000_000.0;
/// Characters of a shape/connector label or an alt text.
pub const MAX_BOARD_TEXT_CHARS: usize = 10_000;
/// Canvas font size for shape, connector and relationship labels at normal zoom.
pub const CANVAS_LABEL_FONT_SIZE: f32 = 12.0;
pub const MIN_STROKE_WIDTH: f32 = 0.1;
pub const MAX_STROKE_WIDTH: f32 = 200.0;
/// draw.io marker size in board units, before adding the stroke width.
pub const DEFAULT_CONNECTOR_MARKER_SIZE: f32 = 6.0;

/// Length of the legacy (marker-less) arrowhead in sheet units; it grows with the line so
/// thick connectors keep a visible tip in every renderer.
pub fn legacy_arrow_size(width: f32) -> f32 {
    6.0 + width.max(0.0) * 2.0
}
pub const MAX_CONNECTOR_MARKER_SIZE: f32 = 999.0;
pub const MIN_GRID_SIZE: f32 = 4.0;
pub const MAX_GRID_SIZE: f32 = 512.0;
pub const DEFAULT_GRID_SIZE: f32 = 24.0;
/// Smallest card edge in map units.
pub const MIN_CARD_SIZE: f32 = 16.0;

/// Whether the sheet shows its central topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SheetRootMode {
    #[default]
    Central,
    /// The root is an empty, invisible anchor; content lives in floating trees.
    Hidden,
}

impl SheetRootMode {
    pub fn is_central(&self) -> bool {
        *self == SheetRootMode::Central
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GridKind {
    #[default]
    None,
    Dots,
    Lines,
}

/// Per-sheet board preferences.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoardSettings {
    pub grid: GridKind,
    pub grid_size: f32,
    pub snap: bool,
}

impl Default for BoardSettings {
    fn default() -> Self {
        Self {
            grid: GridKind::None,
            grid_size: DEFAULT_GRID_SIZE,
            snap: false,
        }
    }
}

impl BoardSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Paint band of a canvas object relative to the map (tree) layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Band {
    Below,
    #[default]
    Above,
}

impl Band {
    fn is_default(&self) -> bool {
        *self == Band::Above
    }
}

/// Free objects of a sheet. Vec order within a band is the paint order (bottom first).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasLayer {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<CanvasObject>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CanvasGroup>,
    /// Only cards with a group or a direct lock need an entry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_states: Vec<CanvasCardState>,
    #[serde(skip_serializing_if = "SceneStructure::is_empty")]
    pub scene: SceneStructure,
    /// Named layers painted above the implicit base layer, bottom first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<crate::board_layers::BoardLayer>,
}

impl CanvasLayer {
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
            && self.groups.is_empty()
            && self.card_states.is_empty()
            && self.scene.is_empty()
            && self.layers.is_empty()
    }

    pub fn object(&self, id: CanvasObjectId) -> Option<&CanvasObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn object_mut(&mut self, id: CanvasObjectId) -> Option<&mut CanvasObject> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn group(&self, id: CanvasGroupId) -> Option<&CanvasGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn card_state(&self, topic: TopicId) -> Option<&CanvasCardState> {
        self.card_states.iter().find(|state| state.topic == topic)
    }

    /// Object members of `group` in paint order. For cards as well, use
    /// [`Sheet::board_group_members`].
    pub fn group_members(&self, group: CanvasGroupId) -> Vec<CanvasObjectId> {
        self.objects
            .iter()
            .filter(|o| o.group == Some(group))
            .map(|o| o.id)
            .collect()
    }

    /// Object members of the groups containing `ids`, in paint order. Mixed
    /// selections should use [`Sheet::expand_board_selection`] instead.
    pub fn expand_to_groups(&self, ids: &[CanvasObjectId]) -> Vec<CanvasObjectId> {
        let wanted: HashSet<_> = ids.iter().copied().collect();
        let groups: HashSet<_> = self
            .objects
            .iter()
            .filter(|o| wanted.contains(&o.id))
            .filter_map(|o| o.group)
            .collect();
        self.objects
            .iter()
            .filter(|o| wanted.contains(&o.id) || o.group.is_some_and(|g| groups.contains(&g)))
            .map(|o| o.id)
            .collect()
    }

    /// An object is locked directly, through its group or layer, or through scene ancestry.
    pub fn is_locked(&self, id: CanvasObjectId) -> bool {
        let mut cursor = Some(id);
        for _ in 0..=crate::scene_hierarchy::MAX_SCENE_DEPTH {
            let Some(id) = cursor else {
                return false;
            };
            let Some(object) = self.object(id) else {
                return false;
            };
            if object.locked
                || self.is_layer_locked(object.layer)
                || object
                    .group
                    .and_then(|group| self.group(group))
                    .is_some_and(|group| group.locked)
            {
                return true;
            }
            cursor = self.scene.parents.get(&id).copied();
        }
        true
    }

    /// Total number of stored ink points.
    pub fn ink_point_count(&self) -> usize {
        self.objects
            .iter()
            .map(|o| match &o.kind {
                CanvasObjectKind::Ink(ink) => ink.points.len(),
                _ => 0,
            })
            .sum()
    }

    /// Total number of explicit connector points.
    pub fn connector_waypoint_count(&self) -> usize {
        self.objects
            .iter()
            .map(|o| match &o.kind {
                CanvasObjectKind::Connector(connector) => connector.waypoints.len(),
                _ => 0,
            })
            .sum()
    }

    /// Whether this layer needs waypoint-aware persistence.
    pub fn has_connector_waypoints(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c) if !c.waypoints.is_empty())
        })
    }

    /// Whether this layer needs fixed-connector-port-aware persistence.
    pub fn has_fixed_connector_ports(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.from_port.is_some() || c.to_port.is_some())
        })
    }

    /// Whether this layer needs marker-aware persistence.
    pub fn has_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.start_marker.is_some() || c.end_marker.is_some())
        })
    }

    /// Whether this layer needs the extended connector-marker format.
    pub fn has_extended_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind.requires_extended_format()))
        })
    }

    /// Whether this layer needs marker-size-aware persistence.
    pub fn has_connector_marker_sizes(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.start_marker_size.is_some() || c.end_marker_size.is_some())
        })
    }

    /// Whether this layer needs marker-fill-aware persistence.
    pub fn has_connector_marker_fills(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.start_marker_unfilled || c.end_marker_unfilled)
        })
    }

    /// Whether this layer needs diamond-marker-aware persistence.
    pub fn has_diamond_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind.is_diamond()))
        })
    }

    /// Whether this layer needs oval-marker-aware persistence.
    pub fn has_oval_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind == ConnectorMarkerKind::Oval))
        })
    }

    /// Whether this layer needs half-circle-marker-aware persistence.
    pub fn has_half_circle_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind == ConnectorMarkerKind::HalfCircle))
        })
    }

    /// Whether this layer needs bar-marker-aware persistence.
    pub fn has_bar_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind.is_bar()))
        })
    }

    /// Whether this layer needs draw.io marker-library-aware persistence.
    pub fn has_library_connector_markers(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if [c.start_marker, c.end_marker].into_iter().flatten()
                    .any(|marker| marker.kind.requires_marker_library_format()))
        })
    }

    /// Whether this layer needs line-jump-aware persistence.
    pub fn has_connector_line_jumps(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c) if c.line_jumps.is_some())
        })
    }

    /// Whether this layer needs draw.io edge-route-aware persistence.
    pub fn has_drawio_edge_routes(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.route.is_drawio_edge_style() && !c.route.is_segment_or_isometric())
        })
    }

    /// Whether this layer needs connector edge-shape-aware persistence.
    pub fn has_connector_edge_shapes(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c) if c.edge_shape.is_some())
        })
    }

    /// Whether this layer needs connector-label-aware persistence.
    pub fn has_connector_labels(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c) if c.has_positioned_labels())
        })
    }

    /// Whether this layer needs draw.io segment-route-aware persistence.
    pub fn has_drawio_segment_routes(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(&object.kind, CanvasObjectKind::Connector(c)
                if c.route.is_segment_or_isometric())
        })
    }

    /// Whether this layer needs adjustable-corner-aware persistence.
    pub fn has_shape_rounding(&self) -> bool {
        self.objects.iter().any(|object| object.rounding.is_some())
    }

    /// Whether this layer needs standard draw.io rectangle rounding.
    pub fn has_drawio_rectangle_rounding(&self) -> bool {
        self.objects.iter().any(|object| {
            object
                .rounding
                .is_some_and(|rounding| rounding.is_standard())
        })
    }

    /// Whether this layer needs partial-rectangle-aware persistence.
    pub fn has_rectangle_sides(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.rectangle_sides.is_some())
    }

    /// Whether this layer needs double-ellipse-aware persistence.
    pub fn has_double_ellipses(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(
                object.kind,
                CanvasObjectKind::Shape {
                    shape: ShapeKind::DoubleEllipse,
                    ..
                }
            ) || object.double_ellipse_margin.is_some()
        })
    }

    /// Whether this layer needs final-state-aware persistence.
    pub fn has_final_states(&self) -> bool {
        self.objects.iter().any(|object| {
            matches!(
                object.kind,
                CanvasObjectKind::Shape {
                    shape: ShapeKind::FinalState,
                    ..
                }
            )
        })
    }

    pub fn has_stencils(&self) -> bool {
        self.objects.iter().any(|object| object.stencil.is_some())
    }

    pub fn has_smart_objects(&self) -> bool {
        self.objects.iter().any(|object| object.smart.is_some())
    }

    pub fn has_drawio_passthrough(&self) -> bool {
        self.objects.iter().any(|object| object.drawio.is_some())
            || self
                .groups
                .iter()
                .any(|group| group.drawio_source_id.is_some())
    }

    /// Whether this layer needs object-data-aware persistence.
    pub fn has_object_data(&self) -> bool {
        self.objects.iter().any(|object| object.data.is_some())
    }

    /// Whether this layer needs shape-style-aware persistence.
    pub fn has_shape_styles(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.style.has_shape_style_effects())
    }

    /// Whether this layer needs label-style-aware persistence.
    pub fn has_label_styles(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.label_style.is_some())
    }

    /// Whether an object has inline label formatting.
    pub fn has_rich_labels(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.label_rich_text.is_some())
    }

    /// Whether a board object label carries syntax metadata.
    pub fn has_text_markup(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.label_syntax.is_some())
    }

    /// Whether a connector has inline formatting on its primary label.
    pub fn has_rich_connector_labels(&self) -> bool {
        self.objects
            .iter()
            .any(|object| object.is_connector() && object.label_rich_text.is_some())
    }

    /// Whether an additional connector label has inline formatting.
    pub fn has_rich_extra_connector_labels(&self) -> bool {
        self.objects.iter().any(|object| match &object.kind {
            CanvasObjectKind::Connector(connector) => connector
                .extra_labels
                .iter()
                .any(|label| label.rich_text.is_some()),
            _ => false,
        })
    }
}

/// A board group; groups are flat (no nesting, so no cycles).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasGroup {
    pub id: CanvasGroupId,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Imported draw.io group identity; cleared when the group is copied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio_source_id: Option<String>,
}

/// Persistent board state for a floating card topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasCardState {
    pub topic: TopicId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<CanvasGroupId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

/// A selectable board item. Only floating topics with card presentation are
/// members; ordinary topics and the hidden central anchor are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoardMember {
    Card(TopicId),
    Object(CanvasObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Color>,
    /// Explicit color for a shape's label; `None` uses the automatic color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    pub stroke_width: f32,
    pub opacity: f32,
    /// Shape-only effects; see [`crate::shape_style`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<ShapeDash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<ShapeGradient>,
    #[serde(skip_serializing_if = "FillPattern::is_solid")]
    pub fill_pattern: FillPattern,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shadow: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub glass: bool,
    /// Mirrors the geometry (not the label text) about the frame centre.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_h: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_v: bool,
}

impl Default for ObjectStyle {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            text_color: None,
            stroke_width: 2.0,
            opacity: 1.0,
            dash: None,
            gradient: None,
            fill_pattern: FillPattern::Solid,
            shadow: false,
            glass: false,
            flip_h: false,
            flip_v: false,
        }
    }
}

impl ObjectStyle {
    /// Whether any shape-only effect is set.
    pub fn has_shape_style_effects(&self) -> bool {
        self.dash.is_some()
            || self.gradient.is_some()
            || !self.fill_pattern.is_solid()
            || self.shadow
            || self.glass
            || self.flip_h
            || self.flip_v
    }

    /// Whether the geometry is mirrored.
    pub fn is_flipped(&self) -> bool {
        self.flip_h || self.flip_v
    }

    /// Width used for a shape's automatic outline when neither color is set.
    pub fn effective_shape_stroke_width(&self) -> f32 {
        if self.stroke.is_none() && self.fill.is_none() {
            2.0
        } else {
            self.stroke_width
        }
    }
}

/// Supported draw.io rounded-rectangle identities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DrawioRectangleStencil {
    Mockup,
    Forms,
    Containers,
    Misc,
    Graphics,
    Text,
    Ios,
    Standard,
}

/// The interpretation of the radius in a rounded draw.io rectangle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeRoundingMode {
    /// The absolute integer radius used by legacy mockup stencils.
    #[default]
    Stencil,
    /// The percentage of the shorter side used by a standard rectangle.
    Relative,
    /// The diameter in drawing units used by a standard rectangle.
    AbsoluteArc,
}

impl ShapeRoundingMode {
    fn is_stencil(&self) -> bool {
        *self == Self::Stencil
    }
}

/// Rounded-rectangle parameters and their draw.io shape identity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeRounding {
    /// A stencil radius or the standard rectangle's `arcSize`.
    pub radius: f32,
    pub stencil: DrawioRectangleStencil,
    #[serde(default, skip_serializing_if = "ShapeRoundingMode::is_stencil")]
    pub mode: ShapeRoundingMode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rounded_perimeter: bool,
}

impl Default for ShapeRounding {
    fn default() -> Self {
        Self {
            radius: 0.0,
            stencil: DrawioRectangleStencil::Mockup,
            mode: ShapeRoundingMode::Stencil,
            rounded_perimeter: false,
        }
    }
}

impl ShapeRounding {
    pub fn is_standard(self) -> bool {
        self.stencil == DrawioRectangleStencil::Standard
    }

    /// Radius before any per-axis SVG clamping.
    pub fn radius_for_rect(self, rect: Rect) -> f32 {
        match self.mode {
            ShapeRoundingMode::Stencil => self.radius,
            ShapeRoundingMode::Relative => rect.size.x.min(rect.size.y) * self.radius / 100.0,
            ShapeRoundingMode::AbsoluteArc => (self.radius / 2.0)
                .min(rect.size.x / 2.0)
                .min(rect.size.y / 2.0),
        }
    }
}

/// Visible outline sides of a draw.io partial rectangle, before rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectangleSides {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
}

impl Default for RectangleSides {
    fn default() -> Self {
        Self {
            top: true,
            right: true,
            bottom: true,
            left: true,
        }
    }
}

impl RectangleSides {
    /// The sides as painted after mirroring the frame.
    pub fn flipped(self, flip_h: bool, flip_v: bool) -> Self {
        let (left, right) = if flip_h {
            (self.right, self.left)
        } else {
            (self.left, self.right)
        };
        let (top, bottom) = if flip_v {
            (self.bottom, self.top)
        } else {
            (self.top, self.bottom)
        };
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

/// One connected sequence of visible rectangle sides.
#[derive(Debug, Clone, PartialEq)]
pub struct RectangleSidePath {
    pub points: Vec<Vec2>,
}

/// Visible outline paths in sheet coordinates, in draw.io's paint order.
/// Its outline returns to the start without closing the path, which matters
/// when a rectangle has a zero-width or zero-height frame.
pub fn rectangle_side_paths(
    rect: Rect,
    rotation: f32,
    sides: RectangleSides,
) -> Vec<RectangleSidePath> {
    let corners = rotated_corners(rect, rotation);
    let visible = [sides.top, sides.right, sides.bottom, sides.left];
    let mut paths = Vec::new();
    let mut points = Vec::new();
    for (side, is_visible) in visible.into_iter().enumerate() {
        if is_visible {
            if points.is_empty() {
                points.push(corners[side]);
            }
            points.push(corners[(side + 1) % 4]);
        } else if !points.is_empty() {
            paths.push(RectangleSidePath {
                points: std::mem::take(&mut points),
            });
        }
    }
    if !points.is_empty() {
        paths.push(RectangleSidePath { points });
    }
    paths
}

/// A free object on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasObject {
    pub id: CanvasObjectId,
    pub kind: CanvasObjectKind,
    /// Axis-aligned, unrotated frame in sheet coordinates.
    pub rect: Rect,
    /// Degrees clockwise around the frame centre, normalised to `[0, 360)`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f32,
    #[serde(default, skip_serializing_if = "Band::is_default")]
    pub band: Band,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<CanvasGroupId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Accessibility description.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alt_text: String,
    #[serde(default)]
    pub style: ObjectStyle,
    /// Optional corner parameters for an imported draw.io rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<ShapeRounding>,
    /// Optional per-side outline for an imported draw.io partial rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rectangle_sides: Option<RectangleSides>,
    /// Explicit inset of a double ellipse's inner outline; `None` uses the automatic inset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_ellipse_margin: Option<f32>,
    /// Data-defined drawing of a shape; `kind`'s shape is the legacy fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stencil: Option<crate::stencil_object::StencilRef>,
    /// Data-bound chart or timeline instance; `kind` remains the legacy fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<crate::smart_object::SmartObjectRef>,
    /// Imported draw.io data without a Thinoda field, kept for round trips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio: Option<std::sync::Arc<crate::drawio_passthrough::DrawioCellPassthrough>>,
    /// Link, tags, custom properties and the placeholder flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<std::sync::Arc<crate::object_data::ObjectData>>,
    /// Named layer of the object; `None` is the base layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<crate::board_layers::BoardLayerId>,
    /// Shape label text style; `None` is the default label style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_style: Option<std::sync::Arc<crate::label_style::LabelStyle>>,
    /// Inline formatting in the shape or primary connector label, indexed by Unicode scalars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_rich_text: Option<std::sync::Arc<crate::rich_text::InlineText>>,
    /// Optional syntax metadata; the object label remains the single source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_syntax: Option<crate::markup::MarkupSyntax>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl CanvasObject {
    /// Visible label text: the markup projection when `label_syntax` is valid,
    /// the stored label otherwise. Used for accessible names.
    pub fn display_label(&self) -> std::borrow::Cow<'_, str> {
        crate::model::label_display_text(self.label(), self.label_syntax.as_ref())
    }

    /// New object with default style in the `Above` band; the id is assigned on insertion.
    pub fn new(kind: CanvasObjectKind, rect: Rect) -> Self {
        Self {
            id: CanvasObjectId(0),
            kind,
            rect,
            rotation: 0.0,
            band: Band::Above,
            group: None,
            locked: false,
            alt_text: String::new(),
            style: ObjectStyle::default(),
            rounding: None,
            rectangle_sides: None,
            double_ellipse_margin: None,
            stencil: None,
            smart: None,
            drawio: None,
            data: None,
            layer: None,
            label_style: None,
            label_rich_text: None,
            label_syntax: None,
        }
    }

    /// Shape with the given label.
    pub fn shape(shape: ShapeKind, rect: Rect) -> Self {
        let mut object = Self::new(
            CanvasObjectKind::Shape {
                shape,
                label: String::new(),
            },
            rect,
        );
        if shape == ShapeKind::FinalState {
            object.style.fill = Some(Color::BLACK);
            object.style.stroke = Some(Color::BLACK);
        }
        object
    }

    /// Ink stroke; the frame is the bounding box of the points.
    pub fn ink(stroke: InkStroke) -> Self {
        let rect = points_bounds(&stroke.points).unwrap_or_default();
        Self::new(CanvasObjectKind::Ink(stroke), rect)
    }

    /// Free connector; its frame is updated from the endpoints when possible.
    pub fn connector(connector: CanvasConnector) -> Self {
        let rect = connector_bounds(&connector).unwrap_or_default();
        Self::new(CanvasObjectKind::Connector(connector), rect)
    }

    pub fn is_connector(&self) -> bool {
        matches!(self.kind, CanvasObjectKind::Connector(_))
    }

    /// Short text of the object (shape or connector label).
    pub fn label(&self) -> &str {
        match &self.kind {
            CanvasObjectKind::Shape { label, .. } => label,
            CanvasObjectKind::Connector(c) => &c.label,
            CanvasObjectKind::Ink(_) => "",
        }
    }

    /// A list marker is visible even when its paragraph contains no characters.
    pub fn has_label_list(&self) -> bool {
        self.label_rich_text
            .as_deref()
            .is_some_and(|rich| !rich.paragraphs.is_empty())
    }

    /// Changes the label without discarding formatting outside the edited span.
    pub fn set_label(&mut self, text: &str) -> Result<(), String> {
        valid_text(text, "canvas label")?;
        if matches!(self.kind, CanvasObjectKind::Ink(_)) {
            return Err("ink strokes have no label".into());
        }
        let updated = self
            .label_rich_text
            .as_deref()
            .map(|rich| rich.reconcile_label(self.label(), text))
            .transpose()?;
        match &mut self.kind {
            CanvasObjectKind::Shape { label, .. } => *label = text.to_owned(),
            CanvasObjectKind::Connector(connector) => connector.label = text.to_owned(),
            CanvasObjectKind::Ink(_) => unreachable!("checked above"),
        }
        self.label_rich_text = updated
            .filter(|rich| !rich.is_empty())
            .map(std::sync::Arc::new);
        Ok(())
    }

    /// Visible text and equivalent inline styles of a markup primary label,
    /// for exporters that draw styled runs. `None` for plain or rich labels.
    pub fn markup_label_projection(&self) -> Option<(String, crate::rich_text::InlineText)> {
        let syntax = self
            .label_syntax
            .as_ref()
            .filter(|syntax| syntax.validate().is_ok())?;
        if self.label_rich_text.is_some() {
            return None;
        }
        Some(crate::markup::parse(self.label(), syntax.profile).styled_projection())
    }

    /// Atomically changes a label and its explicitly supplied inline formatting.
    pub fn set_label_with_rich_text(
        &mut self,
        text: &str,
        rich: Option<crate::rich_text::InlineText>,
    ) -> Result<(), String> {
        valid_text(text, "canvas label")?;
        if let Some(rich) = &rich {
            rich.validate(text)?;
        }
        match &mut self.kind {
            CanvasObjectKind::Shape { label, .. } => *label = text.to_owned(),
            CanvasObjectKind::Connector(connector) => connector.label = text.to_owned(),
            CanvasObjectKind::Ink(_) => return Err("ink strokes have no label".into()),
        }
        self.label_rich_text = rich
            .filter(|rich| !rich.is_empty())
            .map(std::sync::Arc::new);
        // Rich formatting and source markup are mutually exclusive; a plain
        // source edit keeps the opt-in syntax.
        if self.label_rich_text.is_some() {
            self.label_syntax = None;
        }
        Ok(())
    }

    /// The label followed by any further connector labels.
    pub fn label_texts(&self) -> impl Iterator<Item = &str> {
        let extra = match &self.kind {
            CanvasObjectKind::Connector(c) => c.extra_labels.as_slice(),
            _ => &[],
        };
        std::iter::once(self.label()).chain(extra.iter().map(|label| label.text.as_str()))
    }

    /// Axis-aligned bounds of the rotated frame (connectors: their stored frame).
    pub fn rotated_bounds(&self) -> Rect {
        rotated_bounds(self.rect, self.rotation)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CanvasObjectKind {
    Shape {
        shape: ShapeKind,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
    Ink(InkStroke),
    Connector(CanvasConnector),
}

/// Basic and flowchart shapes. Every kind has a geometry generator ([`ShapeKind::unit_outline`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    DoubleEllipse,
    FinalState,
    Diamond,
    Triangle,
    RightTriangle,
    Parallelogram,
    Trapezoid,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Plus,
    Arrow,
    DoubleArrow,
    Chevron,
    Cloud,
    Callout,
    Cylinder,
    Document,
    Process,
    PredefinedProcess,
    Decision,
    Terminator,
    Data,
    ManualInput,
    Preparation,
    Delay,
    OffPageConnector,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 31] = [
        ShapeKind::Rectangle,
        ShapeKind::RoundedRectangle,
        ShapeKind::Ellipse,
        ShapeKind::DoubleEllipse,
        ShapeKind::FinalState,
        ShapeKind::Diamond,
        ShapeKind::Triangle,
        ShapeKind::RightTriangle,
        ShapeKind::Parallelogram,
        ShapeKind::Trapezoid,
        ShapeKind::Pentagon,
        ShapeKind::Hexagon,
        ShapeKind::Octagon,
        ShapeKind::Star,
        ShapeKind::Plus,
        ShapeKind::Arrow,
        ShapeKind::DoubleArrow,
        ShapeKind::Chevron,
        ShapeKind::Cloud,
        ShapeKind::Callout,
        ShapeKind::Cylinder,
        ShapeKind::Document,
        ShapeKind::Process,
        ShapeKind::PredefinedProcess,
        ShapeKind::Decision,
        ShapeKind::Terminator,
        ShapeKind::Data,
        ShapeKind::ManualInput,
        ShapeKind::Preparation,
        ShapeKind::Delay,
        ShapeKind::OffPageConnector,
    ];

    /// Flowchart shapes (ISO 5807 subset).
    pub fn is_flowchart(self) -> bool {
        matches!(
            self,
            ShapeKind::Process
                | ShapeKind::PredefinedProcess
                | ShapeKind::Decision
                | ShapeKind::Terminator
                | ShapeKind::Data
                | ShapeKind::ManualInput
                | ShapeKind::Preparation
                | ShapeKind::Delay
                | ShapeKind::OffPageConnector
                | ShapeKind::Document
                | ShapeKind::Cylinder
        )
    }

    /// Stable identifier (matches the serialised name).
    pub fn id(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "rectangle",
            ShapeKind::RoundedRectangle => "rounded-rectangle",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::DoubleEllipse => "double-ellipse",
            ShapeKind::FinalState => "final-state",
            ShapeKind::Diamond => "diamond",
            ShapeKind::Triangle => "triangle",
            ShapeKind::RightTriangle => "right-triangle",
            ShapeKind::Parallelogram => "parallelogram",
            ShapeKind::Trapezoid => "trapezoid",
            ShapeKind::Pentagon => "pentagon",
            ShapeKind::Hexagon => "hexagon",
            ShapeKind::Octagon => "octagon",
            ShapeKind::Star => "star",
            ShapeKind::Plus => "plus",
            ShapeKind::Arrow => "arrow",
            ShapeKind::DoubleArrow => "double-arrow",
            ShapeKind::Chevron => "chevron",
            ShapeKind::Cloud => "cloud",
            ShapeKind::Callout => "callout",
            ShapeKind::Cylinder => "cylinder",
            ShapeKind::Document => "document",
            ShapeKind::Process => "process",
            ShapeKind::PredefinedProcess => "predefined-process",
            ShapeKind::Decision => "decision",
            ShapeKind::Terminator => "terminator",
            ShapeKind::Data => "data",
            ShapeKind::ManualInput => "manual-input",
            ShapeKind::Preparation => "preparation",
            ShapeKind::Delay => "delay",
            ShapeKind::OffPageConnector => "off-page-connector",
        }
    }

    /// Closed outline polygon in the unit square `[0,1]²` (y down, clockwise on screen).
    /// Curves are flattened; the first point is not repeated at the end.
    pub fn unit_outline(self) -> Vec<Vec2> {
        let p = Vec2::new;
        match self {
            ShapeKind::Rectangle | ShapeKind::Process | ShapeKind::PredefinedProcess => {
                vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)]
            }
            ShapeKind::RoundedRectangle => rounded_rect(0.15, 0.15),
            ShapeKind::Terminator => rounded_rect(0.5, 0.5),
            ShapeKind::Ellipse | ShapeKind::DoubleEllipse | ShapeKind::FinalState => {
                ellipse_arc(0.5, 0.5, 0.5, 0.5, 0.0, 360.0, 48)
            }
            ShapeKind::Diamond | ShapeKind::Decision => {
                vec![p(0.5, 0.0), p(1.0, 0.5), p(0.5, 1.0), p(0.0, 0.5)]
            }
            ShapeKind::Triangle => vec![p(0.5, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
            ShapeKind::RightTriangle => vec![p(0.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
            ShapeKind::Parallelogram | ShapeKind::Data => {
                vec![p(0.2, 0.0), p(1.0, 0.0), p(0.8, 1.0), p(0.0, 1.0)]
            }
            ShapeKind::Trapezoid => vec![p(0.2, 0.0), p(0.8, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
            ShapeKind::Pentagon => regular_polygon(5, -90.0),
            ShapeKind::Hexagon => {
                vec![
                    p(0.25, 0.0),
                    p(0.75, 0.0),
                    p(1.0, 0.5),
                    p(0.75, 1.0),
                    p(0.25, 1.0),
                    p(0.0, 0.5),
                ]
            }
            ShapeKind::Preparation => {
                vec![
                    p(0.15, 0.0),
                    p(0.85, 0.0),
                    p(1.0, 0.5),
                    p(0.85, 1.0),
                    p(0.15, 1.0),
                    p(0.0, 0.5),
                ]
            }
            ShapeKind::Octagon => {
                let a = 0.29;
                vec![
                    p(a, 0.0),
                    p(1.0 - a, 0.0),
                    p(1.0, a),
                    p(1.0, 1.0 - a),
                    p(1.0 - a, 1.0),
                    p(a, 1.0),
                    p(0.0, 1.0 - a),
                    p(0.0, a),
                ]
            }
            ShapeKind::Star => (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 0.5 } else { 0.2 };
                    let a = (-90.0 + 36.0 * i as f32).to_radians();
                    p(0.5 + r * a.cos(), 0.5 + r * a.sin())
                })
                .collect(),
            ShapeKind::Plus => {
                let (a, b) = (1.0 / 3.0, 2.0 / 3.0);
                vec![
                    p(a, 0.0),
                    p(b, 0.0),
                    p(b, a),
                    p(1.0, a),
                    p(1.0, b),
                    p(b, b),
                    p(b, 1.0),
                    p(a, 1.0),
                    p(a, b),
                    p(0.0, b),
                    p(0.0, a),
                    p(a, a),
                ]
            }
            ShapeKind::Arrow => vec![
                p(0.0, 0.25),
                p(0.65, 0.25),
                p(0.65, 0.0),
                p(1.0, 0.5),
                p(0.65, 1.0),
                p(0.65, 0.75),
                p(0.0, 0.75),
            ],
            ShapeKind::DoubleArrow => vec![
                p(0.0, 0.5),
                p(0.3, 0.0),
                p(0.3, 0.25),
                p(0.7, 0.25),
                p(0.7, 0.0),
                p(1.0, 0.5),
                p(0.7, 1.0),
                p(0.7, 0.75),
                p(0.3, 0.75),
                p(0.3, 1.0),
            ],
            ShapeKind::Chevron => vec![
                p(0.0, 0.0),
                p(0.7, 0.0),
                p(1.0, 0.5),
                p(0.7, 1.0),
                p(0.0, 1.0),
                p(0.3, 0.5),
            ],
            ShapeKind::Cloud => (0..96)
                .map(|i| {
                    let t = (i as f32 / 96.0) * std::f32::consts::TAU;
                    let r = 0.5 * (0.86 + 0.14 * (5.0 * t).cos().abs());
                    p(0.5 + r * t.cos(), 0.5 + r * t.sin())
                })
                .collect(),
            ShapeKind::Callout => {
                let v = vec![
                    p(0.0, 0.0),
                    p(1.0, 0.0),
                    p(1.0, 0.75),
                    p(0.45, 0.75),
                    p(0.2, 1.0),
                    p(0.25, 0.75),
                    p(0.0, 0.75),
                ];
                distinct_corners(v)
            }
            ShapeKind::Cylinder => {
                let ry = 0.12;
                let mut v = ellipse_arc(0.5, ry, 0.5, ry, 180.0, 360.0, 16);
                v.extend(ellipse_arc(0.5, 1.0 - ry, 0.5, ry, 0.0, 180.0, 16));
                v
            }
            ShapeKind::Document => {
                let mut v = vec![p(0.0, 0.0), p(1.0, 0.0)];
                v.extend((0..=24).map(|i| {
                    let x = 1.0 - i as f32 / 24.0;
                    p(x, 0.88 - 0.08 * (x * std::f32::consts::TAU).sin())
                }));
                v
            }
            ShapeKind::ManualInput => vec![p(0.0, 0.25), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
            ShapeKind::Delay => {
                let mut v = vec![p(0.0, 0.0), p(0.5, 0.0)];
                v.extend(ellipse_arc(0.5, 0.5, 0.5, 0.5, -90.0, 90.0, 24));
                v.push(p(0.0, 1.0));
                distinct_corners(v)
            }
            ShapeKind::OffPageConnector => {
                vec![
                    p(0.0, 0.0),
                    p(1.0, 0.0),
                    p(1.0, 0.7),
                    p(0.5, 1.0),
                    p(0.0, 0.7),
                ]
            }
        }
    }

    /// Extra open polylines drawn inside the outline (unit square), e.g. the front rim
    /// of a cylinder or the bars of a predefined process.
    pub fn unit_details(self) -> Vec<Vec<Vec2>> {
        let p = Vec2::new;
        match self {
            ShapeKind::DoubleEllipse | ShapeKind::FinalState => {
                let mut inner = ellipse_arc(0.5, 0.5, 0.4, 0.4, 0.0, 360.0, 48);
                inner.push(inner[0]);
                vec![inner]
            }
            ShapeKind::Cylinder => vec![ellipse_arc(0.5, 0.12, 0.5, 0.12, 0.0, 180.0, 16)],
            ShapeKind::PredefinedProcess => vec![
                vec![p(0.1, 0.0), p(0.1, 1.0)],
                vec![p(0.9, 0.0), p(0.9, 1.0)],
            ],
            _ => Vec::new(),
        }
    }

    /// Text area in the unit square.
    pub fn unit_label_rect(self) -> Rect {
        let (x0, y0, x1, y1) = match self {
            ShapeKind::Ellipse | ShapeKind::Cloud => (0.15, 0.15, 0.85, 0.85),
            ShapeKind::DoubleEllipse | ShapeKind::FinalState => (0.05, 0.05, 0.95, 0.95),
            ShapeKind::Diamond | ShapeKind::Decision => (0.25, 0.25, 0.75, 0.75),
            ShapeKind::Triangle => (0.25, 0.45, 0.75, 0.95),
            ShapeKind::RightTriangle => (0.05, 0.5, 0.5, 0.95),
            ShapeKind::Parallelogram | ShapeKind::Data | ShapeKind::Trapezoid => {
                (0.2, 0.05, 0.8, 0.95)
            }
            ShapeKind::Star => (0.3, 0.3, 0.7, 0.75),
            ShapeKind::Plus => (0.34, 0.34, 0.66, 0.66),
            ShapeKind::Arrow => (0.05, 0.25, 0.7, 0.75),
            ShapeKind::DoubleArrow => (0.3, 0.25, 0.7, 0.75),
            ShapeKind::Chevron => (0.3, 0.05, 0.75, 0.95),
            ShapeKind::Callout => (0.05, 0.05, 0.95, 0.7),
            ShapeKind::Cylinder => (0.05, 0.25, 0.95, 0.9),
            ShapeKind::Document => (0.05, 0.05, 0.95, 0.8),
            ShapeKind::PredefinedProcess => (0.12, 0.05, 0.88, 0.95),
            ShapeKind::Pentagon | ShapeKind::Hexagon | ShapeKind::Octagon => {
                (0.15, 0.15, 0.85, 0.85)
            }
            ShapeKind::Preparation => (0.15, 0.05, 0.85, 0.95),
            ShapeKind::ManualInput => (0.05, 0.3, 0.95, 0.95),
            ShapeKind::Delay => (0.05, 0.1, 0.8, 0.9),
            ShapeKind::OffPageConnector => (0.05, 0.05, 0.95, 0.7),
            ShapeKind::Terminator => (0.2, 0.05, 0.8, 0.95),
            _ => (0.05, 0.05, 0.95, 0.95),
        };
        Rect::from_min_size(Vec2::new(x0, y0), Vec2::new(x1 - x0, y1 - y0))
    }
}

fn rounded_rect(rx: f32, ry: f32) -> Vec<Vec2> {
    let mut v = Vec::new();
    v.extend(ellipse_arc(1.0 - rx, ry, rx, ry, -90.0, 0.0, 8));
    v.extend(ellipse_arc(1.0 - rx, 1.0 - ry, rx, ry, 0.0, 90.0, 8));
    v.extend(ellipse_arc(rx, 1.0 - ry, rx, ry, 90.0, 180.0, 8));
    v.extend(ellipse_arc(rx, ry, rx, ry, 180.0, 270.0, 8));
    distinct_corners(v)
}

/// Drops corners that arcs share up to rounding, also between the last and the first one.
/// The tiny edges between them point anywhere once a shape moves and break its outline.
fn distinct_corners(mut points: Vec<Vec2>) -> Vec<Vec2> {
    let same = |a: Vec2, b: Vec2| (a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5;
    points.dedup_by(|later, earlier| same(*later, *earlier));
    while points.len() > 1 && same(points[0], points[points.len() - 1]) {
        points.pop();
    }
    points
}

/// Points of an elliptical arc from `start` to `end` degrees (inclusive unless a full turn).
fn ellipse_arc(cx: f32, cy: f32, rx: f32, ry: f32, start: f32, end: f32, n: usize) -> Vec<Vec2> {
    let full = (end - start).abs() >= 360.0;
    let count = if full { n } else { n + 1 };
    (0..count)
        .map(|i| {
            let a = (start + (end - start) * i as f32 / n as f32).to_radians();
            Vec2::new(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn regular_polygon(n: usize, start: f32) -> Vec<Vec2> {
    (0..n)
        .map(|i| {
            let a = (start + 360.0 * i as f32 / n as f32).to_radians();
            Vec2::new(0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin())
        })
        .collect()
}

/// Shape geometry in sheet coordinates, already rotated.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeGeometry {
    /// Closed outline polygon.
    pub outline: Vec<Vec2>,
    /// Open interior polylines.
    pub details: Vec<Vec<Vec2>>,
}

/// Maps a unit-square shape onto `rect` and rotates it by `rotation` degrees around the
/// centre. Shared by rendering, hit-testing and export.
pub fn shape_geometry(kind: ShapeKind, rect: Rect, rotation: f32) -> ShapeGeometry {
    shape_geometry_with_rounding(kind, rect, rotation, None)
}

/// Shape geometry with optional draw.io rectangle corner parameters.
pub fn shape_geometry_with_rounding(
    kind: ShapeKind,
    rect: Rect,
    rotation: f32,
    rounding: Option<ShapeRounding>,
) -> ShapeGeometry {
    shape_geometry_with_style(kind, rect, rotation, rounding, 2.0, None)
}

/// Shape geometry with an optional double-ellipse inset and the current stroke width.
pub fn shape_geometry_with_style(
    kind: ShapeKind,
    rect: Rect,
    rotation: f32,
    rounding: Option<ShapeRounding>,
    stroke_width: f32,
    double_ellipse_margin: Option<f32>,
) -> ShapeGeometry {
    let center = rect.center();
    let map = |u: Vec2| {
        rotate_around(
            Vec2::new(
                rect.min.x + u.x * rect.size.x,
                rect.min.y + u.y * rect.size.y,
            ),
            center,
            rotation,
        )
    };
    let outline = match rounding {
        Some(rounding) if rect.size.x > 0.0 && rect.size.y > 0.0 && rounding.radius > 0.0 => {
            let radius = rounding.radius_for_rect(rect);
            let rx = (radius / rect.size.x).min(0.5);
            let ry = (radius / rect.size.y).min(0.5);
            rounded_rect(rx, ry)
        }
        Some(_) => ShapeKind::Rectangle.unit_outline(),
        None => kind.unit_outline(),
    };
    let details = if matches!(kind, ShapeKind::DoubleEllipse | ShapeKind::FinalState) {
        let inset = if kind == ShapeKind::FinalState {
            4.0_f32.min(rect.size.x / 5.0).min(rect.size.y / 5.0)
        } else {
            double_ellipse_inset(rect, stroke_width, double_ellipse_margin)
        };
        let rx = rect.size.x / 2.0 - inset;
        let ry = rect.size.y / 2.0 - inset;
        if rx > 0.0 && ry > 0.0 {
            let mut inner = ellipse_arc(center.x, center.y, rx, ry, 0.0, 360.0, 48);
            inner.push(inner[0]);
            vec![
                inner
                    .into_iter()
                    .map(|point| rotate_around(point, center, rotation))
                    .collect(),
            ]
        } else {
            Vec::new()
        }
    } else {
        kind.unit_details()
            .into_iter()
            .map(|line| line.into_iter().map(map).collect())
            .collect()
    };
    ShapeGeometry {
        outline: outline.into_iter().map(map).collect(),
        details,
    }
}

/// Absolute inner-outline inset used by draw.io double ellipses.
pub fn double_ellipse_inset(rect: Rect, stroke_width: f32, margin: Option<f32>) -> f32 {
    margin.unwrap_or_else(|| {
        (3.0 + stroke_width)
            .min(rect.size.x / 5.0)
            .min(rect.size.y / 5.0)
    })
}

/// Unrotated text area of a shape inside `rect`.
pub fn shape_label_rect(kind: ShapeKind, rect: Rect) -> Rect {
    shape_label_rect_with_style(kind, rect, 2.0, None)
}

/// Geometry of a shape object, drawn by its stencil when that resolves.
pub fn object_shape_geometry(object: &CanvasObject) -> Option<ShapeGeometry> {
    let CanvasObjectKind::Shape { shape, .. } = &object.kind else {
        return None;
    };
    if let Some(render) = crate::stencil_object::render(object) {
        return Some(crate::stencil_object::geometry(object, &render));
    }
    if object.style.is_flipped() {
        let geometry = shape_geometry_with_style(
            *shape,
            object.rect,
            0.0,
            object.rounding,
            object.style.effective_shape_stroke_width(),
            object.double_ellipse_margin,
        );
        let place = |point: Vec2| {
            crate::shape_style::place(&object.style, point, object.rect, object.rotation)
        };
        return Some(ShapeGeometry {
            outline: geometry.outline.into_iter().map(place).collect(),
            details: geometry
                .details
                .into_iter()
                .map(|detail| detail.into_iter().map(place).collect())
                .collect(),
        });
    }
    Some(shape_geometry_with_style(
        *shape,
        object.rect,
        object.rotation,
        object.rounding,
        object.style.effective_shape_stroke_width(),
        object.double_ellipse_margin,
    ))
}

/// Unrotated `rect` mirrored by the object's flips about its frame centre.
pub fn flipped_frame_rect(object: &CanvasObject, rect: Rect) -> Rect {
    if !object.style.is_flipped() {
        return rect;
    }
    let a = crate::shape_style::mirror(
        rect.min,
        object.rect,
        object.style.flip_h,
        object.style.flip_v,
    );
    let b = crate::shape_style::mirror(
        rect.max(),
        object.rect,
        object.style.flip_h,
        object.style.flip_v,
    );
    let min = Vec2::new(a.x.min(b.x), a.y.min(b.y));
    Rect::from_min_size(min, rect.size)
}

/// Unrotated label area of a shape object, from its stencil when that resolves.
pub fn object_label_rect(object: &CanvasObject) -> Option<Rect> {
    let CanvasObjectKind::Shape { shape, .. } = &object.kind else {
        return None;
    };
    if let Some(render) = crate::stencil_object::render(object) {
        return Some(crate::stencil_object::label_rect(object, &render));
    }
    Some(flipped_frame_rect(
        object,
        shape_label_rect_with_style(
            *shape,
            object.rect,
            object.style.effective_shape_stroke_width(),
            object.double_ellipse_margin,
        ),
    ))
}

/// Unrotated text area with the current double-ellipse inset.
pub fn shape_label_rect_with_style(
    kind: ShapeKind,
    rect: Rect,
    stroke_width: f32,
    double_ellipse_margin: Option<f32>,
) -> Rect {
    if matches!(kind, ShapeKind::DoubleEllipse | ShapeKind::FinalState) {
        let inset = double_ellipse_inset(rect, stroke_width, double_ellipse_margin);
        return Rect::from_center_size(
            rect.center(),
            Vec2::new(
                (rect.size.x - 2.0 * inset).max(0.0),
                (rect.size.y - 2.0 * inset).max(0.0),
            ),
        );
    }
    let u = kind.unit_label_rect();
    Rect::from_min_size(
        Vec2::new(
            rect.min.x + u.min.x * rect.size.x,
            rect.min.y + u.min.y * rect.size.y,
        ),
        Vec2::new(u.size.x * rect.size.x, u.size.y * rect.size.y),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InkTool {
    #[default]
    Pen,
    Highlighter,
}

/// A freehand stroke. Point data is shared immutably so undo snapshots copy references.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InkStroke {
    #[serde(default)]
    pub tool: InkTool,
    pub color: Color,
    pub width: f32,
    /// Absolute sheet coordinates (unrotated frame).
    pub points: Arc<[Vec2]>,
    /// Optional pressure per point (`0..=1`), same length as `points`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<Arc<[f32]>>,
}

impl InkStroke {
    pub fn new(tool: InkTool, color: Color, width: f32, points: Vec<Vec2>) -> Self {
        Self {
            tool,
            color,
            width,
            points: points.into(),
            pressure: None,
        }
    }
}

/// End of a free connector.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Endpoint {
    Topic(TopicId),
    Object(CanvasObjectId),
    Point(Vec2),
}

/// A fixed attachment in the unrotated bounds of an endpoint target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorPort {
    pub position: Vec2,
    pub offset: Vec2,
    pub perimeter: bool,
}

impl ConnectorPort {
    pub fn is_valid(self) -> bool {
        (0.0..=1.0).contains(&self.position.x)
            && (0.0..=1.0).contains(&self.position.y)
            && valid_board_position(self.offset)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectorRoute {
    #[default]
    Straight,
    /// draw.io's orthogonal edge style.
    Elbow,
    Curve,
    /// draw.io's `elbowEdgeStyle`, preferring a side-to-side route.
    ElbowHorizontal,
    /// draw.io's `elbowEdgeStyle` with `elbow=vertical`.
    ElbowVertical,
    /// draw.io's `sideToSideEdgeStyle`.
    SideToSide,
    /// draw.io's `topToBottomEdgeStyle`.
    TopToBottom,
    /// draw.io's `entityRelationEdgeStyle`.
    EntityRelation,
    /// draw.io's `segmentEdgeStyle`, whose waypoints place alternating
    /// horizontal and vertical segments.
    Segment,
    /// draw.io's `isometricEdgeStyle`, leaving horizontally along the
    /// isometric axes.
    IsometricHorizontal,
    /// draw.io's `isometricEdgeStyle` with `elbow=vertical`.
    IsometricVertical,
}

impl ConnectorRoute {
    /// Every route in menu order.
    pub const ALL: [Self; 11] = [
        Self::Straight,
        Self::Elbow,
        Self::Curve,
        Self::ElbowHorizontal,
        Self::ElbowVertical,
        Self::SideToSide,
        Self::TopToBottom,
        Self::EntityRelation,
        Self::Segment,
        Self::IsometricHorizontal,
        Self::IsometricVertical,
    ];

    /// Whether this is one of draw.io's routed edge styles, computed by a
    /// port of its router rather than Thinoda's own routes.
    pub fn is_drawio_edge_style(self) -> bool {
        matches!(
            self,
            Self::ElbowHorizontal
                | Self::ElbowVertical
                | Self::SideToSide
                | Self::TopToBottom
                | Self::EntityRelation
        ) || self.is_segment_or_isometric()
    }

    /// Whether this is draw.io's segment or isometric edge style, which need
    /// segment-route-aware persistence.
    pub fn is_segment_or_isometric(self) -> bool {
        matches!(
            self,
            Self::Segment | Self::IsometricHorizontal | Self::IsometricVertical
        )
    }

    /// Whether the route uses only the first waypoint as a routing hint, as
    /// draw.io's elbow and isometric styles do; entity-relation routes ignore
    /// waypoints and segment routes use all of them.
    pub fn uses_waypoint_hint(self) -> bool {
        matches!(
            self,
            Self::ElbowHorizontal
                | Self::ElbowVertical
                | Self::SideToSide
                | Self::TopToBottom
                | Self::IsometricHorizontal
                | Self::IsometricVertical
        )
    }
}

/// Non-default connector marker shapes. A missing marker uses the legacy
/// filled arrow indicated by the corresponding arrow boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectorMarkerKind {
    Open,
    Block,
    Classic,
    ClassicThin,
    OpenThin,
    BlockThin,
    Diamond,
    DiamondThin,
    Oval,
    HalfCircle,
    BaseDash,
    Dash,
    ErOne,
    ErMandOne,
    ErMany,
    ErOneToMany,
    ErZeroToOne,
    ErZeroToMany,
    ManyOptional,
    Box,
    Cross,
    Circle,
    CirclePlus,
    Async,
    OpenAsync,
    DoubleBlock,
    SysmlX,
    SysmlLost,
    SysmlFound,
    SysmlPackCont,
}

impl ConnectorMarkerKind {
    /// Open and block markers were introduced before the extended marker set.
    pub fn requires_extended_format(self) -> bool {
        !matches!(self, Self::Open | Self::Block)
    }

    /// ER, UML, and SysML markers from draw.io's marker library (native v38).
    pub fn requires_marker_library_format(self) -> bool {
        matches!(
            self,
            Self::ErOne
                | Self::ErMandOne
                | Self::ErMany
                | Self::ErOneToMany
                | Self::ErZeroToOne
                | Self::ErZeroToMany
                | Self::ManyOptional
                | Self::Box
                | Self::Cross
                | Self::Circle
                | Self::CirclePlus
                | Self::Async
                | Self::OpenAsync
                | Self::DoubleBlock
                | Self::SysmlX
                | Self::SysmlLost
                | Self::SysmlFound
                | Self::SysmlPackCont
        )
    }

    /// Whether the marker's start/end fill flag changes its rendering.
    pub fn is_fillable(self) -> bool {
        matches!(
            self,
            Self::Classic
                | Self::ClassicThin
                | Self::Block
                | Self::BlockThin
                | Self::Diamond
                | Self::DiamondThin
                | Self::Oval
                | Self::ManyOptional
                | Self::Box
                | Self::Circle
                | Self::CirclePlus
                | Self::Async
                | Self::DoubleBlock
        )
    }

    pub fn is_diamond(self) -> bool {
        matches!(self, Self::Diamond | Self::DiamondThin)
    }

    pub fn is_bar(self) -> bool {
        matches!(self, Self::BaseDash | Self::Dash)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorMarker {
    pub kind: ConnectorMarkerKind,
}

/// How a connector crosses earlier connectors (draw.io `jumpStyle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineJumpStyle {
    Arc,
    Gap,
    Sharp,
    Line,
}

impl LineJumpStyle {
    pub const ALL: [Self; 4] = [Self::Arc, Self::Gap, Self::Sharp, Self::Line];
}

/// draw.io's default `jumpSize`.
pub const DEFAULT_LINE_JUMP_SIZE: f32 = 6.0;
pub const MAX_LINE_JUMP_SIZE: f32 = 999.0;

fn default_line_jump_size() -> f32 {
    DEFAULT_LINE_JUMP_SIZE
}

fn is_default_line_jump_size(size: &f32) -> bool {
    *size == DEFAULT_LINE_JUMP_SIZE
}

/// Jumps drawn where this connector crosses connectors painted before it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineJumps {
    pub style: LineJumpStyle,
    #[serde(
        default = "default_line_jump_size",
        skip_serializing_if = "is_default_line_jump_size"
    )]
    pub size: f32,
}

impl LineJumps {
    pub fn new(style: LineJumpStyle) -> Self {
        Self {
            style,
            size: DEFAULT_LINE_JUMP_SIZE,
        }
    }

    pub fn is_valid(self) -> bool {
        valid_line_jump_size(self.size)
    }
}

/// Whether a draw.io `jumpSize` can be represented safely.
pub fn valid_line_jump_size(size: f32) -> bool {
    size.is_finite() && (0.0..=MAX_LINE_JUMP_SIZE).contains(&size)
}

/// draw.io connector body shapes (`shape=` on an edge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeShapeKind {
    /// Line painted again in the fill colour.
    Wire,
    /// Casing line around an inner line in the fill colour.
    Pipe,
    /// Line painted again 2 units thinner in the fill colour.
    FilledEdge,
    /// Two parallel open rails without markers.
    Link,
    /// Closed band with arrow heads, filled and outlined.
    FlexArrow,
    /// Band tapering from its start to its end width.
    TaperedArrow,
}

impl EdgeShapeKind {
    pub const ALL: [Self; 6] = [
        Self::FlexArrow,
        Self::TaperedArrow,
        Self::Link,
        Self::Pipe,
        Self::FilledEdge,
        Self::Wire,
    ];

    /// draw.io's `shape` style value.
    pub fn drawio_name(self) -> &'static str {
        match self {
            Self::Wire => "wire",
            Self::Pipe => "pipe",
            Self::FilledEdge => "filledEdge",
            Self::Link => "link",
            Self::FlexArrow => "flexArrow",
            Self::TaperedArrow => "taperedArrow",
        }
    }

    pub fn from_drawio(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.drawio_name() == name)
    }

    /// Whether the shape has a body `width`.
    pub fn has_width(self) -> bool {
        matches!(self, Self::Pipe | Self::Link | Self::FlexArrow)
    }

    /// Whether the shape has `startWidth` and `endWidth`.
    pub fn has_end_widths(self) -> bool {
        matches!(self, Self::FlexArrow | Self::TaperedArrow)
    }

    /// Whether the shape paints a fill colour; link only strokes.
    pub fn has_fill(self) -> bool {
        self != Self::Link
    }

    /// Whether draw.io draws line jumps for this shape.
    pub fn supports_line_jumps(self) -> bool {
        matches!(self, Self::Wire | Self::FilledEdge)
    }

    /// draw.io's default `width`.
    pub fn default_width(self) -> f32 {
        match self {
            Self::FlexArrow => 10.0,
            Self::Pipe | Self::Link => 4.0,
            _ => 0.0,
        }
    }

    /// draw.io's default `startWidth` or `endWidth`.
    pub fn default_end_width(self, start: bool) -> f32 {
        match (self, start) {
            (Self::FlexArrow, _) => 20.0,
            (Self::TaperedArrow, true) => 12.0,
            (Self::TaperedArrow, false) => 2.0,
            _ => 0.0,
        }
    }
}

pub const MAX_EDGE_SHAPE_WIDTH: f32 = 999.0;

/// A draw.io connector body shape with its optional parameters; `None`
/// parameters use draw.io's defaults.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeShape {
    pub kind: EdgeShapeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_width: Option<f32>,
    /// draw.io `fillColor`; unset paints no fill, like draw.io.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
}

impl EdgeShape {
    pub fn new(kind: EdgeShapeKind) -> Self {
        Self {
            kind,
            width: None,
            start_width: None,
            end_width: None,
            fill: None,
        }
    }

    /// Whether every parameter applies to the kind and is in range.
    pub fn is_valid(self) -> bool {
        let valid = |value: Option<f32>, allowed: bool| {
            value.is_none_or(|value| allowed && valid_edge_shape_width(value))
        };
        valid(self.width, self.kind.has_width())
            && valid(self.start_width, self.kind.has_end_widths())
            && valid(self.end_width, self.kind.has_end_widths())
            && (self.fill.is_none() || self.kind.has_fill())
    }

    pub fn resolved_width(self) -> f32 {
        self.width.unwrap_or(self.kind.default_width())
    }

    pub fn resolved_end_width(self, start: bool) -> f32 {
        if start {
            self.start_width
        } else {
            self.end_width
        }
        .unwrap_or(self.kind.default_end_width(start))
    }

    /// The same shape keeping only the parameters `kind` accepts.
    pub fn with_kind(self, kind: EdgeShapeKind) -> Self {
        Self {
            kind,
            width: self.width.filter(|_| kind.has_width()),
            start_width: self.start_width.filter(|_| kind.has_end_widths()),
            end_width: self.end_width.filter(|_| kind.has_end_widths()),
            fill: self.fill.filter(|_| kind.has_fill()),
        }
    }
}

/// Whether a draw.io edge-shape width can be represented safely.
pub fn valid_edge_shape_width(width: f32) -> bool {
    width.is_finite() && (0.0..=MAX_EDGE_SHAPE_WIDTH).contains(&width)
}

/// Most labels a connector keeps beside its main label.
pub const MAX_CONNECTOR_LABELS: usize = 64;
/// Largest label distance from its path, keeping derived geometry finite.
pub const MAX_CONNECTOR_LABEL_OFFSET: f32 = 100_000.0;

/// draw.io relative edge-label geometry.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectorLabelPlacement {
    /// -1 at the start of the routed path, 0 halfway and 1 at its end.
    #[serde(default)]
    pub along: f32,
    /// Distance from the path; positive values sit left of the travel direction.
    #[serde(default)]
    pub orthogonal: f32,
    /// Absolute offset added after `along` and `orthogonal`.
    #[serde(default)]
    pub offset: Vec2,
}

impl ConnectorLabelPlacement {
    pub fn is_valid(self) -> bool {
        let distance = |value: f32| value.is_finite() && value.abs() <= MAX_CONNECTOR_LABEL_OFFSET;
        self.along.is_finite()
            && (-1.0..=1.0).contains(&self.along)
            && distance(self.orthogonal)
            && distance(self.offset.x)
            && distance(self.offset.y)
    }
}

/// An additional positioned connector label, like a draw.io edge-label child.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectorLabel {
    pub text: String,
    #[serde(default)]
    pub placement: ConnectorLabelPlacement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<Arc<crate::InlineText>>,
}

impl ConnectorLabel {
    /// An empty list paragraph still has a visible marker.
    pub fn has_list(&self) -> bool {
        self.rich_text
            .as_deref()
            .is_some_and(|rich| !rich.paragraphs.is_empty())
    }

    /// Replace the text while retaining and reconciling its inline formatting.
    pub fn set_text(&mut self, text: String) -> Result<(), String> {
        let rich = self
            .rich_text
            .as_ref()
            .map(|rich| rich.reconcile_label(&self.text, &text))
            .transpose()?;
        self.set_text_with_rich_text(text, rich)
    }

    /// Atomically changes the text and its explicitly supplied inline formatting.
    pub fn set_text_with_rich_text(
        &mut self,
        text: String,
        rich: Option<crate::InlineText>,
    ) -> Result<(), String> {
        if text.chars().count() > MAX_BOARD_TEXT_CHARS {
            return Err("invalid connector label text".into());
        }
        if let Some(rich) = &rich {
            rich.validate(&text)?;
        }
        if text.is_empty() && rich.as_ref().is_none_or(|rich| rich.paragraphs.is_empty()) {
            return Err("invalid connector label text".into());
        }
        self.text = text;
        self.rich_text = rich.filter(|rich| !rich.is_empty()).map(Arc::new);
        Ok(())
    }
}

fn valid_connector_labels(
    placement: Option<ConnectorLabelPlacement>,
    labels: &[ConnectorLabel],
) -> bool {
    placement.is_none_or(ConnectorLabelPlacement::is_valid)
        && labels.len() <= MAX_CONNECTOR_LABELS
        && labels.iter().all(|label| {
            (!label.text.is_empty() || label.has_list())
                && label.text.chars().count() <= MAX_BOARD_TEXT_CHARS
                && label.placement.is_valid()
                && label
                    .rich_text
                    .as_ref()
                    .is_none_or(|rich| !rich.is_empty() && rich.validate(&label.text).is_ok())
        })
}

/// Size the exports give a connector label, as a centred frame around `anchor`.
pub fn approx_connector_label_bounds(anchor: Vec2, text: &str) -> Rect {
    const SIZE: f32 = 12.0;
    let lines = text.lines().count().max(1);
    let longest = text
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1);
    Rect::from_center_size(
        anchor,
        Vec2::new(
            longest as f32 * SIZE * 0.6 + 8.0,
            lines as f32 * SIZE * 1.25 + 4.0,
        ),
    )
}

/// Port of draw.io's `mxGraphView.getPoint` for relative edge-label geometry.
pub fn connector_label_point(points: &[Vec2], placement: ConnectorLabelPlacement) -> Option<Vec2> {
    let first = *points.first()?;
    let offset = placement.offset;
    if points.len() < 2 {
        return Some(first + offset);
    }
    let mut lengths = Vec::with_capacity(points.len());
    let mut total = 0.0f32;
    lengths.push(0.0);
    for pair in points.windows(2) {
        total += (pair[1] - pair[0]).length();
        lengths.push(total);
    }
    // draw.io rounds the distance and the point lengths in model units.
    let dist = ((placement.along / 2.0 + 0.5) * total).round();
    let mut index = 1;
    let mut hi = points.len() - 1;
    while index < hi {
        let mid = (index + hi) / 2;
        if dist >= lengths[mid].round() {
            index = mid + 1;
        } else {
            hi = mid;
        }
    }
    let p0 = points[index - 1];
    let pe = points[index];
    let segment = lengths[index] - lengths[index - 1];
    let delta = pe - p0;
    let (factor, nx, ny) = if segment == 0.0 {
        (0.0, 0.0, 0.0)
    } else {
        (
            (dist - lengths[index - 1]) / segment,
            delta.y / segment,
            delta.x / segment,
        )
    };
    let gy = placement.orthogonal;
    Some(Vec2::new(
        p0.x + delta.x * factor + nx * gy + offset.x,
        p0.y + delta.y * factor - ny * gy + offset.y,
    ))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CanvasConnector {
    /// Explicit semantic flow; ordinary stroke widths never imply a weight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sankey: Option<crate::sankey::Flow>,
    pub from: Endpoint,
    pub to: Endpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_port: Option<ConnectorPort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_port: Option<ConnectorPort>,
    #[serde(default)]
    pub route: ConnectorRoute,
    /// Explicit bend points or curve controls in sheet coordinates.
    #[serde(default, skip_serializing_if = "waypoints_are_empty")]
    pub waypoints: Arc<[Vec2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arrow_start: bool,
    #[serde(default = "default_true")]
    pub arrow_end: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_marker: Option<ConnectorMarker>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_marker: Option<ConnectorMarker>,
    /// Size overrides apply only to explicit draw.io-compatible markers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_marker_size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_marker_size: Option<f32>,
    /// Unfilled overrides apply only to explicit draw.io-compatible markers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start_marker_unfilled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub end_marker_unfilled: bool,
    /// Curved routes never jump, matching draw.io.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_jumps: Option<LineJumps>,
    /// draw.io body shape; Sankey flows ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_shape: Option<EdgeShape>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Where the main label sits; `None` keeps it halfway along the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_placement: Option<ConnectorLabelPlacement>,
    /// Further positioned labels, like draw.io edge-label children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_labels: Vec<ConnectorLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default = "default_connector_width")]
    pub width: f32,
}

#[derive(Deserialize)]
struct StoredCanvasConnector {
    #[serde(default)]
    sankey: Option<crate::sankey::Flow>,
    from: Endpoint,
    to: Endpoint,
    #[serde(default)]
    from_port: Option<ConnectorPort>,
    #[serde(default)]
    to_port: Option<ConnectorPort>,
    #[serde(default)]
    route: ConnectorRoute,
    #[serde(default)]
    waypoints: Arc<[Vec2]>,
    #[serde(default)]
    arrow_start: bool,
    #[serde(default = "default_true")]
    arrow_end: bool,
    #[serde(default)]
    start_marker: Option<ConnectorMarker>,
    #[serde(default)]
    end_marker: Option<ConnectorMarker>,
    #[serde(default)]
    start_marker_size: Option<f32>,
    #[serde(default)]
    end_marker_size: Option<f32>,
    #[serde(default)]
    start_marker_unfilled: bool,
    #[serde(default)]
    end_marker_unfilled: bool,
    #[serde(default)]
    line_jumps: Option<LineJumps>,
    #[serde(default)]
    edge_shape: Option<EdgeShape>,
    #[serde(default)]
    label: String,
    #[serde(default)]
    label_placement: Option<ConnectorLabelPlacement>,
    #[serde(default)]
    extra_labels: Vec<ConnectorLabel>,
    #[serde(default)]
    color: Option<Color>,
    #[serde(default = "default_connector_width")]
    width: f32,
}

impl<'de> Deserialize<'de> for CanvasConnector {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let stored = StoredCanvasConnector::deserialize(deserializer)?;
        if (stored.start_marker.is_some() && !stored.arrow_start)
            || (stored.end_marker.is_some() && !stored.arrow_end)
        {
            return Err(serde::de::Error::custom(
                "connector marker conflicts with its arrow flag",
            ));
        }
        if !valid_marker_size(stored.start_marker_size, stored.start_marker)
            || !valid_marker_size(stored.end_marker_size, stored.end_marker)
        {
            return Err(serde::de::Error::custom("invalid connector marker size"));
        }
        if (stored.start_marker_unfilled && stored.start_marker.is_none())
            || (stored.end_marker_unfilled && stored.end_marker.is_none())
        {
            return Err(serde::de::Error::custom("invalid connector marker fill"));
        }
        if stored.line_jumps.is_some_and(|jumps| !jumps.is_valid()) {
            return Err(serde::de::Error::custom("invalid connector line jump size"));
        }
        if stored.edge_shape.is_some_and(|shape| !shape.is_valid()) {
            return Err(serde::de::Error::custom("invalid connector edge shape"));
        }
        if !valid_connector_labels(stored.label_placement, &stored.extra_labels) {
            return Err(serde::de::Error::custom("invalid connector labels"));
        }
        if !valid_connector_port(stored.from, stored.from_port)
            || !valid_connector_port(stored.to, stored.to_port)
        {
            return Err(serde::de::Error::custom("invalid fixed connector port"));
        }
        Ok(Self {
            sankey: stored.sankey,
            from: stored.from,
            to: stored.to,
            from_port: stored.from_port,
            to_port: stored.to_port,
            route: stored.route,
            waypoints: stored.waypoints,
            arrow_start: stored.arrow_start,
            arrow_end: stored.arrow_end,
            start_marker: stored.start_marker,
            end_marker: stored.end_marker,
            start_marker_size: stored.start_marker_size,
            end_marker_size: stored.end_marker_size,
            start_marker_unfilled: stored.start_marker_unfilled,
            end_marker_unfilled: stored.end_marker_unfilled,
            line_jumps: stored.line_jumps,
            edge_shape: stored.edge_shape,
            label: stored.label,
            label_placement: stored.label_placement,
            extra_labels: stored.extra_labels,
            color: stored.color,
            width: stored.width,
        })
    }
}

fn default_true() -> bool {
    true
}

fn default_connector_width() -> f32 {
    2.0
}

fn waypoints_are_empty(waypoints: &Arc<[Vec2]>) -> bool {
    waypoints.is_empty()
}

impl CanvasConnector {
    pub fn new(from: Endpoint, to: Endpoint) -> Self {
        Self {
            sankey: None,
            from,
            to,
            from_port: None,
            to_port: None,
            route: ConnectorRoute::Straight,
            waypoints: Arc::default(),
            arrow_start: false,
            arrow_end: true,
            start_marker: None,
            end_marker: None,
            start_marker_size: None,
            end_marker_size: None,
            start_marker_unfilled: false,
            end_marker_unfilled: false,
            line_jumps: None,
            edge_shape: None,
            label: String::new(),
            label_placement: None,
            extra_labels: Vec::new(),
            color: None,
            width: default_connector_width(),
        }
    }

    /// Whether labels need connector-label-aware persistence.
    pub fn has_positioned_labels(&self) -> bool {
        self.label_placement.is_some() || !self.extra_labels.is_empty()
    }

    /// Anchor of the primary label, including an empty formatted paragraph.
    pub fn primary_label_anchor(&self, points: &[Vec2]) -> Option<Vec2> {
        match self.label_placement {
            Some(placement) => connector_label_point(points, placement),
            None => polyline_midpoint(points),
        }
    }

    /// Non-empty labels with their anchors on the routed `points`.
    pub fn label_anchors<'a>(&'a self, points: &[Vec2]) -> Vec<(&'a str, Vec2)> {
        let mut anchors = Vec::with_capacity(1 + self.extra_labels.len());
        if !self.label.is_empty() {
            anchors.extend(
                self.primary_label_anchor(points)
                    .map(|anchor| (self.label.as_str(), anchor)),
            );
        }
        for label in &self.extra_labels {
            if let Some(anchor) = connector_label_point(points, label.placement) {
                anchors.push((label.text.as_str(), anchor));
            }
        }
        anchors
    }

    pub fn set_arrow_start(&mut self, enabled: bool) {
        self.arrow_start = enabled;
        if !enabled {
            self.start_marker = None;
            self.start_marker_size = None;
            self.start_marker_unfilled = false;
        }
    }

    pub fn set_arrow_end(&mut self, enabled: bool) {
        self.arrow_end = enabled;
        if !enabled {
            self.end_marker = None;
            self.end_marker_size = None;
            self.end_marker_unfilled = false;
        }
    }
}

fn valid_connector_port(end: Endpoint, port: Option<ConnectorPort>) -> bool {
    port.is_none_or(|port| !matches!(end, Endpoint::Point(_)) && port.is_valid())
}

/// Whether a numeric draw.io marker size can be represented safely.
pub fn valid_connector_marker_size(size: f32) -> bool {
    size.is_finite() && (0.0..=MAX_CONNECTOR_MARKER_SIZE).contains(&size)
}

fn valid_marker_size(size: Option<f32>, marker: Option<ConnectorMarker>) -> bool {
    size.is_none_or(|size| marker.is_some() && valid_connector_marker_size(size))
}

fn connector_bounds(connector: &CanvasConnector) -> Option<Rect> {
    let mut points = connector.waypoints.to_vec();
    for end in [connector.from, connector.to] {
        if let Endpoint::Point(point) = end {
            points.push(point);
        }
    }
    points_bounds(&points)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardKind {
    #[default]
    Sticky,
    Text,
    Image,
}

/// Card presentation of a floating root topic: fixed size, text wraps inside.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Card {
    #[serde(default)]
    pub kind: CardKind,
    pub size: Vec2,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl Card {
    pub fn new(kind: CardKind, size: Vec2) -> Self {
        Self {
            kind,
            size,
            rotation: 0.0,
            color: None,
        }
    }
}

/// Root projection policy for outline-based consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RootProjection {
    /// Hidden-root sheets get a synthesized root titled with the sheet title.
    #[default]
    Synthesize,
}

/// Z-order command within a band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZOrder {
    Forward,
    Backward,
    Front,
    Back,
}

// ---------------------------------------------------------------------------------------
// Geometry helpers

/// Normalises degrees to `[0, 360)`; non-finite input becomes `0`.
pub fn normalize_rotation(degrees: f32) -> f32 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let r = degrees.rem_euclid(360.0);
    if r >= 360.0 { 0.0 } else { r }
}

/// Rotates `p` clockwise on screen (y down) by `degrees` around `center`.
pub fn rotate_around(p: Vec2, center: Vec2, degrees: f32) -> Vec2 {
    if degrees == 0.0 {
        return p;
    }
    let (s, c) = degrees.to_radians().sin_cos();
    let d = p - center;
    Vec2::new(center.x + d.x * c - d.y * s, center.y + d.x * s + d.y * c)
}

/// Corners of `rect` rotated around its centre (top-left, top-right, bottom-right, bottom-left).
pub fn rotated_corners(rect: Rect, degrees: f32) -> [Vec2; 4] {
    let c = rect.center();
    let m = rect.max();
    [
        rect.min,
        Vec2::new(m.x, rect.min.y),
        m,
        Vec2::new(rect.min.x, m.y),
    ]
    .map(|p| rotate_around(p, c, degrees))
}

/// Axis-aligned bounds of `rect` rotated around its centre.
pub fn rotated_bounds(rect: Rect, degrees: f32) -> Rect {
    if degrees == 0.0 {
        return rect;
    }
    points_bounds(&rotated_corners(rect, degrees)).unwrap_or(rect)
}

/// `true` if `p` lies inside `rect` rotated by `degrees` around its centre.
pub fn rotated_rect_contains(rect: Rect, degrees: f32, p: Vec2) -> bool {
    rect.contains(rotate_around(p, rect.center(), -degrees))
}

pub fn points_bounds(points: &[Vec2]) -> Option<Rect> {
    let first = *points.first()?;
    let (mut min, mut max) = (first, first);
    for p in &points[1..] {
        min = Vec2::new(min.x.min(p.x), min.y.min(p.y));
        max = Vec2::new(max.x.max(p.x), max.y.max(p.y));
    }
    Some(Rect::from_min_size(min, max - min))
}

/// Point halfway along an open polyline, measured by length.
pub fn polyline_midpoint(points: &[Vec2]) -> Option<Vec2> {
    let total: f32 = points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut left = total / 2.0;
    for w in points.windows(2) {
        let len = (w[1] - w[0]).length();
        if len >= left && len > 0.0 {
            return Some(w[0] + (w[1] - w[0]) * (left / len));
        }
        left -= len;
    }
    points.last().copied()
}

pub fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 <= f32::EPSILON {
        return (p - a).length();
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Distance to an open polyline (a single point counts as a dot).
pub fn distance_to_polyline(p: Vec2, points: &[Vec2]) -> f32 {
    match points {
        [] => f32::INFINITY,
        [a] => (p - *a).length(),
        _ => points
            .windows(2)
            .map(|w| distance_to_segment(p, w[0], w[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

/// Even-odd point in polygon test.
pub fn point_in_polygon(p: Vec2, polygon: &[Vec2]) -> bool {
    let mut inside = false;
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Distance to the closed outline of `polygon`.
pub fn distance_to_outline(p: Vec2, polygon: &[Vec2]) -> f32 {
    if polygon.len() < 2 {
        return distance_to_polyline(p, polygon);
    }
    let closing = distance_to_segment(p, polygon[polygon.len() - 1], polygon[0]);
    distance_to_polyline(p, polygon).min(closing)
}

fn valid_coordinate(v: f32) -> bool {
    v.is_finite() && v.abs() <= MAX_BOARD_COORDINATE
}

/// Whether a point is representable as a board position.
pub fn valid_board_position(position: Vec2) -> bool {
    valid_position(position)
}

fn valid_rect(rect: Rect) -> bool {
    valid_position(rect.min)
        && valid_coordinate(rect.size.x)
        && valid_coordinate(rect.size.y)
        && rect.size.x >= 0.0
        && rect.size.y >= 0.0
        && valid_position(rect.max())
}

fn valid_width(w: f32) -> bool {
    w.is_finite() && (MIN_STROKE_WIDTH..=MAX_STROKE_WIDTH).contains(&w)
}

fn valid_text(text: &str, what: &str) -> Result<(), String> {
    if text.chars().count() > MAX_BOARD_TEXT_CHARS {
        return Err(format!("{what} exceeds {MAX_BOARD_TEXT_CHARS} characters"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Validation

/// Validates one object in isolation (ranges, sizes, text lengths, ink data).
pub fn validate_object(object: &CanvasObject) -> Result<(), String> {
    let id = object.id;
    if !valid_rect(object.rect) {
        return Err(format!("canvas object {id} has an invalid frame"));
    }
    if !object.rotation.is_finite() || !(0.0..360.0).contains(&object.rotation) {
        return Err(format!("canvas object {id} has an invalid rotation"));
    }
    valid_text(&object.alt_text, "alt text")?;
    if let Some(smart) = &object.smart {
        if object.stencil.is_some() {
            return Err(format!(
                "canvas object {id} cannot carry both a stencil and a Smart Object"
            ));
        }
        if !matches!(object.kind, CanvasObjectKind::Shape { .. }) {
            return Err(format!(
                "canvas object {id} has a Smart Object but is not a shape"
            ));
        }
        smart
            .validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
    }
    if let Some(drawio) = &object.drawio {
        if drawio.is_empty() {
            return Err(format!("canvas object {id} has empty draw.io data"));
        }
        drawio
            .validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
    }
    if let Some(data) = &object.data {
        if data.is_empty() {
            return Err(format!("canvas object {id} has empty object data"));
        }
        data.validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
        // Each attribute has one owner, so export never writes a name twice.
        if let Some(drawio) = &object.drawio
            && drawio.attributes.iter().any(|(name, _)| {
                matches!(name.as_str(), "link" | "tags" | "placeholders")
                    || data.property(name).is_some()
            })
        {
            return Err(format!(
                "canvas object {id} has object data that repeats draw.io attributes"
            ));
        }
    }
    let style = &object.style;
    if !valid_width(style.stroke_width) {
        return Err(format!("canvas object {id} has an invalid stroke width"));
    }
    if !style.opacity.is_finite() || !(0.0..=1.0).contains(&style.opacity) {
        return Err(format!("canvas object {id} has an invalid opacity"));
    }
    if style.has_shape_style_effects() && !matches!(object.kind, CanvasObjectKind::Shape { .. }) {
        return Err(format!(
            "canvas object {id} has shape style effects but is not a shape"
        ));
    }
    if let Some(dash) = style.dash {
        crate::shape_style::DashPattern::new(dash.pattern.values())
            .map_err(|error| format!("canvas object {id}: {error}"))?;
    }
    if let Some(label_style) = &object.label_style {
        if !matches!(object.kind, CanvasObjectKind::Shape { .. }) {
            return Err(format!(
                "canvas object {id} has a label style but is not a shape"
            ));
        }
        label_style
            .validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
    }
    if let Some(rich) = &object.label_rich_text {
        if matches!(object.kind, CanvasObjectKind::Ink(_)) {
            return Err(format!(
                "canvas object {id} has rich label text but no label"
            ));
        }
        if rich.is_empty() {
            return Err(format!("canvas object {id} has empty rich label text"));
        }
        rich.validate(object.label())
            .map_err(|error| format!("canvas object {id}: {error}"))?;
        if object.label_syntax.is_some() {
            return Err(format!(
                "canvas object {id} cannot combine markup syntax with inline label formatting"
            ));
        }
    }
    if let Some(syntax) = &object.label_syntax {
        syntax
            .validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
        if syntax.profile != crate::markup::MarkupProfile::Label {
            return Err(format!(
                "canvas object {id} label markup must use the label profile"
            ));
        }
        if matches!(object.kind, CanvasObjectKind::Ink(_)) {
            return Err(format!("canvas object {id} has markup syntax but no label"));
        }
    }
    if let Some(rounding) = object.rounding
        && (!matches!(
            object.kind,
            CanvasObjectKind::Shape {
                shape: ShapeKind::Rectangle | ShapeKind::RoundedRectangle,
                ..
            }
        ) || !rounding.radius.is_finite()
            || !(0.0..=MAX_BOARD_COORDINATE).contains(&rounding.radius)
            || if rounding.is_standard() {
                rounding.mode == ShapeRoundingMode::Stencil
            } else {
                rounding.mode != ShapeRoundingMode::Stencil
                    || rounding.rounded_perimeter
                    || rounding.radius.fract() != 0.0
            })
    {
        return Err(format!("canvas object {id} has invalid shape rounding"));
    }
    if object.rectangle_sides.is_some()
        && (!matches!(
            object.kind,
            CanvasObjectKind::Shape {
                shape: ShapeKind::Rectangle,
                ..
            }
        ) || object.rounding.is_some())
    {
        return Err(format!(
            "canvas object {id} has invalid rectangle outline sides"
        ));
    }
    if let Some(margin) = object.double_ellipse_margin
        && (!matches!(
            object.kind,
            CanvasObjectKind::Shape {
                shape: ShapeKind::DoubleEllipse,
                ..
            }
        ) || !margin.is_finite()
            || !(0.0..=MAX_BOARD_COORDINATE).contains(&margin))
    {
        return Err(format!(
            "canvas object {id} has invalid double-ellipse inset"
        ));
    }
    if let Some(stencil) = &object.stencil {
        if !matches!(object.kind, CanvasObjectKind::Shape { .. })
            || object.rounding.is_some()
            || object.rectangle_sides.is_some()
            || object.double_ellipse_margin.is_some()
        {
            return Err(format!("canvas object {id} has an invalid stencil"));
        }
        stencil
            .validate()
            .map_err(|error| format!("canvas object {id}: {error}"))?;
    }
    match &object.kind {
        CanvasObjectKind::Shape { label, .. } => valid_text(label, "shape label")?,
        CanvasObjectKind::Ink(ink) => {
            if ink.points.is_empty() {
                return Err(format!("ink stroke {id} has no points"));
            }
            if ink.points.len() > MAX_STROKE_POINTS {
                return Err(format!("ink stroke exceeds {MAX_STROKE_POINTS} points"));
            }
            if !valid_width(ink.width) {
                return Err(format!("ink stroke {id} has an invalid width"));
            }
            if ink.points.iter().any(|p| !valid_position(*p)) {
                return Err(format!("ink stroke {id} has an invalid point"));
            }
            if let Some(pressure) = &ink.pressure
                && (pressure.len() != ink.points.len()
                    || pressure
                        .iter()
                        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)))
            {
                return Err(format!("ink stroke {id} has invalid pressure data"));
            }
        }
        CanvasObjectKind::Connector(c) => {
            valid_text(&c.label, "connector label")?;
            if !valid_connector_port(c.from, c.from_port) || !valid_connector_port(c.to, c.to_port)
            {
                return Err(format!("connector {id} has an invalid fixed port"));
            }
            if !valid_width(c.width) {
                return Err(format!("connector {id} has an invalid width"));
            }
            if (c.start_marker.is_some() && !c.arrow_start)
                || (c.end_marker.is_some() && !c.arrow_end)
            {
                return Err(format!(
                    "connector {id} marker conflicts with its arrow flag"
                ));
            }
            if !valid_marker_size(c.start_marker_size, c.start_marker)
                || !valid_marker_size(c.end_marker_size, c.end_marker)
            {
                return Err(format!("connector {id} has an invalid marker size"));
            }
            if (c.start_marker_unfilled && c.start_marker.is_none())
                || (c.end_marker_unfilled && c.end_marker.is_none())
            {
                return Err(format!("connector {id} has an invalid marker fill"));
            }
            if c.line_jumps.is_some_and(|jumps| !jumps.is_valid()) {
                return Err(format!("connector {id} has an invalid line jump size"));
            }
            if c.edge_shape.is_some_and(|shape| !shape.is_valid()) {
                return Err(format!("connector {id} has an invalid edge shape"));
            }
            if !valid_connector_labels(c.label_placement, &c.extra_labels) {
                return Err(format!("connector {id} has invalid labels"));
            }
            if c.waypoints.len() > MAX_CONNECTOR_WAYPOINTS {
                return Err(format!(
                    "connector {id} exceeds {MAX_CONNECTOR_WAYPOINTS} waypoints"
                ));
            }
            if c.waypoints.iter().any(|point| !valid_position(*point)) {
                return Err(format!("connector {id} has an invalid waypoint"));
            }
            for end in [c.from, c.to] {
                match end {
                    Endpoint::Point(p) if !valid_position(p) => {
                        return Err(format!("connector {id} has an invalid end point"));
                    }
                    Endpoint::Object(o) if o == id => {
                        return Err(format!("connector {id} is connected to itself"));
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

/// Validates a card in isolation.
pub fn validate_card(card: &Card) -> Result<(), String> {
    if !card.size.x.is_finite()
        || !card.size.y.is_finite()
        || card.size.x < MIN_CARD_SIZE
        || card.size.y < MIN_CARD_SIZE
        || card.size.x > MAX_BOARD_COORDINATE
        || card.size.y > MAX_BOARD_COORDINATE
    {
        return Err("card size must be finite and at least 16 by 16".into());
    }
    if !card.rotation.is_finite() || !(0.0..360.0).contains(&card.rotation) {
        return Err("card rotation is invalid".into());
    }
    Ok(())
}

/// Board limits and invariants of a sheet: root mode/anchor, cards, board settings and
/// the canvas layer. Called by [`Sheet::validate`] (import, paste) and by every
/// [`crate::Document`] edit.
pub fn validate_board(sheet: &Sheet) -> Result<(), String> {
    crate::sankey::evaluate(sheet)?;
    let board = &sheet.board;
    if !board.grid_size.is_finite() || !(MIN_GRID_SIZE..=MAX_GRID_SIZE).contains(&board.grid_size) {
        return Err("board grid size is out of range".into());
    }
    if sheet.root_mode == SheetRootMode::Hidden {
        if sheet.fim.is_some() {
            return Err("FIM documents always show their central topic".into());
        }
        validate_anchor(sheet)?;
    }
    let floating: HashSet<_> = sheet.floating.iter().copied().collect();
    for (id, topic) in &sheet.topics {
        if let Some(card) = &topic.card {
            validate_card(card)?;
            if *id == sheet.root || topic.parent.is_some() || !floating.contains(id) {
                return Err(format!("card topic {id} is not a floating root"));
            }
        }
    }
    let canvas = &sheet.canvas;
    if !canvas.scene.is_empty() {
        SceneHierarchy::from_canvas(canvas)?;
        crate::scene_table::validate_geometry(canvas)?;
    }
    if sheet.has_scene_collapse() && sheet.has_sankey() {
        return Err("collapse does not support Sankey sheets".into());
    }
    if canvas.objects.len() > MAX_CANVAS_OBJECTS {
        return Err(format!("canvas exceeds {MAX_CANVAS_OBJECTS} objects"));
    }
    if canvas.groups.len() > MAX_CANVAS_GROUPS {
        return Err(format!("canvas exceeds {MAX_CANVAS_GROUPS} groups"));
    }
    if canvas.card_states.len() > MAX_CARD_STATES {
        return Err(format!("canvas exceeds {MAX_CARD_STATES} card states"));
    }
    let mut groups = HashSet::new();
    for g in &canvas.groups {
        if !groups.insert(g.id) {
            return Err(format!("duplicate canvas group id {}", g.id));
        }
        if let Some(source) = &g.drawio_source_id {
            crate::drawio_passthrough::valid_id(source, "draw.io group id")?;
            if matches!(source.as_str(), "0" | "1") {
                return Err("draw.io group id is reserved".into());
            }
        }
    }
    let mut ids = HashMap::new();
    let mut group_counts: HashMap<CanvasGroupId, usize> = HashMap::new();
    let mut total_points = 0usize;
    let mut total_waypoints = 0usize;
    let mut drawio_bytes = sheet.drawio.as_ref().map_or(0, |page| page.byte_len());
    for zone in &sheet.zones {
        drawio_bytes =
            drawio_bytes.saturating_add(zone.drawio_source_id.as_ref().map_or(0, String::len));
    }
    for topic in sheet.topics.values() {
        drawio_bytes =
            drawio_bytes.saturating_add(topic.drawio_source_id.as_ref().map_or(0, String::len));
    }
    for group in &canvas.groups {
        drawio_bytes =
            drawio_bytes.saturating_add(group.drawio_source_id.as_ref().map_or(0, String::len));
    }
    if drawio_bytes > crate::drawio_passthrough::MAX_SHEET_PASSTHROUGH_BYTES {
        return Err("draw.io passthrough of the sheet is too large".into());
    }
    if let Some(page) = &sheet.drawio {
        if page.is_empty() {
            return Err("sheet has empty draw.io data".into());
        }
        page.validate()?;
    }
    for o in &canvas.objects {
        if ids
            .insert(o.id, matches!(o.kind, CanvasObjectKind::Shape { .. }))
            .is_some()
        {
            return Err(format!("duplicate canvas object id {}", o.id));
        }
        validate_object(o)?;
        if let Some(drawio) = &o.drawio {
            drawio_bytes = drawio_bytes.saturating_add(drawio.byte_len());
            if drawio_bytes > crate::drawio_passthrough::MAX_SHEET_PASSTHROUGH_BYTES {
                return Err("draw.io passthrough of the sheet is too large".into());
            }
        }
        if let CanvasObjectKind::Ink(ink) = &o.kind {
            total_points = total_points.saturating_add(ink.points.len());
            if total_points > MAX_TOTAL_INK_POINTS {
                return Err(format!(
                    "ink exceeds {MAX_TOTAL_INK_POINTS} points per sheet"
                ));
            }
        }
        if let CanvasObjectKind::Connector(connector) = &o.kind {
            total_waypoints = total_waypoints.saturating_add(connector.waypoints.len());
            if total_waypoints > MAX_TOTAL_CONNECTOR_WAYPOINTS {
                return Err(format!(
                    "connectors exceed {MAX_TOTAL_CONNECTOR_WAYPOINTS} waypoints per sheet"
                ));
            }
        }
        if let Some(g) = o.group {
            if !groups.contains(&g) {
                return Err(format!(
                    "canvas object {} references missing group {g}",
                    o.id
                ));
            }
            *group_counts.entry(g).or_default() += 1;
        }
    }
    let mut card_ids = HashSet::new();
    let mut card_groups = HashSet::new();
    for state in &canvas.card_states {
        if !card_ids.insert(state.topic) {
            return Err(format!("duplicate board state for card {}", state.topic));
        }
        let is_card = state.topic != sheet.root
            && floating.contains(&state.topic)
            && sheet
                .topic(state.topic)
                .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some());
        if !is_card {
            return Err(format!(
                "board state references non-card topic {}",
                state.topic
            ));
        }
        if let Some(group) = state.group {
            if !groups.contains(&group) {
                return Err(format!(
                    "card {} references missing group {group}",
                    state.topic
                ));
            }
            *group_counts.entry(group).or_default() += 1;
            card_groups.insert(group);
        }
    }
    // Older files could contain object-only groups with fewer than two members;
    // retain their load compatibility while rejecting malformed new card groups.
    for group in card_groups {
        if group_counts.get(&group).copied().unwrap_or_default() < 2 {
            return Err(format!("canvas group {group} has fewer than two members"));
        }
    }
    for o in &canvas.objects {
        if let CanvasObjectKind::Connector(c) = &o.kind {
            for (end, port) in [(c.from, c.from_port), (c.to, c.to_port)] {
                match end {
                    Endpoint::Topic(t) if !sheet.contains(t) || sheet.is_anchor(t) => {
                        return Err(format!("connector {} references missing topic {t}", o.id));
                    }
                    Endpoint::Object(x) if !ids.contains_key(&x) => {
                        return Err(format!("connector {} references missing object {x}", o.id));
                    }
                    Endpoint::Object(x) if port.is_some() && ids.get(&x) == Some(&false) => {
                        return Err(format!("fixed connector port target {x} is not a shape"));
                    }
                    _ => {}
                }
            }
        }
    }
    crate::board_layers::validate_layers(canvas)?;
    crate::scene::validate_connector_cycles(sheet)?;
    Ok(())
}

/// A legacy title may remain on a hidden anchor, but is never exposed as board content.
fn validate_anchor(sheet: &Sheet) -> Result<(), String> {
    if let Some(reason) = anchor_content(sheet, false) {
        return Err(format!("hidden central topic must be empty ({reason})"));
    }
    Ok(())
}

/// First kind of content that prevents the root from being an anchor.
fn anchor_content(sheet: &Sheet, include_title: bool) -> Option<&'static str> {
    let root = sheet.root;
    let t = sheet.topic(root)?;
    let checks: [(bool, &'static str); 17] = [
        (include_title && !t.title.is_empty(), "title"),
        (!t.children.is_empty(), "children"),
        (t.notes.is_some(), "notes"),
        (!t.labels.is_empty(), "labels"),
        (!t.markers.is_empty(), "markers"),
        (t.image.is_some(), "image"),
        (t.attachment.is_some(), "attachment"),
        (t.todo.is_some(), "to-do"),
        (t.hyperlink.is_some(), "hyperlink"),
        (t.child_numbering.is_some(), "numbering"),
        (t.card.is_some(), "card"),
        (
            sheet
                .relationships
                .iter()
                .any(|r| r.from == root || r.to == root),
            "relationships",
        ),
        (
            sheet.boundaries.iter().any(|b| b.parent == root),
            "boundaries",
        ),
        (
            sheet.summaries.iter().any(|s| s.parent == root),
            "summaries",
        ),
        (
            sheet.scheduling.tasks.contains_key(&root)
                || sheet
                    .scheduling
                    .dependencies
                    .iter()
                    .any(|d| d.predecessor == root || d.successor == root),
            "tasks",
        ),
        (
            sheet
                .presentation
                .slides
                .iter()
                .any(|s| s.source == PresentationSource::Branch(root)),
            "slides",
        ),
        (
            sheet.canvas.objects.iter().any(|object| {
                if let CanvasObjectKind::Connector(connector) = &object.kind {
                    connector.from == Endpoint::Topic(root) || connector.to == Endpoint::Topic(root)
                } else {
                    false
                }
            }),
            "connectors",
        ),
    ];
    checks
        .into_iter()
        .find(|(present, _)| *present)
        .map(|(_, reason)| reason)
}

/// Masks free text of the canvas layer (see [`crate::Workbook::masked_copy`]).
pub(crate) fn mask_canvas(sheet: &mut Sheet) {
    for group in &mut sheet.canvas.groups {
        group.drawio_source_id = None;
    }
    for (index, layer) in sheet.canvas.layers.iter_mut().enumerate() {
        layer.name = format!("Layer {}", index + 1);
        layer.source_id = None;
    }
    for (index, object) in sheet.canvas.objects.iter_mut().enumerate() {
        object.alt_text.clear();
        // Package programs and metadata can contain private text; use the legacy fallback.
        object.stencil = None;
        object.drawio = None;
        object.data = None;
        object.label_rich_text = None;
        match &mut object.kind {
            CanvasObjectKind::Shape { label, .. } if !label.is_empty() => {
                *label = format!("Shape {}", index + 1);
            }
            CanvasObjectKind::Connector(c) => {
                if !c.label.is_empty() {
                    c.label = format!("Connector {}", index + 1);
                }
                for (n, label) in c.extra_labels.iter_mut().enumerate() {
                    label.text = format!("Connector {} label {}", index + 1, n + 2);
                    label.rich_text = None;
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------
// Root queries and board edits

impl Sheet {
    /// `true` for the invisible root of a Hidden-mode sheet.
    pub fn is_anchor(&self, id: TopicId) -> bool {
        self.root_mode == SheetRootMode::Hidden && id == self.root
    }

    /// Presentation branches can originate in the central tree or a floating tree.
    pub fn is_presentation_branch(&self, id: TopicId) -> bool {
        self.contains(id)
            && !self.is_anchor(id)
            && (self.main_branch_of(id).is_some() || self.floating.contains(&self.top_of(id)))
    }

    /// Content roots in reading order: `[root]` in Central mode; in Hidden mode the
    /// floating roots, zone members first (by zone order), then the rest, each by y, x.
    pub fn semantic_roots(&self) -> Vec<TopicId> {
        if self.root_mode == SheetRootMode::Central {
            return vec![self.root];
        }
        let pos = |id: &TopicId| self.topic(*id).and_then(|t| t.position).unwrap_or_default();
        let by_reading = |a: &TopicId, b: &TopicId| {
            let (pa, pb) = (pos(a), pos(b));
            pa.y.total_cmp(&pb.y)
                .then(pa.x.total_cmp(&pb.x))
                .then(a.cmp(b))
        };
        let floating: HashSet<_> = self.floating.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for zone in &self.zones {
            let mut members: Vec<_> = zone
                .roots
                .iter()
                .copied()
                .filter(|r| floating.contains(r) && seen.insert(*r))
                .collect();
            members.sort_by(by_reading);
            out.extend(members);
        }
        let mut rest: Vec<_> = self
            .floating
            .iter()
            .copied()
            .filter(|r| self.contains(*r) && seen.insert(*r))
            .collect();
        rest.sort_by(by_reading);
        out.extend(rest);
        out
    }

    /// The single root used by features that need exactly one (`None` on an empty board).
    pub fn primary_content_root(&self) -> Option<TopicId> {
        match self.root_mode {
            SheetRootMode::Central => Some(self.root),
            SheetRootMode::Hidden => self.semantic_roots().first().copied(),
        }
    }

    /// Root (Central mode only) followed by every floating root.
    pub fn all_content_roots(&self) -> Vec<TopicId> {
        let mut v = Vec::with_capacity(self.floating.len() + 1);
        if self.root_mode == SheetRootMode::Central {
            v.push(self.root);
        }
        v.extend(self.floating.iter().copied().filter(|f| self.contains(*f)));
        v
    }

    /// Roots shown in topic-oriented views, including detached summary trees.
    pub fn content_top_level_ids(&self) -> Vec<TopicId> {
        if self.root_mode == SheetRootMode::Central {
            return self.top_level_ids();
        }
        let mut roots = self.semantic_roots();
        roots.extend(self.summaries.iter().map(|summary| summary.topic));
        roots
    }

    /// Content topics in document order, including collapsed descendants.
    pub fn content_ids_ordered(&self) -> Vec<TopicId> {
        self.content_top_level_ids()
            .into_iter()
            .flat_map(|id| self.subtree_ids(id))
            .collect()
    }

    /// All content topics, excluding the invisible anchor.
    pub fn content_topics(&self) -> impl Iterator<Item = &Topic> {
        self.topics
            .values()
            .filter(|topic| !self.is_anchor(topic.id))
    }

    /// Topics in document order that are not the anchor and not hidden by a collapsed
    /// ancestor.
    pub fn visible_topic_ids(&self) -> Vec<TopicId> {
        self.content_ids_ordered()
            .into_iter()
            .filter(|id| self.is_visible(*id))
            .collect()
    }

    pub fn alloc_canvas_object_id(&mut self) -> CanvasObjectId {
        CanvasObjectId(self.alloc())
    }

    pub fn alloc_canvas_group_id(&mut self) -> CanvasGroupId {
        CanvasGroupId(self.alloc())
    }

    /// Why the central topic cannot be hidden directly (`None` = it can).
    pub fn central_topic_content(&self) -> Option<&'static str> {
        anchor_content(self, true)
    }

    /// Switches to Hidden mode. If the root carries content, it is first moved into a new
    /// floating topic at the root position (children, notes, links, relationships,
    /// boundaries, summaries, tasks, connectors and root branch slides are retargeted).
    /// Returns that new topic. Callers wrap this in one edit.
    pub fn hide_central_topic(&mut self) -> Result<Option<TopicId>, String> {
        if self.fim.is_some() {
            return Err("FIM documents always show their central topic".into());
        }
        if self.root_mode == SheetRootMode::Hidden {
            return Ok(None);
        }
        if anchor_content(self, true).is_none() {
            self.root_mode = SheetRootMode::Hidden;
            return Ok(None);
        }
        let root = self.root;
        let id = self.alloc_topic_id();
        let old = self.topics.get_mut(&root).expect("root exists");
        let mut moved = Topic::new(id, std::mem::take(&mut old.title));
        moved.children = std::mem::take(&mut old.children);
        moved.collapsed = std::mem::take(&mut old.collapsed);
        moved.notes = old.notes.take();
        moved.labels = std::mem::take(&mut old.labels);
        moved.markers = std::mem::take(&mut old.markers);
        moved.marker_colors = std::mem::take(&mut old.marker_colors);
        moved.hyperlink = old.hyperlink.take();
        moved.style = old.style.clone();
        moved.structure = Some(old.structure.unwrap_or(self.structure));
        moved.todo = old.todo.take();
        moved.image = old.image.take();
        moved.attachment = old.attachment.take();
        moved.image_size = old.image_size.take();
        moved.image_below = std::mem::take(&mut old.image_below);
        moved.child_numbering = old.child_numbering.take();
        old.card = None;
        old.structure = None;
        moved.position = Some(Vec2::ZERO);
        for child in moved.children.clone() {
            if let Some(c) = self.topics.get_mut(&child) {
                c.parent = Some(id);
            }
        }
        self.topics.insert(id, moved);
        self.floating.push(id);
        for r in &mut self.relationships {
            if r.from == root {
                r.from = id;
            }
            if r.to == root {
                r.to = id;
            }
        }
        for b in &mut self.boundaries {
            if b.parent == root {
                b.parent = id;
            }
        }
        for s in &mut self.summaries {
            if s.parent == root {
                s.parent = id;
            }
        }
        if let Some(task) = self.scheduling.tasks.remove(&root) {
            self.scheduling.tasks.insert(id, task);
        }
        for d in &mut self.scheduling.dependencies {
            if d.predecessor == root {
                d.predecessor = id;
            }
            if d.successor == root {
                d.successor = id;
            }
        }
        for slide in &mut self.presentation.slides {
            if slide.source == PresentationSource::Branch(root) {
                slide.source = PresentationSource::Branch(id);
            }
        }
        for o in &mut self.canvas.objects {
            if let CanvasObjectKind::Connector(c) = &mut o.kind {
                for end in [&mut c.from, &mut c.to] {
                    if *end == Endpoint::Topic(root) {
                        *end = Endpoint::Topic(id);
                    }
                }
            }
        }
        self.root_mode = SheetRootMode::Hidden;
        Ok(Some(id))
    }

    /// Restores Central mode; a legacy anchor title is preserved and becomes visible.
    pub fn show_central_topic(&mut self) {
        self.root_mode = SheetRootMode::Central;
    }

    pub fn set_board_settings(&mut self, settings: BoardSettings) -> Result<(), String> {
        if !settings.grid_size.is_finite()
            || !(MIN_GRID_SIZE..=MAX_GRID_SIZE).contains(&settings.grid_size)
        {
            return Err("board grid size is out of range".into());
        }
        self.board = settings;
        Ok(())
    }

    /// Maps a selectable topic to a board member only when it is a floating card.
    pub fn board_member_for_topic(&self, id: TopicId) -> Option<BoardMember> {
        (id != self.root
            && self
                .topic(id)
                .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some())
            && self.is_floating(id))
        .then_some(BoardMember::Card(id))
    }

    /// Returns the member's group, if any. Invalid members, including the hidden
    /// anchor, are never exposed as board members.
    pub fn board_member_group(&self, member: BoardMember) -> Option<CanvasGroupId> {
        match member {
            BoardMember::Card(id) => self
                .board_member_for_topic(id)
                .and_then(|_| self.canvas.card_state(id))
                .and_then(|state| state.group),
            BoardMember::Object(id) => self.canvas.object(id).and_then(|object| object.group),
        }
    }

    /// A member is locked directly or through its group.
    pub fn is_board_member_locked(&self, member: BoardMember) -> bool {
        match member {
            BoardMember::Card(id) => self.canvas.card_state(id).is_some_and(|state| {
                self.board_member_for_topic(id).is_some()
                    && (state.locked
                        || state
                            .group
                            .and_then(|group| self.canvas.group(group))
                            .is_some_and(|group| group.locked))
            }),
            BoardMember::Object(id) => self.canvas.is_locked(id),
        }
    }

    /// Members of a group: objects in canvas order, then cards in floating order.
    pub fn board_group_members(&self, group: CanvasGroupId) -> Vec<BoardMember> {
        if self.canvas.group(group).is_none() {
            return Vec::new();
        }
        let cards: HashSet<_> = self
            .canvas
            .card_states
            .iter()
            .filter(|state| state.group == Some(group))
            .map(|state| state.topic)
            .collect();
        let mut members: Vec<_> = self
            .canvas
            .objects
            .iter()
            .filter(|object| object.group == Some(group))
            .map(|object| BoardMember::Object(object.id))
            .collect();
        members.extend(
            self.floating
                .iter()
                .copied()
                .filter(|id| {
                    cards.contains(id)
                        && *id != self.root
                        && self
                            .topic(*id)
                            .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some())
                })
                .map(BoardMember::Card),
        );
        members
    }

    fn validate_board_selection(
        &self,
        members: &[BoardMember],
    ) -> Result<HashSet<BoardMember>, String> {
        let selected: HashSet<_> = members.iter().copied().collect();
        if selected.is_empty() {
            return Err("nothing selected".into());
        }
        let objects: HashSet<_> = self.canvas.objects.iter().map(|object| object.id).collect();
        let cards: HashSet<_> = self
            .floating
            .iter()
            .copied()
            .filter(|id| {
                *id != self.root
                    && self
                        .topic(*id)
                        .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some())
            })
            .collect();
        for member in &selected {
            match member {
                BoardMember::Card(id) if !cards.contains(id) => {
                    return Err(format!("floating card {id} not found"));
                }
                BoardMember::Object(id) if !objects.contains(id) => {
                    return Err(format!("canvas object {id} not found"));
                }
                _ => {}
            }
        }
        Ok(selected)
    }

    /// Expands a selection to complete groups, deduplicated and in the same
    /// stable order as [`Sheet::board_group_members`].
    pub fn expand_board_selection(
        &self,
        members: &[BoardMember],
    ) -> Result<Vec<BoardMember>, String> {
        let selected = self.validate_board_selection(members)?;
        let mut groups = HashSet::new();
        for object in &self.canvas.objects {
            if selected.contains(&BoardMember::Object(object.id))
                && let Some(group) = object.group
            {
                groups.insert(group);
            }
        }
        for state in &self.canvas.card_states {
            if selected.contains(&BoardMember::Card(state.topic))
                && let Some(group) = state.group
            {
                groups.insert(group);
            }
        }
        let group_cards: HashSet<_> = self
            .canvas
            .card_states
            .iter()
            .filter(|state| state.group.is_some_and(|group| groups.contains(&group)))
            .map(|state| state.topic)
            .collect();
        let mut expanded: Vec<_> = self
            .canvas
            .objects
            .iter()
            .filter(|object| {
                selected.contains(&BoardMember::Object(object.id))
                    || object.group.is_some_and(|group| groups.contains(&group))
            })
            .map(|object| BoardMember::Object(object.id))
            .collect();
        expanded.extend(
            self.floating
                .iter()
                .copied()
                .filter(|id| {
                    *id != self.root
                        && (selected.contains(&BoardMember::Card(*id)) || group_cards.contains(id))
                        && self
                            .topic(*id)
                            .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some())
                })
                .map(BoardMember::Card),
        );
        Ok(expanded)
    }

    fn require_board_members_unlocked(&self, members: &[BoardMember]) -> Result<(), String> {
        let selected: HashSet<_> = members.iter().copied().collect();
        let locked_groups: HashSet<_> = self
            .canvas
            .groups
            .iter()
            .filter(|group| group.locked)
            .map(|group| group.id)
            .collect();
        let scene_objects: Vec<_> = members
            .iter()
            .filter_map(|member| match member {
                BoardMember::Object(id) => Some(*id),
                _ => None,
            })
            .collect();
        if !self.canvas.scene.is_empty() && !scene_objects.is_empty() {
            SceneHierarchy::from_canvas(&self.canvas)?
                .require_unlocked_selection(&scene_objects)?;
        }
        for object in &self.canvas.objects {
            if selected.contains(&BoardMember::Object(object.id))
                && self.canvas.scene.is_empty()
                && (object.locked
                    || self.canvas.is_layer_locked(object.layer)
                    || object
                        .group
                        .is_some_and(|group| locked_groups.contains(&group)))
            {
                return Err(format!("canvas object {} is locked", object.id));
            }
        }
        for state in &self.canvas.card_states {
            if selected.contains(&BoardMember::Card(state.topic))
                && (state.locked
                    || state
                        .group
                        .is_some_and(|group| locked_groups.contains(&group)))
            {
                return Err(format!("card {} is locked", state.topic));
            }
        }
        Ok(())
    }

    pub(crate) fn require_unlocked_board_selection(
        &self,
        members: &[BoardMember],
    ) -> Result<(), String> {
        if self.canvas.groups.is_empty() && self.canvas.scene.is_empty() {
            if members.is_empty() {
                return Err("nothing selected".into());
            }
            for member in members {
                match *member {
                    BoardMember::Object(id) if self.canvas.object(id).is_none() => {
                        return Err(format!("canvas object {id} not found"));
                    }
                    BoardMember::Card(id) if self.board_member_for_topic(id) != Some(*member) => {
                        return Err(format!("floating card {id} not found"));
                    }
                    _ => {}
                }
                if self.is_board_member_locked(*member) {
                    return Err(match member {
                        BoardMember::Card(id) => format!("card {id} is locked"),
                        BoardMember::Object(id) => format!("canvas object {id} is locked"),
                    });
                }
            }
            return Ok(());
        }
        let expanded = self.expand_board_selection(members)?;
        self.require_board_members_unlocked(&expanded)
    }

    /// Sets or clears the card presentation of a floating root.
    pub fn set_topic_card(&mut self, id: TopicId, card: Option<Card>) -> Result<(), String> {
        if self.is_anchor(id) {
            return Err("the hidden central topic is not a card".into());
        }
        let current = self
            .topic(id)
            .ok_or_else(|| format!("topic {id} not found"))?;
        if current.card.is_some() {
            self.require_unlocked_board_selection(&[BoardMember::Card(id)])?;
        }
        if !current.inline_text.is_empty()
            && !card.is_some_and(|card| matches!(card.kind, CardKind::Sticky | CardKind::Text))
        {
            return Err(crate::rich_text::FORMATTED_CARD_REQUIRED.into());
        }
        if let Some(card) = &card {
            validate_card(card)?;
            if id == self.root || self.parent(id).is_some() || !self.floating.contains(&id) {
                return Err(format!("topic {id} is not a floating root"));
            }
        }
        let topic = self.topic_mut(id).expect("checked");
        topic.card = card.map(|mut c| {
            c.rotation = normalize_rotation(c.rotation);
            c
        });
        if card.is_none() {
            self.remove_card_board_states(&HashSet::from([id]));
        }
        Ok(())
    }

    /// Adds a floating card topic centred at `center`.
    pub fn add_card(&mut self, title: &str, center: Vec2, card: Card) -> Result<TopicId, String> {
        validate_card(&card)?;
        if !valid_position(center) {
            return Err("card position is out of range".into());
        }
        let id = self.add_floating(title, center);
        self.set_topic_card(id, Some(card))?;
        Ok(id)
    }

    /// Inserts `object` (its id is replaced by a fresh one) on top of its band.
    pub fn add_canvas_object(
        &mut self,
        mut object: CanvasObject,
    ) -> Result<CanvasObjectId, String> {
        if self.canvas.objects.len() >= MAX_CANVAS_OBJECTS {
            return Err(format!("canvas exceeds {MAX_CANVAS_OBJECTS} objects"));
        }
        let mut resources = self.resources.clone();
        if let Some(stencil) = &mut object.stencil {
            if stencil.package_resource.is_some() {
                stencil.hydrate_package(&resources)?;
            } else if !stencil.is_installed_builtin()
                && let Some(package) = stencil.resolved_package().cloned()
            {
                let closure = package
                    .definition_closure(&[&stencil.definition])
                    .map_err(|error| error.to_string())?;
                let bytes = serde_json::to_vec(&closure).map_err(|error| error.to_string())?;
                let resource = crate::resources::Resource::new(
                    "stencil-package.json",
                    "application/json",
                    bytes,
                )?;
                let reference = resources.insert(resource)?;
                stencil.package_resource = Some(reference.clone());
                stencil.set_embedded_package(std::sync::Arc::new(closure), reference);
            }
        }
        if let Some(smart) = &mut object.smart
            && smart.view.package_resource.is_none()
            && let Some(definition) =
                crate::smart_view::builtin_smart_view(&smart.view.package, &smart.view.definition)
            && definition.content_hash() == smart.view.definition_hash.to_ascii_lowercase()
        {
            let bytes = serde_json::to_vec(definition).map_err(|error| error.to_string())?;
            let resource =
                crate::resources::Resource::new("smart-view.json", "application/json", bytes)?;
            smart.view.package_resource = Some(resources.insert(resource)?);
        }
        if !object.rotation.is_finite() {
            return Err("rotation must be finite".into());
        }
        if let Some(layer) = object.layer
            && self.canvas.board_layer(layer).is_none()
        {
            return Err(format!("board layer {layer} not found"));
        }
        object.id = self.alloc_canvas_object_id();
        object.rotation = normalize_rotation(object.rotation);
        object.group = None;
        validate_object(&object)?;
        if let CanvasObjectKind::Ink(ink) = &object.kind
            && self
                .canvas
                .ink_point_count()
                .saturating_add(ink.points.len())
                > MAX_TOTAL_INK_POINTS
        {
            return Err(format!(
                "ink exceeds {MAX_TOTAL_INK_POINTS} points per sheet"
            ));
        }
        if let CanvasObjectKind::Connector(c) = &object.kind {
            if !c.waypoints.is_empty()
                && self
                    .canvas
                    .connector_waypoint_count()
                    .saturating_add(c.waypoints.len())
                    > MAX_TOTAL_CONNECTOR_WAYPOINTS
            {
                return Err(format!(
                    "connectors exceed {MAX_TOTAL_CONNECTOR_WAYPOINTS} waypoints per sheet"
                ));
            }
            for (end, port) in [(c.from, c.from_port), (c.to, c.to_port)] {
                self.check_endpoint(end)?;
                self.check_connector_port_target(end, port)?;
            }
        }
        let id = object.id;
        if self.canvas.scene.is_empty() {
            self.canvas.objects.push(object);
            self.canvas.normalize_layer_order();
        } else {
            let hierarchy = SceneHierarchy::from_canvas(&self.canvas)?;
            let parent = match &object.kind {
                CanvasObjectKind::Connector(connector) => match (connector.from, connector.to) {
                    (Endpoint::Object(from), Endpoint::Object(to)) => {
                        hierarchy.nearest_common_container(from, to)?
                    }
                    _ => None,
                },
                _ => None,
            };
            if let Some(parent) = parent {
                hierarchy.require_unlocked_selection(&[parent])?;
            }
            let mut candidate = self.canvas.clone();
            candidate.objects.push(object);
            if let Some(parent) = parent {
                candidate.scene.parents.insert(id, parent);
            }
            self.canvas = SceneHierarchy::from_canvas(&candidate)?.stored_canvas();
        }
        self.resources = resources;
        Ok(id)
    }

    /// Adds a Smart Object and its table as one sheet mutation.
    pub fn add_smart_object(
        &mut self,
        object: CanvasObject,
        table: crate::data_table::DataTable,
    ) -> Result<CanvasObjectId, String> {
        let smart = object
            .smart
            .as_ref()
            .ok_or("Smart Object reference is required")?;
        if smart.table != table.id {
            return Err("Smart Object references a different data table".into());
        }
        let mut candidate = self.clone();
        if candidate.data_tables.contains_key(&table.id) {
            return Err(format!("data table {} already exists", table.id));
        }
        candidate.data_tables.insert(
            table.id,
            crate::data_table::DataTableRecord::from_table(table)?,
        );
        let id = candidate.add_canvas_object(object)?;
        candidate.validate_data_tables()?;
        *self = candidate;
        Ok(id)
    }

    fn check_endpoint(&self, end: Endpoint) -> Result<(), String> {
        match end {
            Endpoint::Topic(t) if !self.contains(t) || self.is_anchor(t) => {
                Err(format!("topic {t} not found"))
            }
            Endpoint::Object(o) if self.canvas.object(o).is_none() => {
                Err(format!("canvas object {o} not found"))
            }
            Endpoint::Point(p) if !valid_position(p) => Err("connector point out of range".into()),
            _ => Ok(()),
        }
    }

    fn check_connector_port_target(
        &self,
        end: Endpoint,
        port: Option<ConnectorPort>,
    ) -> Result<(), String> {
        if port.is_some()
            && let Endpoint::Object(id) = end
            && !self
                .canvas
                .object(id)
                .is_some_and(|object| matches!(object.kind, CanvasObjectKind::Shape { .. }))
        {
            return Err(format!("fixed connector port target {id} is not a shape"));
        }
        Ok(())
    }

    pub(crate) fn require_unlocked(&self, ids: &[CanvasObjectId]) -> Result<(), String> {
        if !self.canvas.scene.is_empty() && !ids.is_empty() {
            SceneHierarchy::from_canvas(&self.canvas)?.require_unlocked_selection(ids)?;
            let members: Vec<_> = ids.iter().copied().map(BoardMember::Object).collect();
            return self.require_unlocked_board_selection(&members);
        }
        for id in ids {
            if self.canvas.object(*id).is_none() {
                return Err(format!("canvas object {id} not found"));
            }
            if self.canvas.is_locked(*id) {
                return Err(format!("canvas object {id} is locked"));
            }
        }
        if !ids.is_empty() {
            let members: Vec<_> = ids.iter().copied().map(BoardMember::Object).collect();
            self.require_unlocked_board_selection(&members)?;
        }
        Ok(())
    }

    /// Removes objects. Attached connectors keep a free end at their fixed point,
    /// the removed shape's centre, or the connector's path midpoint; emptied
    /// groups are dissolved.
    pub fn remove_canvas_objects(&mut self, ids: &[CanvasObjectId]) -> Result<(), String> {
        if !self.canvas.scene.tables.is_empty() && !ids.is_empty() {
            let removed: HashSet<_> = SceneHierarchy::from_canvas(&self.canvas)?
                .descendant_closure(ids)?
                .into_iter()
                .collect();
            for (table, grid) in &self.canvas.scene.tables {
                if !removed.contains(table)
                    && grid.cells.iter().any(|cell| removed.contains(&cell.id))
                {
                    return Err("delete the table row or column instead of a single cell".into());
                }
            }
        }
        self.remove_canvas_objects_unchecked(ids)
    }

    /// Removal without table-cell protection, for table commands that replace the grid.
    pub(crate) fn remove_canvas_objects_unchecked(
        &mut self,
        ids: &[CanvasObjectId],
    ) -> Result<(), String> {
        if ids.is_empty() {
            return Err("nothing selected".into());
        }
        self.require_unlocked(ids)?;
        let removed: HashSet<_> = if self.canvas.scene.is_empty() {
            ids.to_vec()
        } else {
            SceneHierarchy::from_canvas(&self.canvas)?.descendant_closure(ids)?
        }
        .into_iter()
        .collect();
        if self.semantic.as_ref().is_some_and(|semantic| {
            semantic
                .bindings
                .keys()
                .any(|object_id| removed.contains(object_id))
        }) {
            return Err(
                "remove socio-technical bindings before deleting their canvas objects".into(),
            );
        }
        let referenced: HashSet<_> = self
            .canvas
            .objects
            .iter()
            .filter(|object| !removed.contains(&object.id))
            .filter_map(|object| match &object.kind {
                CanvasObjectKind::Connector(connector) => Some([connector.from, connector.to]),
                _ => None,
            })
            .flatten()
            .filter_map(|endpoint| match endpoint {
                Endpoint::Object(id) if removed.contains(&id) => Some(id),
                _ => None,
            })
            .collect();
        let fixed_connectors: HashSet<_> = self
            .canvas
            .objects
            .iter()
            .filter(|object| !removed.contains(&object.id))
            .filter_map(|object| match &object.kind {
                CanvasObjectKind::Connector(connector)
                    if [
                        (connector.from, connector.from_port),
                        (connector.to, connector.to_port),
                    ]
                    .into_iter()
                    .any(|(end, port)| {
                        port.is_some()
                            && matches!(end, Endpoint::Object(id) if removed.contains(&id))
                    }) =>
                {
                    Some(object.id)
                }
                _ => None,
            })
            .collect();
        let mut fixed_points = HashMap::new();
        let centers = if referenced.is_empty() {
            HashMap::new()
        } else {
            let layout = crate::layout::layout_sheet(self, &crate::layout::ApproxMeasure, false);
            let centers = crate::scene::resolved_object_centers(self, &layout, &referenced);
            if centers.len() != referenced.len() {
                return Err("cannot resolve a deleted connector target".into());
            }
            fixed_points =
                crate::scene::resolved_connector_endpoints(self, &layout, &fixed_connectors);
            if fixed_points.len() != fixed_connectors.len() {
                return Err("cannot resolve a fixed connector port before deletion".into());
            }
            centers
        };
        let mut detached = HashMap::new();
        for object in &self.canvas.objects {
            if removed.contains(&object.id) {
                continue;
            }
            if let CanvasObjectKind::Connector(connector) = &object.kind {
                for (side, (end, port)) in [
                    (connector.from, connector.from_port),
                    (connector.to, connector.to_port),
                ]
                .into_iter()
                .enumerate()
                {
                    if let Endpoint::Object(target) = end
                        && let Some(center) = centers.get(&target)
                    {
                        let point = if port.is_some() {
                            let points = fixed_points
                                .get(&object.id)
                                .ok_or("cannot resolve a fixed connector port before deletion")?;
                            if side == 0 { points.0 } else { points.1 }
                        } else {
                            *center
                        };
                        if !valid_position(point) {
                            return Err(if port.is_some() {
                                "fixed connector port exceeds supported limits"
                            } else {
                                "deleted connector endpoint is outside the board"
                            }
                            .into());
                        }
                        detached.insert((object.id, side), point);
                    }
                }
            }
        }
        let removed_tables: HashSet<_> = self
            .canvas
            .objects
            .iter()
            .filter(|object| removed.contains(&object.id))
            .filter_map(|object| object.smart.as_ref().map(|smart| smart.table))
            .collect();
        self.canvas.objects.retain(|o| !removed.contains(&o.id));
        self.data_tables
            .retain(|table_id, _| !removed_tables.contains(table_id));
        self.canvas
            .scene
            .containers
            .retain(|id| !removed.contains(id));
        self.canvas
            .scene
            .parents
            .retain(|child, parent| !removed.contains(child) && !removed.contains(parent));
        self.canvas
            .scene
            .collapsed
            .retain(|id, _| !removed.contains(id));
        self.canvas
            .scene
            .layout_policies
            .retain(|id, _| !removed.contains(id));
        self.canvas
            .scene
            .tables
            .retain(|id, _| !removed.contains(id));
        for zone in &mut self.zones {
            if zone.objects.iter().any(|id| removed.contains(id)) {
                zone.objects.retain(|id| !removed.contains(id));
                zone.keep_empty = true;
            }
        }
        for o in &mut self.canvas.objects {
            if let CanvasObjectKind::Connector(c) = &mut o.kind {
                for (side, (end, port)) in
                    [(&mut c.from, &mut c.from_port), (&mut c.to, &mut c.to_port)]
                        .into_iter()
                        .enumerate()
                {
                    if let Some(point) = detached.get(&(o.id, side)) {
                        *end = Endpoint::Point(*point);
                        *port = None;
                    }
                }
            }
        }
        self.prune_canvas_groups();
        Ok(())
    }

    /// Moves objects (and the free ends of moved connectors) by `delta`.
    pub fn move_canvas_objects(
        &mut self,
        ids: &[CanvasObjectId],
        delta: Vec2,
    ) -> Result<(), String> {
        if !valid_position(delta) {
            return Err("movement out of range".into());
        }
        if !self.canvas.scene.is_empty() && !ids.is_empty() {
            self.canvas =
                SceneHierarchy::from_canvas(&self.canvas)?.preview_translation(ids, delta)?;
            return Ok(());
        }
        self.require_unlocked(ids)?;
        let set: HashSet<_> = ids.iter().copied().collect();
        let mut candidate = self.canvas.clone();
        Self::translate_canvas_objects(&mut candidate, &set, delta)?;
        self.canvas = candidate;
        Ok(())
    }

    pub(crate) fn translate_canvas_objects(
        canvas: &mut CanvasLayer,
        ids: &HashSet<CanvasObjectId>,
        delta: Vec2,
    ) -> Result<(), String> {
        let deltas = ids.iter().map(|id| (*id, delta)).collect();
        Self::translate_canvas_objects_by_delta(canvas, &deltas)
    }

    pub(crate) fn translate_canvas_objects_by_delta(
        canvas: &mut CanvasLayer,
        deltas: &HashMap<CanvasObjectId, Vec2>,
    ) -> Result<(), String> {
        if deltas.values().any(|delta| !valid_position(*delta)) {
            return Err("movement out of range".into());
        }
        for object in &mut canvas.objects {
            let Some(delta) = deltas.get(&object.id) else {
                continue;
            };
            object.rect = object.rect.translate(*delta);
            match &mut object.kind {
                CanvasObjectKind::Ink(ink) => {
                    ink.points = ink.points.iter().map(|point| *point + *delta).collect();
                }
                CanvasObjectKind::Connector(connector) => {
                    for endpoint in [&mut connector.from, &mut connector.to] {
                        if let Endpoint::Point(point) = endpoint {
                            *point = *point + *delta;
                        }
                    }
                    if !connector.waypoints.is_empty() {
                        connector.waypoints = connector
                            .waypoints
                            .iter()
                            .map(|point| *point + *delta)
                            .collect();
                    }
                }
                CanvasObjectKind::Shape { .. } => {}
            }
            validate_object(object)?;
        }
        for (id, expanded) in &mut canvas.scene.collapsed {
            if let Some(delta) = deltas.get(id) {
                *expanded = expanded.translate(*delta);
            }
        }
        if !canvas.scene.collapsed.is_empty() {
            SceneHierarchy::from_canvas(canvas)?;
        }
        Ok(())
    }

    /// Moves complete selected groups and ungrouped members as one atomic edit.
    /// A locked member or an out-of-range destination rejects the entire move.
    pub fn move_board_members(
        &mut self,
        members: &[BoardMember],
        delta: Vec2,
    ) -> Result<(), String> {
        if !valid_position(delta) {
            return Err("movement out of range".into());
        }
        let members = self.expand_board_selection(members)?;
        self.require_board_members_unlocked(&members)?;
        if delta == Vec2::ZERO {
            return Ok(());
        }
        let objects: HashSet<_> = members
            .iter()
            .filter_map(|member| match member {
                BoardMember::Object(id) => Some(*id),
                BoardMember::Card(_) => None,
            })
            .collect();
        let mut positions = Vec::new();
        for member in &members {
            if let BoardMember::Card(id) = member {
                let position = self
                    .topic(*id)
                    .and_then(|topic| topic.position)
                    .unwrap_or_default()
                    + delta;
                if !valid_position(position) {
                    return Err(format!("card {id} position is out of range"));
                }
                positions.push((*id, position));
            }
        }
        let mut canvas = self.canvas.clone();
        if !canvas.scene.is_empty() && !objects.is_empty() {
            let ids: Vec<_> = objects.iter().copied().collect();
            let cards = positions.iter().map(|(id, _)| *id).collect();
            canvas = SceneHierarchy::from_canvas(&canvas)?.preview_translation_with_cards(
                &ids,
                &cards,
                delta,
                |_| Ok(()),
            )?;
        } else {
            Self::translate_canvas_objects(&mut canvas, &objects, delta)?;
        }
        self.canvas = canvas;
        for (id, position) in positions {
            self.topic_mut(id).expect("selection validated").position = Some(position);
        }
        Ok(())
    }

    /// Rotates complete groups and ungrouped members about a shared sheet-space
    /// pivot. A locked member or invalid destination rejects the entire edit.
    ///
    /// Connector references stay attached to their targets; only free ends are
    /// transformed. External anchors can therefore stretch a path, and elbow
    /// and curve routes are recomputed in sheet axes rather than rotated rigidly.
    pub fn rotate_board_members(
        &mut self,
        members: &[BoardMember],
        pivot: Vec2,
        degrees: f32,
    ) -> Result<(), String> {
        if !valid_position(pivot) {
            return Err("rotation pivot is out of range".into());
        }
        if !degrees.is_finite() {
            return Err("rotation must be finite".into());
        }
        let members = self.expand_board_selection(members)?;
        if members.iter().any(|member| matches!(member, BoardMember::Object(id) if self.canvas.scene.containers.contains(id))) {
            return Err("scene containers do not support rotation yet".into());
        }
        self.require_board_members_unlocked(&members)?;
        // Keep the sign for the transform: mapping a tiny negative angle into
        // [0, 360) can round it to a full turn and silently discard it.
        let degrees = degrees % 360.0;
        if degrees == 0.0 {
            return Ok(());
        }

        let objects: HashSet<_> = members
            .iter()
            .filter_map(|member| match member {
                BoardMember::Object(id) => Some(*id),
                BoardMember::Card(_) => None,
            })
            .collect();
        let mut cards = Vec::new();
        for member in &members {
            if let BoardMember::Card(id) = member {
                let topic = self.topic(*id).expect("selection validated");
                let position = rotate_around(topic.position.unwrap_or_default(), pivot, degrees);
                if !valid_position(position) {
                    return Err(format!("card {id} position is out of range"));
                }
                let mut card = topic.card.expect("selection validated");
                card.rotation = normalize_rotation(card.rotation + degrees);
                validate_card(&card)?;
                cards.push((*id, position, card));
            }
        }

        let mut canvas = self.canvas.clone();
        for object in canvas
            .objects
            .iter_mut()
            .filter(|object| objects.contains(&object.id))
        {
            if let CanvasObjectKind::Connector(connector) = &mut object.kind {
                for end in [&mut connector.from, &mut connector.to] {
                    if let Endpoint::Point(point) = end {
                        *point = rotate_around(*point, pivot, degrees);
                    }
                }
                if !connector.waypoints.is_empty() {
                    connector.waypoints = connector
                        .waypoints
                        .iter()
                        .map(|point| rotate_around(*point, pivot, degrees))
                        .collect();
                }
                // The stored connector frame is only a fallback; the scene uses
                // resolved paths. Keep it consistent with its explicit points.
                object.rect = connector_bounds(connector).unwrap_or(object.rect);
            } else {
                let center = object.rect.center();
                let translation = rotate_around(center, pivot, degrees) - center;
                object.rect = object.rect.translate(translation);
                object.rotation = normalize_rotation(object.rotation + degrees);
                if let CanvasObjectKind::Ink(ink) = &mut object.kind
                    && translation != Vec2::ZERO
                {
                    // Ink points are stored unrotated in absolute coordinates;
                    // moving them with the frame avoids rotating them twice.
                    ink.points = ink
                        .points
                        .iter()
                        .map(|point| *point + translation)
                        .collect();
                }
            }
            validate_object(object)?;
        }

        self.canvas = canvas;
        for (id, position, card) in cards {
            let topic = self.topic_mut(id).expect("selection validated");
            topic.position = Some(position);
            topic.card = Some(card);
        }
        Ok(())
    }

    /// Deletes complete selected groups and ungrouped members atomically.
    pub fn remove_board_members(&mut self, members: &[BoardMember]) -> Result<(), String> {
        let members = self.expand_board_selection(members)?;
        self.require_board_members_unlocked(&members)?;
        let objects: Vec<_> = members
            .iter()
            .filter_map(|member| match member {
                BoardMember::Object(id) => Some(*id),
                BoardMember::Card(_) => None,
            })
            .collect();
        let cards: Vec<_> = members
            .iter()
            .filter_map(|member| match member {
                BoardMember::Card(id) => Some(*id),
                BoardMember::Object(_) => None,
            })
            .collect();
        let mut candidate = self.clone();
        if !objects.is_empty() {
            candidate.remove_canvas_objects(&objects)?;
        }
        if !cards.is_empty() {
            candidate
                .remove_topics(&cards)
                .map_err(|error| error.to_string())?;
        }
        *self = candidate;
        Ok(())
    }

    /// Sets the unrotated frame; ink points are scaled with it.
    pub fn resize_canvas_object(&mut self, id: CanvasObjectId, rect: Rect) -> Result<(), String> {
        self.require_unlocked(&[id])?;
        if self.canvas.scene.tables.contains_key(&id) {
            if !valid_rect(rect) {
                return Err("object frame out of range".into());
            }
            return self.resize_canvas_table(id, rect);
        }
        if crate::scene_table::table_of_cell(&self.canvas, id).is_some() {
            return Err("resize the table row or column instead".into());
        }
        if self.canvas.scene.collapsed.contains_key(&id) {
            return Err("expand the container before resizing".into());
        }
        if !valid_rect(rect) {
            return Err("object frame out of range".into());
        }
        let mut object = self.canvas.object(id).cloned().expect("checked");
        let old = object.rect;
        let scale = |v: f32, min: f32, size: f32, new_min: f32, new_size: f32| {
            if size.abs() <= f32::EPSILON {
                new_min + (v - min)
            } else {
                new_min + (v - min) * new_size / size
            }
        };
        if let CanvasObjectKind::Ink(ink) = &mut object.kind {
            ink.points = ink
                .points
                .iter()
                .map(|p| {
                    Vec2::new(
                        scale(p.x, old.min.x, old.size.x, rect.min.x, rect.size.x),
                        scale(p.y, old.min.y, old.size.y, rect.min.y, rect.size.y),
                    )
                })
                .collect();
        }
        object.rect = rect;
        validate_object(&object)?;
        *self.canvas.object_mut(id).expect("checked") = object;
        Ok(())
    }

    /// Sets the absolute rotation in degrees (normalised). Connectors cannot rotate.
    pub fn rotate_canvas_object(&mut self, id: CanvasObjectId, degrees: f32) -> Result<(), String> {
        self.require_unlocked(&[id])?;
        if self.canvas.scene.containers.contains(&id) {
            return Err("scene containers do not support rotation yet".into());
        }
        if !degrees.is_finite() {
            return Err("rotation must be finite".into());
        }
        let object = self.canvas.object_mut(id).expect("checked");
        if object.is_connector() {
            return Err("connectors cannot be rotated".into());
        }
        object.rotation = normalize_rotation(degrees);
        Ok(())
    }

    /// Applies `f` to one object and validates the result (style, label, alt text, ...).
    /// Id, group and lock state cannot be changed this way.
    pub fn update_canvas_object(
        &mut self,
        id: CanvasObjectId,
        f: impl FnOnce(&mut CanvasObject),
    ) -> Result<(), String> {
        self.require_unlocked(&[id])?;
        let original = self
            .canvas
            .object(id)
            .ok_or_else(|| format!("canvas object {id} not found"))?;
        let mut object = original.clone();
        let (group, locked) = (object.group, object.locked);
        f(&mut object);
        object.id = id;
        object.group = group;
        object.locked = locked;
        if !object.rotation.is_finite() {
            return Err("rotation must be finite".into());
        }
        object.rotation = normalize_rotation(object.rotation);
        if !self.canvas.scene.is_empty()
            && std::mem::discriminant(&object.kind) != std::mem::discriminant(&original.kind)
        {
            return Err("changing object categories in nested scenes is not supported yet".into());
        }
        if self.canvas.scene.containers.contains(&id)
            && (object.rect != original.rect
                || object.rotation != original.rotation
                || !matches!(object.kind, CanvasObjectKind::Shape { .. }))
        {
            return Err("use the scene move or resize command to change container geometry".into());
        }
        if self.canvas.scene.contains(id) && object.band != original.band {
            return Err("changing paint bands of scene members is not supported yet".into());
        }
        let reconnecting = matches!(
            (&original.kind, &object.kind),
            (
                CanvasObjectKind::Connector(before),
                CanvasObjectKind::Connector(after)
            ) if before.from != after.from || before.to != after.to
        );
        validate_object(&object)?;
        if let CanvasObjectKind::Connector(c) = &object.kind {
            let old_waypoints = match &self.canvas.object(id).expect("checked").kind {
                CanvasObjectKind::Connector(old) => old.waypoints.len(),
                _ => 0,
            };
            if c.waypoints.len() > old_waypoints
                && self
                    .canvas
                    .connector_waypoint_count()
                    .saturating_sub(old_waypoints)
                    .saturating_add(c.waypoints.len())
                    > MAX_TOTAL_CONNECTOR_WAYPOINTS
            {
                return Err(format!(
                    "connectors exceed {MAX_TOTAL_CONNECTOR_WAYPOINTS} waypoints per sheet"
                ));
            }
            for (end, port) in [(c.from, c.from_port), (c.to, c.to_port)] {
                self.check_endpoint(end)?;
                self.check_connector_port_target(end, port)?;
            }
        }
        if let CanvasObjectKind::Ink(ink) = &object.kind {
            let others = self.canvas.ink_point_count()
                - match &self.canvas.object(id).expect("checked").kind {
                    CanvasObjectKind::Ink(old) => old.points.len(),
                    _ => 0,
                };
            if others.saturating_add(ink.points.len()) > MAX_TOTAL_INK_POINTS {
                return Err(format!(
                    "ink exceeds {MAX_TOTAL_INK_POINTS} points per sheet"
                ));
            }
        }
        if reconnecting {
            let canvas = if self.canvas.scene.is_empty() {
                let mut canvas = self.canvas.clone();
                *canvas.object_mut(id).ok_or("canvas connector not found")? = object;
                canvas
            } else {
                SceneHierarchy::from_canvas(&self.canvas)?
                    .preview_reconnect_with_validator(&object, |_| Ok(()))?
            };
            let mut candidate = self.clone();
            candidate.canvas = canvas;
            if let Some(crate::semantic::SemanticBinding::Relation(relation_id)) = self
                .semantic
                .as_ref()
                .and_then(|semantic| semantic.bindings.get(&id).copied())
            {
                let connector = candidate
                    .canvas
                    .object(id)
                    .and_then(|object| match &object.kind {
                        CanvasObjectKind::Connector(connector) => Some(connector.clone()),
                        _ => None,
                    })
                    .ok_or("reconnected semantic object is not a connector")?;
                let mut semantic = candidate
                    .semantic
                    .clone()
                    .ok_or("semantic model not found")?;
                let endpoints = match semantic.relations.get(&relation_id) {
                    Some(crate::semantic::SemanticRelation::Sequence { .. }) => (
                        semantic
                            .step_for_endpoint(connector.from)
                            .ok_or("sequence connectors must connect workflow steps")?,
                        semantic
                            .step_for_endpoint(connector.to)
                            .ok_or("sequence connectors must connect workflow steps")?,
                    ),
                    Some(crate::semantic::SemanticRelation::Exchange { .. }) => (
                        semantic
                            .process_for_endpoint(&candidate, connector.from)
                            .ok_or("exchange connectors must connect process scopes")?,
                        semantic
                            .process_for_endpoint(&candidate, connector.to)
                            .ok_or("exchange connectors must connect process scopes")?,
                    ),
                    Some(_) => {
                        return Err(
                            "only sequence and exchange relations can bind to connectors".into(),
                        );
                    }
                    None => return Err(format!("semantic relation {relation_id} not found")),
                };
                match semantic.relations.get_mut(&relation_id) {
                    Some(crate::semantic::SemanticRelation::Sequence { from, to, .. }) => {
                        *from = endpoints.0;
                        *to = endpoints.1;
                    }
                    Some(crate::semantic::SemanticRelation::Exchange {
                        from_process,
                        to_process,
                        ..
                    }) => {
                        *from_process = endpoints.0;
                        *to_process = endpoints.1;
                    }
                    _ => return Err("semantic relation type changed during reconnection".into()),
                }
                candidate.semantic = Some(semantic);
            }
            if let Some(semantic) = candidate.semantic.as_ref() {
                semantic.validate(&candidate)?;
            }
            crate::scene::validate_connector_cycles(&candidate)?;
            self.canvas = candidate.canvas;
            self.semantic = candidate.semantic;
            return Ok(());
        }
        let is_connector = object.is_connector();
        let previous_semantic = self.semantic.clone();
        let previous = std::mem::replace(self.canvas.object_mut(id).expect("checked"), object);
        if let Some(binding) = self
            .semantic
            .as_ref()
            .and_then(|semantic| semantic.bindings.get(&id).copied())
        {
            let label = self.canvas.object(id).expect("checked").label().to_owned();
            let mut semantic = self.semantic.clone().expect("binding has a semantic model");
            let updated = match binding {
                crate::semantic::SemanticBinding::Entity(entity_id) => {
                    semantic.entities.get_mut(&entity_id).map(|entity| {
                        entity.set_name(label);
                    })
                }
                crate::semantic::SemanticBinding::Relation(relation_id) => semantic
                    .relations
                    .get_mut(&relation_id)
                    .and_then(|relation| relation.set_display_label(label).then_some(())),
            };
            if updated.is_none() || semantic.validate(self).is_err() {
                *self.canvas.object_mut(id).expect("checked") = previous;
                return Err("canvas label change would invalidate socio-technical data".into());
            }
            self.semantic = Some(semantic);
        }
        if is_connector && let Err(error) = crate::scene::validate_connector_cycles(self) {
            *self.canvas.object_mut(id).expect("checked") = previous;
            self.semantic = previous_semantic;
            return Err(error);
        }
        Ok(())
    }

    /// Changes the paint order of `ids` within their bands.
    pub fn reorder_canvas_objects(
        &mut self,
        ids: &[CanvasObjectId],
        order: ZOrder,
    ) -> Result<(), String> {
        if !self.canvas.scene.is_empty() {
            return self.reorder_canvas_objects_with_validator(ids, order, |_| Ok(()));
        }
        let set: HashSet<_> = ids.iter().copied().collect();
        if set.is_empty() {
            return Err("canvas object not found".into());
        }
        self.require_unlocked(ids)?;
        let objects = &mut self.canvas.objects;
        match order {
            ZOrder::Front | ZOrder::Back => {
                let (picked, rest): (Vec<_>, Vec<_>) = std::mem::take(objects)
                    .into_iter()
                    .partition(|o| set.contains(&o.id));
                *objects = if order == ZOrder::Front {
                    rest.into_iter().chain(picked).collect()
                } else {
                    picked.into_iter().chain(rest).collect()
                };
            }
            ZOrder::Forward | ZOrder::Backward => {
                let ranks = self.canvas.layer_ranks();
                let keys: Vec<_> = (0..=self.canvas.layers.len())
                    .flat_map(|rank| [(Band::Below, rank), (Band::Above, rank)])
                    .collect();
                let objects = &mut self.canvas.objects;
                for (band, rank) in keys {
                    let slots: Vec<usize> = objects
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| {
                            o.band == band && crate::board_layers::rank_of(&ranks, o.layer) == rank
                        })
                        .map(|(i, _)| i)
                        .collect();
                    let n = slots.len();
                    if n < 2 {
                        continue;
                    }
                    if order == ZOrder::Forward {
                        for k in (0..n - 1).rev() {
                            if set.contains(&objects[slots[k]].id)
                                && !set.contains(&objects[slots[k + 1]].id)
                            {
                                objects.swap(slots[k], slots[k + 1]);
                            }
                        }
                    } else {
                        for k in 1..n {
                            if set.contains(&objects[slots[k]].id)
                                && !set.contains(&objects[slots[k - 1]].id)
                            {
                                objects.swap(slots[k], slots[k - 1]);
                            }
                        }
                    }
                }
            }
        }
        self.canvas.normalize_layer_order();
        Ok(())
    }

    /// Moves objects to another band, next to the map: on top of `Below` or at the
    /// bottom of `Above`.
    pub fn set_canvas_band(&mut self, ids: &[CanvasObjectId], band: Band) -> Result<(), String> {
        if ids.iter().any(|id| self.canvas.scene.contains(*id)) {
            return Err("changing paint bands of scene members is not supported yet".into());
        }
        let set: HashSet<_> = ids.iter().copied().collect();
        if set.is_empty() {
            return Err("canvas object not found".into());
        }
        self.require_unlocked(ids)?;
        let (mut picked, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.canvas.objects)
            .into_iter()
            .partition(|o| set.contains(&o.id) && o.band != band);
        for o in &mut picked {
            o.band = band;
        }
        self.canvas.objects = match band {
            Band::Below => rest.into_iter().chain(picked).collect(),
            Band::Above => picked.into_iter().chain(rest).collect(),
        };
        self.canvas.normalize_layer_order();
        Ok(())
    }

    /// Groups at least two board members. Only the explicitly selected members
    /// are regrouped; an old group with fewer than two remaining members dissolves.
    pub fn group_board_members(
        &mut self,
        members: &[BoardMember],
    ) -> Result<CanvasGroupId, String> {
        let selected = self.validate_board_selection(members)?;
        if selected.iter().any(
            |member| matches!(member, BoardMember::Object(id) if self.canvas.scene.contains(*id)),
        ) {
            return Err("scene members cannot belong to legacy flat groups".into());
        }
        if selected.len() < 2 {
            return Err("select at least two board members to group".into());
        }
        let expanded = self.expand_board_selection(members)?;
        let layers: HashSet<_> = expanded
            .iter()
            .filter_map(|member| match member {
                BoardMember::Object(id) => self.canvas.object(*id).map(|object| object.layer),
                BoardMember::Card(_) => None,
            })
            .collect();
        let has_card = expanded
            .iter()
            .any(|member| matches!(member, BoardMember::Card(_)));
        if layers.len() > 1 || (has_card && layers.iter().any(Option::is_some)) {
            return Err("objects on different layers cannot be grouped".into());
        }
        self.require_board_members_unlocked(&expanded)?;

        let mut remaining: HashMap<CanvasGroupId, usize> = HashMap::new();
        for object in &self.canvas.objects {
            if !selected.contains(&BoardMember::Object(object.id))
                && let Some(group) = object.group
            {
                *remaining.entry(group).or_default() += 1;
            }
        }
        for state in &self.canvas.card_states {
            if !selected.contains(&BoardMember::Card(state.topic))
                && let Some(group) = state.group
            {
                *remaining.entry(group).or_default() += 1;
            }
        }
        let kept_groups = self
            .canvas
            .groups
            .iter()
            .filter(|group| remaining.get(&group.id).copied().unwrap_or_default() >= 2)
            .count();
        if kept_groups >= MAX_CANVAS_GROUPS {
            return Err(format!("canvas exceeds {MAX_CANVAS_GROUPS} groups"));
        }
        let existing_cards: HashSet<_> = self
            .canvas
            .card_states
            .iter()
            .map(|state| state.topic)
            .collect();
        let new_cards = selected
            .iter()
            .filter(
                |member| matches!(member, BoardMember::Card(id) if !existing_cards.contains(id)),
            )
            .count();
        if self.canvas.card_states.len() + new_cards > MAX_CARD_STATES {
            return Err(format!("canvas exceeds {MAX_CARD_STATES} card states"));
        }

        let id = self.alloc_canvas_group_id();
        self.canvas.groups.push(CanvasGroup {
            id,
            locked: false,
            drawio_source_id: None,
        });
        for object in &mut self.canvas.objects {
            if selected.contains(&BoardMember::Object(object.id)) {
                object.group = Some(id);
            }
        }
        for state in &mut self.canvas.card_states {
            if selected.contains(&BoardMember::Card(state.topic)) {
                state.group = Some(id);
            }
        }
        for topic in &self.floating {
            if selected.contains(&BoardMember::Card(*topic)) && !existing_cards.contains(topic) {
                self.canvas.card_states.push(CanvasCardState {
                    topic: *topic,
                    group: Some(id),
                    locked: false,
                });
            }
        }
        self.prune_canvas_groups();
        Ok(id)
    }

    /// Groups objects using the mixed-member implementation. Cards in previous
    /// groups remain attached or are ungrouped when that group dissolves.
    pub fn group_canvas_objects(
        &mut self,
        ids: &[CanvasObjectId],
    ) -> Result<CanvasGroupId, String> {
        let members: Vec<_> = ids.iter().copied().map(BoardMember::Object).collect();
        self.group_board_members(&members)
    }

    /// Dissolves a group; its members keep their position and order.
    pub fn ungroup_board_members(&mut self, group: CanvasGroupId) -> Result<(), String> {
        if self.canvas.group(group).is_none() {
            return Err(format!("canvas group {group} not found"));
        }
        self.require_board_members_unlocked(&self.board_group_members(group))?;
        for o in &mut self.canvas.objects {
            if o.group == Some(group) {
                o.group = None;
            }
        }
        for state in &mut self.canvas.card_states {
            if state.group == Some(group) {
                state.group = None;
            }
        }
        self.canvas
            .card_states
            .retain(|state| state.locked || state.group.is_some());
        self.canvas.groups.retain(|g| g.id != group);
        Ok(())
    }

    /// Compatibility entry point; also clears any card members.
    pub fn ungroup_canvas_objects(&mut self, group: CanvasGroupId) -> Result<(), String> {
        self.ungroup_board_members(group)
    }

    /// Sets direct locks on individual members. Group locks remain independent.
    pub fn set_board_members_locked(
        &mut self,
        members: &[BoardMember],
        locked: bool,
    ) -> Result<(), String> {
        let selected = self.validate_board_selection(members)?;
        let existing_cards: HashSet<_> = self
            .canvas
            .card_states
            .iter()
            .map(|state| state.topic)
            .collect();
        let new_cards = if locked {
            selected
                .iter()
                .filter(|member| {
                    matches!(member, BoardMember::Card(id) if !existing_cards.contains(id))
                })
                .count()
        } else {
            0
        };
        if self.canvas.card_states.len() + new_cards > MAX_CARD_STATES {
            return Err(format!("canvas exceeds {MAX_CARD_STATES} card states"));
        }
        for object in &mut self.canvas.objects {
            if selected.contains(&BoardMember::Object(object.id)) {
                object.locked = locked;
            }
        }
        for state in &mut self.canvas.card_states {
            if selected.contains(&BoardMember::Card(state.topic)) {
                state.locked = locked;
            }
        }
        if locked {
            for topic in &self.floating {
                if selected.contains(&BoardMember::Card(*topic)) && !existing_cards.contains(topic)
                {
                    self.canvas.card_states.push(CanvasCardState {
                        topic: *topic,
                        group: None,
                        locked: true,
                    });
                }
            }
        }
        self.canvas
            .card_states
            .retain(|state| state.locked || state.group.is_some());
        Ok(())
    }

    pub fn set_canvas_objects_locked(
        &mut self,
        ids: &[CanvasObjectId],
        locked: bool,
    ) -> Result<(), String> {
        let set: HashSet<_> = ids.iter().copied().collect();
        if set.is_empty() || set.iter().any(|id| self.canvas.object(*id).is_none()) {
            return Err("canvas object not found".into());
        }
        for o in self
            .canvas
            .objects
            .iter_mut()
            .filter(|o| set.contains(&o.id))
        {
            o.locked = locked;
        }
        Ok(())
    }

    pub fn set_canvas_group_locked(
        &mut self,
        group: CanvasGroupId,
        locked: bool,
    ) -> Result<(), String> {
        let g = self
            .canvas
            .groups
            .iter_mut()
            .find(|g| g.id == group)
            .ok_or_else(|| format!("canvas group {group} not found"))?;
        g.locked = locked;
        Ok(())
    }

    /// Removes state owned by deleted or converted cards and dissolves small groups.
    pub(crate) fn remove_card_board_states(&mut self, topics: &HashSet<TopicId>) {
        let before = self.canvas.card_states.len();
        self.canvas
            .card_states
            .retain(|state| !topics.contains(&state.topic));
        if self.canvas.card_states.len() != before {
            self.prune_canvas_groups();
        }
    }

    /// Dissolves groups with fewer than two members.
    fn prune_canvas_groups(&mut self) {
        let mut counts: BTreeMap<CanvasGroupId, usize> = BTreeMap::new();
        for o in &self.canvas.objects {
            if let Some(g) = o.group {
                *counts.entry(g).or_default() += 1;
            }
        }
        for state in &self.canvas.card_states {
            if let Some(group) = state.group {
                *counts.entry(group).or_default() += 1;
            }
        }
        let alive: HashSet<_> = self
            .canvas
            .groups
            .iter()
            .map(|g| g.id)
            .filter(|g| counts.get(g).copied().unwrap_or(0) >= 2)
            .collect();
        self.canvas.groups.retain(|g| alive.contains(&g.id));
        for o in &mut self.canvas.objects {
            if o.group.is_some_and(|g| !alive.contains(&g)) {
                o.group = None;
            }
        }
        for state in &mut self.canvas.card_states {
            if state.group.is_some_and(|group| !alive.contains(&group)) {
                state.group = None;
            }
        }
        self.canvas
            .card_states
            .retain(|state| state.locked || state.group.is_some());
    }

    /// `true` if a connector references a topic or object missing from this sheet.
    pub fn has_dangling_endpoints(&self) -> bool {
        let objects: HashSet<_> = self.canvas.objects.iter().map(|o| o.id).collect();
        self.canvas.objects.iter().any(|o| match &o.kind {
            CanvasObjectKind::Connector(c) => [c.from, c.to].into_iter().any(|end| match end {
                Endpoint::Topic(t) => !self.contains(t) || self.is_anchor(t),
                Endpoint::Object(x) => !objects.contains(&x),
                Endpoint::Point(_) => false,
            }),
            _ => false,
        })
    }

    /// Converts connector ends whose topic or object was deleted into free points
    /// at their fixed point, the target's centre, or a connector's path midpoint
    /// in `before` (the sheet state before deletion).
    /// Returns the number of converted ends. No ends are changed if a fixed
    /// attachment cannot be represented as a valid free point.
    pub fn fix_dangling_endpoints(&mut self, before: &Sheet) -> Result<usize, String> {
        if self.has_sankey() && self.has_dangling_endpoints() {
            crate::sankey::reconcile(before, self)?;
        }
        if !self.has_dangling_endpoints() {
            return Ok(0);
        }
        let layout = crate::layout::layout_sheet(before, &crate::layout::ApproxMeasure, false);
        let objects: HashSet<_> = self.canvas.objects.iter().map(|o| o.id).collect();
        let missing_objects: HashSet<_> = self
            .canvas
            .objects
            .iter()
            .filter_map(|object| match &object.kind {
                CanvasObjectKind::Connector(connector) => Some([connector.from, connector.to]),
                _ => None,
            })
            .flatten()
            .filter_map(|end| match end {
                Endpoint::Object(id) if !objects.contains(&id) => Some(id),
                _ => None,
            })
            .collect();
        let centers = crate::scene::resolved_object_centers(before, &layout, &missing_objects);
        let mut converted = 0;
        let alive_topic = |t: TopicId| self.contains(t) && !self.is_anchor(t);
        let fixed_connectors: HashSet<_> = self
            .canvas
            .objects
            .iter()
            .filter_map(|object| match &object.kind {
                CanvasObjectKind::Connector(connector)
                    if [
                        (connector.from, connector.from_port),
                        (connector.to, connector.to_port),
                    ]
                    .into_iter()
                    .any(|(end, port)| {
                        port.is_some()
                            && match end {
                                Endpoint::Topic(id) => !alive_topic(id),
                                Endpoint::Object(id) => !objects.contains(&id),
                                Endpoint::Point(_) => false,
                            }
                    }) =>
                {
                    Some(object.id)
                }
                _ => None,
            })
            .collect();
        let fixed_points =
            crate::scene::resolved_connector_endpoints(before, &layout, &fixed_connectors);
        let mut ends = Vec::new();
        for (index, o) in self.canvas.objects.iter().enumerate() {
            let CanvasObjectKind::Connector(c) = &o.kind else {
                continue;
            };
            for (side, (end, port)) in [(c.from, c.from_port), (c.to, c.to_port)]
                .into_iter()
                .enumerate()
            {
                let center = match end {
                    Endpoint::Topic(t) if !alive_topic(t) => Some(
                        crate::scene::topic_anchor_rect(before, &layout, t)
                            .map(|r| r.center())
                            .or_else(|| before.topic(t).and_then(|t| t.position))
                            .unwrap_or(o.rect.center()),
                    ),
                    Endpoint::Object(x) if !objects.contains(&x) => {
                        Some(centers.get(&x).copied().unwrap_or(o.rect.center()))
                    }
                    _ => None,
                };
                if let Some(center) = center {
                    let point = if port.is_some() {
                        let points = fixed_points
                            .get(&o.id)
                            .ok_or("cannot resolve a fixed connector port before deletion")?;
                        let point = if side == 0 { points.0 } else { points.1 };
                        if !valid_position(point) {
                            return Err("fixed connector port exceeds supported limits".into());
                        }
                        point
                    } else {
                        center
                    };
                    ends.push((index, side, point));
                }
            }
        }
        for (index, side, center) in ends {
            if let CanvasObjectKind::Connector(c) = &mut self.canvas.objects[index].kind {
                let (end, port) = if side == 0 {
                    (&mut c.from, &mut c.from_port)
                } else {
                    (&mut c.to, &mut c.to_port)
                };
                *end = Endpoint::Point(center);
                *port = None;
                converted += 1;
            }
        }
        Ok(converted)
    }

    /// Zone of a floating root, if any.
    pub fn zone_of(&self, id: TopicId) -> Option<ZoneId> {
        self.zones
            .iter()
            .find(|z| z.roots.contains(&id))
            .map(|z| z.id)
    }
}

#[cfg(test)]
mod tests;
