//! Board tools and accessible labels shared by native and web views.

use egui::{Color32, Context, Rect, Ui, vec2};
use thinoda_canvas::{
    Action, BoardTool, MapView,
    format_menu::{self, Section},
};
use thinoda_core::{
    CanvasObject, CanvasObjectId, CanvasObjectKind, Color, ConnectorMarker, ConnectorMarkerKind,
    ConnectorRoute, InkTool, ObjectStyle, ShapeKind, ShapeRoundingMode, TopicId,
    board::{
        BoardMember, CanvasConnector, ConnectorLabel, ConnectorLabelPlacement,
        DEFAULT_CONNECTOR_MARKER_SIZE, DEFAULT_LINE_JUMP_SIZE, EdgeShape, EdgeShapeKind,
        LineJumpStyle, LineJumps, MAX_BOARD_COORDINATE, MAX_BOARD_TEXT_CHARS,
        MAX_CONNECTOR_LABEL_OFFSET, MAX_CONNECTOR_LABELS, MAX_CONNECTOR_MARKER_SIZE,
        MAX_EDGE_SHAPE_WIDTH, MAX_LINE_JUMP_SIZE, MIN_CARD_SIZE,
    },
    scene_layout::{
        ContainerLayout, ContainerLayoutPolicy, HeaderPolicy, HeaderSide, StackAxis,
        StackCrossAxisPolicy, StackResizePolicy,
    },
};
use thinoda_ui::{
    icons,
    ribbon::{self, CommandIcon, Detail},
    widgets,
};

use crate::{
    app::{CenterMode, Cmd, ThinodaApp},
    command_icons::board_tool_glyph,
    i18n::{self, t},
};

/// Hint shown while a shape tool is armed (draw.io-style placement).
pub(crate) const ARMED_SHAPE_HINT: &str = "Click empty space to add · Esc to finish";
/// Narrower canvases skip the hint so it never covers the minimap or toolbars.
pub(crate) const ARMED_SHAPE_HINT_MIN_WIDTH: f32 = 520.0;
pub(crate) const CONTEXT_STRIP_HEIGHT: f32 = 48.0;
const BOARD_TOOLBAR_TOP_INSET: f32 = CONTEXT_STRIP_HEIGHT + 16.0;
const MIN_BOARD_TOOLBAR_HEIGHT: f32 = 70.0;

pub(crate) fn board_toolbar_fits_below_context(canvas: Rect) -> bool {
    canvas.height() >= CONTEXT_STRIP_HEIGHT + MIN_BOARD_TOOLBAR_HEIGHT + 4.0
}

pub(crate) fn has_ink_options(tool: BoardTool) -> bool {
    matches!(
        tool,
        BoardTool::Pen | BoardTool::Highlighter | BoardTool::ObjectEraser | BoardTool::PixelEraser
    )
}

pub(crate) fn context_strip_rects(
    canvas: Rect,
    card: bool,
    options: bool,
) -> (Option<Rect>, Option<Rect>) {
    let row = Rect::from_min_size(
        canvas.min,
        vec2(
            canvas.width().max(0.0),
            CONTEXT_STRIP_HEIGHT.min(canvas.height().max(0.0)),
        ),
    );
    if card && options {
        let gap = row.width().min(4.0);
        let options_width = ((row.width() - gap) * 0.5).min(200.0);
        let split = row.right() - options_width;
        (
            Some(Rect::from_min_max(
                row.min,
                egui::pos2(split - gap, row.bottom()),
            )),
            Some(Rect::from_min_max(egui::pos2(split, row.top()), row.max)),
        )
    } else {
        (card.then_some(row), options.then_some(row))
    }
}

fn armed_shape_hint_dismissed_id() -> egui::Id {
    egui::Id::unique("thinoda_armed_shape_hint_dismissed")
}

#[derive(Clone, PartialEq, Eq)]
struct InkOptionsOwner {
    document: String,
    instance: u64,
    sheet: usize,
    root: TopicId,
    tool: BoardTool,
}

#[derive(Clone)]
struct InkOptionsPopups {
    owner: InkOptionsOwner,
    ids: Vec<egui::Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ConnectorOwner {
    viewport: egui::ViewportId,
    document: String,
    instance: u64,
    sheet: usize,
    root: TopicId,
    /// Primary selected object; its values seed the contextual controls.
    object: CanvasObjectId,
    /// Further selected objects of the same kind that every change also edits.
    others: Vec<CanvasObjectId>,
    tool: BoardTool,
}

impl ConnectorOwner {
    fn objects(&self) -> Vec<CanvasObjectId> {
        std::iter::once(self.object)
            .chain(self.others.iter().copied())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ConnectorTarget {
    owner: ConnectorOwner,
    revision: u64,
}

struct ContainerContext {
    target: ConnectorTarget,
    enabled: bool,
    rect: thinoda_core::Rect,
    collapsed: bool,
}

#[derive(Clone)]
struct ContainerCollapseDraft {
    target: ConnectorTarget,
    size: thinoda_core::Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContainerLayoutChoice {
    Free,
    Horizontal,
    Vertical,
}

#[derive(Clone)]
struct ContainerLayoutDraft {
    target: ConnectorTarget,
    policy: ContainerLayoutPolicy,
}

fn default_container_layout_policy(
    object: &CanvasObject,
    frame: thinoda_core::Rect,
) -> ContainerLayoutPolicy {
    let legacy_extent = object
        .stencil
        .as_ref()
        .and_then(|stencil| {
            let (_, definition) = stencil.resolve()?;
            let parameter = definition.parameters.get("headerHeight")?;
            Some(
                stencil
                    .parameters
                    .get("headerHeight")
                    .copied()
                    .unwrap_or(parameter.default),
            )
        })
        .map(|value| value as f32)
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, frame.size.y.max(0.0));
    let header =
        thinoda_core::stencil_object::container_header_policy(object).unwrap_or(HeaderPolicy {
            side: HeaderSide::Top,
            extent: legacy_extent,
        });
    let header_limit = match header.side {
        HeaderSide::Top | HeaderSide::Bottom => frame.size.y,
        HeaderSide::Right | HeaderSide::Left => frame.size.x,
    }
    .clamp(0.0, MAX_BOARD_COORDINATE);
    ContainerLayoutPolicy {
        header: HeaderPolicy {
            extent: header.extent.clamp(0.0, header_limit),
            ..header
        },
        layout: ContainerLayout::Free,
    }
}

#[derive(Clone, Copy)]
enum SceneStructureChange {
    Container(bool),
    Parent(Option<CanvasObjectId>),
}

enum SemanticRecordAction {
    Entity(thinoda_core::semantic::SemanticEntityKind),
    Link(thinoda_core::semantic::SemanticRelation),
    UpdateRelation {
        id: thinoda_core::semantic::SemanticRelationId,
        relation: thinoda_core::semantic::SemanticRelation,
    },
    RemoveRelation(thinoda_core::semantic::SemanticRelationId),
    UnbindEntity,
    DeleteBoundEntity(thinoda_core::semantic::SemanticEntityId),
    RemoveBoundRelation(thinoda_core::semantic::SemanticRelationId),
    Sequence {
        from: thinoda_core::semantic::SemanticEntityId,
        to: thinoda_core::semantic::SemanticEntityId,
        label: String,
    },
    Exchange {
        from_process: thinoda_core::semantic::SemanticEntityId,
        to_process: thinoda_core::semantic::SemanticEntityId,
        internal: bool,
        label: String,
    },
}

fn semantic_relation_between_entities(
    current: thinoda_core::semantic::SemanticEntityId,
    current_kind: thinoda_core::semantic::SemanticEntityKind,
    related: thinoda_core::semantic::SemanticEntityId,
    related_kind: thinoda_core::semantic::SemanticEntityKind,
) -> Option<thinoda_core::semantic::SemanticRelation> {
    use thinoda_core::semantic::{PerformerRef, SemanticEntityKind as Kind, SemanticRelation};
    match (current_kind, related_kind) {
        (Kind::Participant, Kind::Role) => Some(SemanticRelation::RoleFulfillment {
            participant: current,
            role: related,
        }),
        (Kind::Participant, Kind::Process) => Some(SemanticRelation::ProcessOwnership {
            process: related,
            owner: current,
        }),
        (Kind::Participant, Kind::Lane) => Some(SemanticRelation::LanePerformer {
            lane: related,
            performer: PerformerRef::Participant(current),
        }),
        (Kind::Role, Kind::Participant) => Some(SemanticRelation::RoleFulfillment {
            participant: related,
            role: current,
        }),
        (Kind::Role, Kind::Lane) => Some(SemanticRelation::LanePerformer {
            lane: related,
            performer: PerformerRef::Role(current),
        }),
        (kind, Kind::Boundary) if kind != Kind::Boundary => {
            Some(SemanticRelation::BoundaryMembership {
                boundary: related,
                member: current,
            })
        }
        (Kind::Process, Kind::Participant) => Some(SemanticRelation::ProcessOwnership {
            process: current,
            owner: related,
        }),
        (Kind::Lane, Kind::Participant) => Some(SemanticRelation::LanePerformer {
            lane: current,
            performer: PerformerRef::Participant(related),
        }),
        (Kind::Lane, Kind::Role) => Some(SemanticRelation::LanePerformer {
            lane: current,
            performer: PerformerRef::Role(related),
        }),
        (Kind::Step, Kind::UseCase) => Some(SemanticRelation::UseCaseStep {
            use_case: related,
            step: current,
        }),
        (Kind::UseCase, Kind::Step) => Some(SemanticRelation::UseCaseStep {
            use_case: current,
            step: related,
        }),
        (Kind::Boundary, _) if current != related => Some(SemanticRelation::BoundaryMembership {
            boundary: current,
            member: related,
        }),
        _ => None,
    }
}

fn semantic_accountability_between_entities(
    current: thinoda_core::semantic::SemanticEntityId,
    current_kind: thinoda_core::semantic::SemanticEntityKind,
    related: thinoda_core::semantic::SemanticEntityId,
    related_kind: thinoda_core::semantic::SemanticEntityKind,
) -> Option<thinoda_core::semantic::SemanticRelation> {
    use thinoda_core::semantic::{PerformerRef, SemanticEntityKind as Kind, SemanticRelation};
    let performer = |id, kind| match kind {
        Kind::Participant => Some(PerformerRef::Participant(id)),
        Kind::Role => Some(PerformerRef::Role(id)),
        _ => None,
    };
    match (current_kind, related_kind) {
        (Kind::Process | Kind::Step | Kind::UseCase, Kind::Participant | Kind::Role) => {
            Some(SemanticRelation::Accountability {
                target: current,
                accountable: performer(related, related_kind)?,
            })
        }
        (Kind::Participant | Kind::Role, Kind::Process | Kind::Step | Kind::UseCase) => {
            Some(SemanticRelation::Accountability {
                target: related,
                accountable: performer(current, current_kind)?,
            })
        }
        _ => None,
    }
}

fn semantic_relation_label(relation: &thinoda_core::semantic::SemanticRelation) -> &'static str {
    use thinoda_core::semantic::SemanticRelation;
    match relation {
        SemanticRelation::ProcessOwnership { .. } => "Process owner",
        SemanticRelation::LanePerformer { .. } => "Lane performer",
        SemanticRelation::RoleFulfillment { .. } => "Role fulfillment",
        SemanticRelation::UseCaseStep { .. } => "Use case step",
        SemanticRelation::BoundaryMembership { .. } => "Boundary membership",
        SemanticRelation::Accountability { .. } => "Accountability",
        SemanticRelation::Sequence { .. } => "Sequence",
        SemanticRelation::Exchange { .. } => "Exchange",
    }
}

fn semantic_relation_other_entity(
    relation: &thinoda_core::semantic::SemanticRelation,
    current: thinoda_core::semantic::SemanticEntityId,
) -> Option<thinoda_core::semantic::SemanticEntityId> {
    use thinoda_core::semantic::{PerformerRef, SemanticRelation};
    match relation {
        SemanticRelation::ProcessOwnership { process, owner } => (*process == current)
            .then_some(*owner)
            .or_else(|| (*owner == current).then_some(*process)),
        SemanticRelation::LanePerformer { lane, performer } => {
            let performer_id = match performer {
                PerformerRef::Participant(id) | PerformerRef::Role(id) => *id,
            };
            (*lane == current)
                .then_some(performer_id)
                .or_else(|| (performer_id == current).then_some(*lane))
        }
        SemanticRelation::RoleFulfillment { participant, role } => (*participant == current)
            .then_some(*role)
            .or_else(|| (*role == current).then_some(*participant)),
        SemanticRelation::UseCaseStep { use_case, step } => (*use_case == current)
            .then_some(*step)
            .or_else(|| (*step == current).then_some(*use_case)),
        SemanticRelation::BoundaryMembership { boundary, member } => (*boundary == current)
            .then_some(*member)
            .or_else(|| (*member == current).then_some(*boundary)),
        SemanticRelation::Accountability {
            target,
            accountable,
        } => {
            let accountable_id = match accountable {
                PerformerRef::Participant(id) | PerformerRef::Role(id) => *id,
            };
            (*target == current)
                .then_some(accountable_id)
                .or_else(|| (accountable_id == current).then_some(*target))
        }
        SemanticRelation::Sequence { .. } | SemanticRelation::Exchange { .. } => None,
    }
}

fn semantic_relation_references_entity(
    relation: &thinoda_core::semantic::SemanticRelation,
    entity: thinoda_core::semantic::SemanticEntityId,
) -> bool {
    use thinoda_core::semantic::SemanticRelation;
    semantic_relation_other_entity(relation, entity).is_some()
        || match relation {
            SemanticRelation::Sequence { from, to, .. } => *from == entity || *to == entity,
            SemanticRelation::Exchange {
                from_process,
                to_process,
                ..
            } => *from_process == entity || *to_process == entity,
            _ => false,
        }
}

fn show_semantic_diagnostics(
    ui: &mut Ui,
    diagnostics: &[thinoda_core::semantic::SemanticDiagnostic],
    entity: Option<thinoda_core::semantic::SemanticEntityId>,
) {
    let relevant = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.entity.is_none() || diagnostic.entity == entity)
        .collect::<Vec<_>>();
    if relevant.is_empty() {
        return;
    }
    ui.separator();
    widgets::caption(ui, t("Modeling diagnostics"));
    for diagnostic in relevant {
        ui.colored_label(ui.visuals().warn_fg_color, t(diagnostic.message));
    }
}

fn semantic_description(entity: &thinoda_core::semantic::SemanticEntity) -> &str {
    match entity {
        thinoda_core::semantic::SemanticEntity::Participant(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::Role(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::Process(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::Lane(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::Step(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::UseCase(value) => &value.description,
        thinoda_core::semantic::SemanticEntity::Boundary(value) => &value.description,
    }
}

fn set_semantic_description(
    entity: &mut thinoda_core::semantic::SemanticEntity,
    description: String,
) {
    match entity {
        thinoda_core::semantic::SemanticEntity::Participant(value) => {
            value.description = description;
        }
        thinoda_core::semantic::SemanticEntity::Role(value) => value.description = description,
        thinoda_core::semantic::SemanticEntity::Process(value) => {
            value.description = description;
        }
        thinoda_core::semantic::SemanticEntity::Lane(value) => value.description = description,
        thinoda_core::semantic::SemanticEntity::Step(value) => {
            value.description = description;
        }
        thinoda_core::semantic::SemanticEntity::UseCase(value) => {
            value.description = description;
        }
        thinoda_core::semantic::SemanticEntity::Boundary(value) => {
            value.description = description;
        }
    }
}

fn semantic_text_field(
    ui: &mut Ui,
    id: egui::Id,
    current: &str,
) -> (egui::Response, Option<String>) {
    let mut value = ui
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| current.to_owned());
    let response = ui.add(egui::TextEdit::multiline(&mut value).desired_rows(2));
    if response.changed() {
        ui.data_mut(|data| data.insert_temp(id, value.clone()));
    }
    if response.lost_focus() {
        ui.data_mut(|data| data.remove::<String>(id));
        (response, (value != current).then_some(value))
    } else {
        (response, None)
    }
}

#[derive(Clone, Copy)]
struct ConnectorProperties {
    semantic: bool,
    route: ConnectorRoute,
    /// The selected connectors use different routes, so every route choice applies.
    mixed_route: bool,
    arrow_start: bool,
    arrow_end: bool,
    color: Option<Color>,
    effective_color: Color,
    width: f32,
    has_waypoints: bool,
}

struct ConnectorContext {
    target: ConnectorTarget,
    enabled: bool,
    properties: ConnectorProperties,
}

#[derive(Clone)]
struct ConnectorPopups {
    target: ConnectorTarget,
    ids: Vec<egui::Id>,
}

#[derive(Clone, Copy)]
struct ShapeProperties {
    shape: ShapeKind,
    /// The selected shapes have different kinds, so every shape choice applies.
    mixed_shape: bool,
    fill: Option<Color>,
    stroke: Option<Color>,
    /// Outline drawn when no explicit stroke is set and the shape has no fill.
    auto_stroke: Color,
    stroke_width: f32,
}

impl ShapeProperties {
    fn visible_stroke(self) -> Option<Color> {
        self.stroke
            .or_else(|| self.fill.is_none().then_some(self.auto_stroke))
    }
}

struct ShapeContext {
    target: ConnectorTarget,
    enabled: bool,
    properties: ShapeProperties,
}

enum BoardObjectContext {
    Connector(ConnectorContext),
    Shape(ShapeContext),
}

impl BoardObjectContext {
    fn target(&self) -> &ConnectorTarget {
        match self {
            Self::Connector(context) => &context.target,
            Self::Shape(context) => &context.target,
        }
    }

    fn enabled(&self) -> bool {
        match self {
            Self::Connector(context) => context.enabled,
            Self::Shape(context) => context.enabled,
        }
    }
}

enum ShapeChange {
    Shape(ShapeKind),
    Fill(Option<Color>),
    Stroke(Option<Color>),
    StrokeWidth(f32),
}

impl ShapeChange {
    fn label(&self) -> &'static str {
        match self {
            Self::Shape(_) => "Change shape",
            Self::Fill(_) => "Fill color",
            Self::Stroke(_) => "Outline color",
            Self::StrokeWidth(_) => "Outline width",
        }
    }

    fn apply(&self, object: &mut CanvasObject, auto_stroke: Color) {
        match *self {
            Self::Shape(kind) => {
                if let CanvasObjectKind::Shape { shape, .. } = &mut object.kind {
                    if *shape != kind || object.stencil.is_some() {
                        object.rounding = None;
                        object.rectangle_sides = None;
                        object.double_ellipse_margin = None;
                        object.stencil = None;
                    }
                    *shape = kind;
                }
            }
            Self::Fill(color) => object.style.fill = color,
            Self::Stroke(color) => object.style.stroke = color,
            Self::StrokeWidth(width) => {
                object.style.stroke_width = width;
                // An automatic outline has a fixed width, so a chosen width pins its color.
                object.style.stroke.get_or_insert(auto_stroke);
            }
        }
    }
}

/// Shortcut shown below the contextual board-object controls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContextAction {
    EditLabel,
    FormatPanel,
}

#[derive(Clone, Copy)]
struct ColorControl {
    label: &'static str,
    none: &'static str,
    key: &'static str,
    icon: &'static str,
}

#[derive(Clone, Copy)]
struct WidthControl {
    label: &'static str,
    key: &'static str,
    salt: &'static str,
}

const CONNECTOR_COLOR: ColorControl = ColorControl {
    label: "Connector color",
    none: "Auto",
    key: "connector",
    icon: icons::FORMAT,
};
const CONNECTOR_WIDTH: WidthControl = WidthControl {
    label: "Connector width",
    key: "connector",
    salt: "connector-width",
};
const SHAPE_FILL: ColorControl = ColorControl {
    label: "Fill color",
    none: "No fill",
    key: "shape_fill",
    icon: icons::FORMAT,
};
const SHAPE_OUTLINE: ColorControl = ColorControl {
    label: "Outline color",
    none: "Auto",
    key: "shape_outline",
    icon: icons::TOPIC_STYLE,
};
const SHAPE_OUTLINE_WIDTH: WidthControl = WidthControl {
    label: "Outline width",
    key: "shape_outline",
    salt: "shape-outline-width",
};

#[derive(Clone, Copy)]
struct ColorDraft {
    owner: egui::Id,
    value: egui::ecolor::Hsva,
    frame: u64,
    canceled: bool,
}

#[derive(Clone, Copy)]
struct WidthDraft {
    owner: egui::Id,
    value: f32,
    frame: u64,
}

enum ConnectorChange {
    Route(ConnectorRoute),
    ArrowStart(bool),
    ArrowEnd(bool),
    Color(Option<Color>),
    Width(f32),
    ClearWaypoints,
}

impl ConnectorChange {
    fn label(&self) -> &'static str {
        match self {
            Self::Route(_) => "Connector route",
            Self::ArrowStart(_) => "Arrow at start",
            Self::ArrowEnd(_) => "Arrow at end",
            Self::Color(_) => "Connector color",
            Self::Width(_) => "Connector width",
            Self::ClearWaypoints => "Clear connector waypoints",
        }
    }

    fn apply(&self, connector: &mut thinoda_core::CanvasConnector) {
        match *self {
            Self::Route(route) => connector.route = route,
            Self::ArrowStart(enabled) => connector.set_arrow_start(enabled),
            Self::ArrowEnd(enabled) => connector.set_arrow_end(enabled),
            Self::Color(color) => connector.color = color,
            Self::Width(width) => connector.width = width,
            Self::ClearWaypoints => connector.waypoints = Default::default(),
        }
    }
}

fn connector_popup_slot(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("board_connector_popups", viewport))
}

fn ink_popup_slot(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("board_ink_popups", viewport))
}

#[derive(Clone)]
pub(crate) enum BoardStyleClipboard {
    Shape(
        ObjectStyle,
        Option<std::sync::Arc<thinoda_core::label_style::LabelStyle>>,
    ),
    Connector {
        style: ObjectStyle,
        color: Option<Color>,
        width: f32,
        route: ConnectorRoute,
        arrow_start: bool,
        arrow_end: bool,
        start_marker: Option<ConnectorMarker>,
        end_marker: Option<ConnectorMarker>,
        start_marker_size: Option<f32>,
        end_marker_size: Option<f32>,
        start_marker_unfilled: bool,
        end_marker_unfilled: bool,
        line_jumps: Option<LineJumps>,
        edge_shape: Option<EdgeShape>,
    },
    Ink {
        style: ObjectStyle,
        color: Color,
        width: f32,
        tool: InkTool,
    },
}

impl BoardStyleClipboard {
    pub(crate) fn from_object(object: &CanvasObject) -> Self {
        match &object.kind {
            CanvasObjectKind::Shape { .. } => Self::Shape(object.style, object.label_style.clone()),
            CanvasObjectKind::Connector(connector) => Self::Connector {
                style: object.style,
                color: connector.color,
                width: connector.width,
                route: connector.route,
                arrow_start: connector.arrow_start,
                arrow_end: connector.arrow_end,
                start_marker: connector.start_marker,
                end_marker: connector.end_marker,
                start_marker_size: connector.start_marker_size,
                end_marker_size: connector.end_marker_size,
                start_marker_unfilled: connector.start_marker_unfilled,
                end_marker_unfilled: connector.end_marker_unfilled,
                line_jumps: connector.line_jumps,
                edge_shape: connector.edge_shape,
            },
            CanvasObjectKind::Ink(ink) => Self::Ink {
                style: object.style,
                color: ink.color,
                width: ink.width,
                tool: ink.tool,
            },
        }
    }

    pub(crate) fn matches(&self, object: &CanvasObject) -> bool {
        matches!(
            (self, &object.kind),
            (Self::Shape(..), CanvasObjectKind::Shape { .. })
                | (Self::Connector { .. }, CanvasObjectKind::Connector(_))
                | (Self::Ink { .. }, CanvasObjectKind::Ink(_))
        )
    }

    pub(crate) fn apply(&self, object: &mut CanvasObject) {
        match (self.clone(), &mut object.kind) {
            (Self::Shape(style, label_style), CanvasObjectKind::Shape { .. }) => {
                object.style = style;
                object.label_style = label_style;
            }
            (
                Self::Connector {
                    style,
                    color,
                    width,
                    route,
                    arrow_start,
                    arrow_end,
                    start_marker,
                    end_marker,
                    start_marker_size,
                    end_marker_size,
                    start_marker_unfilled,
                    end_marker_unfilled,
                    line_jumps,
                    edge_shape,
                },
                CanvasObjectKind::Connector(connector),
            ) => {
                object.style = style;
                connector.color = color;
                connector.width = width;
                connector.route = route;
                connector.arrow_start = arrow_start;
                connector.arrow_end = arrow_end;
                connector.start_marker = start_marker;
                connector.end_marker = end_marker;
                connector.start_marker_size = start_marker_size;
                connector.end_marker_size = end_marker_size;
                connector.start_marker_unfilled = start_marker_unfilled;
                connector.end_marker_unfilled = end_marker_unfilled;
                connector.line_jumps = line_jumps;
                connector.edge_shape = edge_shape;
            }
            (
                Self::Ink {
                    style,
                    color,
                    width,
                    tool,
                },
                CanvasObjectKind::Ink(ink),
            ) => {
                object.style = style;
                ink.color = color;
                ink.width = width;
                ink.tool = tool;
            }
            _ => unreachable!("style compatibility is checked before editing"),
        }
    }
}

pub(crate) fn shape_name(shape: ShapeKind) -> &'static str {
    match shape {
        ShapeKind::Rectangle => "Rectangle",
        ShapeKind::RoundedRectangle => "Rounded rectangle",
        ShapeKind::Ellipse => "Ellipse",
        ShapeKind::DoubleEllipse => "Double ellipse",
        ShapeKind::FinalState => "Final state",
        ShapeKind::Diamond => "Diamond",
        ShapeKind::Triangle => "Triangle",
        ShapeKind::RightTriangle => "Right triangle",
        ShapeKind::Parallelogram => "Parallelogram",
        ShapeKind::Trapezoid => "Trapezoid",
        ShapeKind::Pentagon => "Pentagon",
        ShapeKind::Hexagon => "Hexagon",
        ShapeKind::Octagon => "Octagon",
        ShapeKind::Star => "Star",
        ShapeKind::Plus => "Plus",
        ShapeKind::Arrow => "Arrow",
        ShapeKind::DoubleArrow => "Double arrow",
        ShapeKind::Chevron => "Chevron",
        ShapeKind::Cloud => "Cloud",
        ShapeKind::Callout => "Callout",
        ShapeKind::Cylinder => "Cylinder",
        ShapeKind::Document => "Document",
        ShapeKind::Process => "Process",
        ShapeKind::PredefinedProcess => "Predefined process",
        ShapeKind::Decision => "Decision",
        ShapeKind::Terminator => "Terminator",
        ShapeKind::Data => "Data",
        ShapeKind::ManualInput => "Manual input",
        ShapeKind::Preparation => "Preparation",
        ShapeKind::Delay => "Delay",
        ShapeKind::OffPageConnector => "Off-page connector",
    }
}

pub(crate) fn configure_board_labels(ctx: &Context, key: &str, view: &mut MapView) {
    let id = egui::Id::unique(("board_labels_language", key));
    let language = i18n::lang();
    if ctx.data(|data| data.get_temp::<i18n::Lang>(id)) == Some(language) {
        return;
    }
    view.smart_locale = match language {
        i18n::Lang::En => "en",
        i18n::Lang::De => "de",
        i18n::Lang::Es => "es",
        i18n::Lang::Fr => "fr",
        i18n::Lang::Da => "da",
        i18n::Lang::Nl => "nl",
        i18n::Lang::Pt => "pt-PT",
        i18n::Lang::It => "it",
        i18n::Lang::Pl => "pl",
        i18n::Lang::PtBr => "pt-BR",
    }
    .into();
    let labels = &mut view.board_labels;
    labels.sticky = t("Sticky note").into();
    labels.text = t("Text card").into();
    labels.image = t("Image card").into();
    labels.shape = t("Shape").into();
    labels.container = t("Container").into();
    labels.collapsed = t("Collapsed").into();
    labels.expanded = t("Expanded").into();
    labels.parent_container = t("Parent container").into();
    labels.contained_objects = t("Contained objects").into();
    labels.containment_hint = t("Alt+PageUp: parent; Alt+PageDown: first child; Alt+Shift+PageUp/PageDown: previous/next sibling.").into();
    labels.shape_names = ShapeKind::ALL
        .into_iter()
        .map(|shape| (shape, t(shape_name(shape)).into()))
        .collect();
    labels.connector = t("Connector").into();
    labels.ink = t("Ink stroke").into();
    labels.frame = t("Frame").into();
    labels.new_frame = t("Frame").into();
    labels.selected = t("Selected").into();
    labels.locked = t("Locked").into();
    labels.from = t("From").into();
    labels.to = t("To").into();
    labels.fixed_attachment = t("Fixed attachment").into();
    let connector_drop_hint = t(
        "Hold Shift while dropping to fix the attachment, or Alt for a free point; Alt+Shift attaches without fixing.",
    );
    labels.connector_end_hint = format!(
        "{} {}",
        t(
            "Drag to reconnect; drop on a cross or Shift-drag onto a shape or topic to fix the attachment. Press Enter to toggle fixed; arrows move a fixed point, Ctrl+arrows cycle targets (Command on macOS), Home/End cycle visible connection points."
        ),
        connector_drop_hint
    );
    labels.free_point = t("Free point").into();
    labels.resize = t("Resize board item").into();
    labels.rotate = t("Rotate board item").into();
    labels.append_table_row = t("Insert row below").into();
    labels.append_table_column = t("Insert column right").into();
    labels.resize_table_row = t("Row height").into();
    labels.resize_table_column = t("Column width").into();
    labels.resize_table_hint =
        t("Drag or use arrow keys to resize; hold Shift for larger steps.").into();
    labels.delete_table_row = t("Delete row").into();
    labels.delete_table_column = t("Delete column").into();
    labels.waypoint = t("Connector waypoint").into();
    labels.insert_waypoint = t("Add connector waypoint").into();
    labels.waypoint_hint =
        t("Drag or use arrow keys to move; double-click or press Delete to remove.").into();
    labels.insert_waypoint_hint =
        t("Drag, press Enter, or use arrow keys to add a waypoint.").into();
    labels.stencil_handle_hint =
        t("Drag to adjust; use arrow keys to nudge, Shift for larger steps.").into();
    labels.connect_up = t("Add connected shape above").into();
    labels.connect_right = t("Add connected shape to the right").into();
    labels.connect_down = t("Add connected shape below").into();
    labels.connect_left = t("Add connected shape to the left").into();
    labels.connect_hint = format!(
        "{} {}",
        t(
            "Click adds a connected copy; Ctrl+click adds only a copy; Shift+click adds only a connector. Drag to connect to another item; Ctrl+drag drops a connected copy. Use Command on macOS."
        ),
        connector_drop_hint
    );
    labels.quick_hint =
        t("Hold an arrow, or press Shift+F10 on a focused arrow, to choose the shape.").into();
    labels.label_editor = t("Board object label").into();
    labels.label_editing = t("Editing label").into();
    labels.label_edit_hint =
        t("Enter or click/tap outside to finish · Shift+Enter: new line · Esc: cancel").into();
    labels.label_edit_armed_hint =
        t("Clicking or tapping empty canvas also adds the armed shape.").into();
    labels.label_placeholder = t("Type a label").into();
    labels.label_formatting = t("Label formatting (F6)").into();
    labels.format_sections =
        ["Text", "Style", "Arrange", "Actions"].map(|label| t(label).to_owned());
    labels.text_scopes = ["Selected text", "New text"].map(|label| t(label).to_owned());
    labels.label_bold = t("Bold").into();
    labels.label_italic = t("Italic").into();
    labels.label_underline = t("Underline").into();
    labels.label_strikethrough = t("Strikethrough").into();
    labels.label_subscript = t("Subscript").into();
    labels.label_superscript = t("Superscript").into();
    labels.label_bulleted_list = t("Bulleted list").into();
    labels.label_numbered_list = t("Numbered list").into();
    labels.label_font_size = t("Font Size").into();
    labels.label_font_family = t("Font Family").into();
    labels.label_text_color = t("Text Color").into();
    labels.label_default = t("Default").into();
    labels.label_search = t("Search").into();
    labels.label_monospace = t("Monospace").into();
    labels.label_value = t("Value").into();
    labels.label_apply = t("Apply").into();
    labels.label_custom_color = t("Custom color").into();
    labels.label_invalid_color = t("Invalid color").into();
    labels.label_invalid_size = t("Invalid font size").into();
    view.minimap_labels.accessible_name = t(
        "Board minimap. Click or drag to pan; arrow keys move the view; Shift makes larger steps.",
    )
    .into();
    view.minimap_labels.tooltip =
        t("Click or drag to pan. Arrow keys move the view; Shift makes larger steps.").into();
    view.minimap_labels.viewport_offscreen = t("The current view is outside the minimap.").into();
    ctx.data_mut(|data| data.insert_temp(id, language));
}

impl ThinodaApp {
    /// The one selected board object a contextual toolbar may edit, and whether editing is allowed.
    fn single_board_object(&self) -> Option<(ConnectorTarget, bool)> {
        self.selected_board_objects()
            .filter(|(target, _)| target.owner.others.is_empty())
    }

    /// The selected board objects of one kind that the attribute ribbon edits together.
    fn selected_board_objects(&self) -> Option<(ConnectorTarget, bool)> {
        let doc = self.doc()?;
        let view = &doc.view;
        if !matches!(
            view.board_tool,
            BoardTool::Select | BoardTool::Connector | BoardTool::Shape(_)
        ) || view.board_selection.is_empty()
            || !view.selection.is_empty()
            || view.selected_object.is_some()
            || view.relationship_from.is_some()
            || view.editing_topic().is_some()
            || view.editing_board_object().is_some()
        {
            return None;
        }
        let sheet = doc.doc.sheet();
        let id = view.board_selection[0];
        let object = sheet.canvas.object(id)?;
        let kind = std::mem::discriminant(&object.kind);
        let mut others = Vec::new();
        let mut editable = !object.locked && object.group.is_none();
        for &other in &view.board_selection[1..] {
            let candidate = sheet.canvas.object(other)?;
            if std::mem::discriminant(&candidate.kind) != kind {
                return None;
            }
            if other != id && !others.contains(&other) {
                editable &= !candidate.locked && candidate.group.is_none();
                others.push(other);
            }
        }
        let enabled = editable
            && !view.has_active_canvas_gesture()
            && !doc.has_inspector_changes()
            && doc.fim_edit.is_none()
            && doc.ensure_no_pending_ink().is_ok()
            && self.mode == CenterMode::Map
            && !self.task_table_visible()
            && !self.zen
            && !self.search.open
            && !self.palette.open
            && !self.any_modal_open()
            && !self.dialogs.settings
            && !self.dialogs.about;
        Some((
            ConnectorTarget {
                owner: ConnectorOwner {
                    viewport: self.current_viewport,
                    document: doc.key.clone(),
                    instance: doc.doc.instance_id(),
                    sheet: doc.doc.active_index(),
                    root: sheet.root,
                    object: id,
                    others,
                    tool: view.board_tool,
                },
                revision: doc.doc.state_id(),
            },
            enabled,
        ))
    }

    fn connector_context(&self) -> Option<ConnectorContext> {
        let (target, enabled) = self.selected_board_objects()?;
        let doc = self.doc()?;
        let view = &doc.view;
        let canvas = &doc.doc.sheet().canvas;
        let object = canvas.object(target.owner.object)?;
        let CanvasObjectKind::Connector(connector) = &object.kind else {
            return None;
        };
        let connectors = target
            .owner
            .objects()
            .into_iter()
            .filter_map(|id| match &canvas.object(id)?.kind {
                CanvasObjectKind::Connector(connector) => Some(connector),
                _ => None,
            })
            .collect::<Vec<_>>();
        let default_color = thinoda_canvas::automatic_board_stroke(view.accent, view.dark);
        let effective_color = connector
            .color
            .or(object.style.stroke)
            .unwrap_or_else(|| crate::ui::to_color(default_color));
        Some(ConnectorContext {
            target,
            enabled,
            properties: ConnectorProperties {
                semantic: connectors.iter().any(|c| c.sankey.is_some()),
                route: connector.route,
                mixed_route: connectors.iter().any(|c| c.route != connector.route),
                // Arrow toggles read as on only when every selected connector shows that arrow.
                arrow_start: connectors.iter().all(|c| c.arrow_start),
                arrow_end: connectors.iter().all(|c| c.arrow_end),
                color: connector.color,
                effective_color,
                width: connector.width,
                has_waypoints: connectors.iter().any(|c| !c.waypoints.is_empty()),
            },
        })
    }

    fn board_object_context(&self) -> Option<BoardObjectContext> {
        self.connector_context()
            .map(BoardObjectContext::Connector)
            .or_else(|| self.shape_context().map(BoardObjectContext::Shape))
    }

    pub(crate) fn has_board_object_options(&self) -> bool {
        self.board_object_context().is_some()
    }

    fn shape_context(&self) -> Option<ShapeContext> {
        let (target, enabled) = self.selected_board_objects()?;
        let doc = self.doc()?;
        let view = &doc.view;
        let canvas = &doc.doc.sheet().canvas;
        let object = canvas.object(target.owner.object)?;
        let CanvasObjectKind::Shape { shape, .. } = &object.kind else {
            return None;
        };
        let mixed_shape = target.owner.others.iter().any(|&id| {
            canvas.object(id).is_some_and(|other| {
                !matches!(&other.kind, CanvasObjectKind::Shape { shape: kind, .. } if kind == shape)
            })
        });
        Some(ShapeContext {
            target,
            enabled,
            properties: ShapeProperties {
                shape: *shape,
                mixed_shape,
                fill: object.style.fill,
                stroke: object.style.stroke,
                auto_stroke: crate::ui::to_color(thinoda_canvas::automatic_board_stroke(
                    view.accent,
                    view.dark,
                )),
                stroke_width: object.style.stroke_width,
            },
        })
    }

    fn apply_shape_change(
        &mut self,
        target: &ConnectorTarget,
        change: ShapeChange,
    ) -> Result<ConnectorTarget, String> {
        let Some(context) = self
            .shape_context()
            .filter(|current| current.enabled && current.target == *target)
        else {
            return Err(t("Not possible here").into());
        };
        let label = change.label();
        let auto_stroke = context.properties.auto_stroke;
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        doc.doc
            .update_canvas_objects(label, &target.owner.objects(), |object| {
                change.apply(object, auto_stroke);
            })
            .map_err(|error| error.to_string())?;
        Ok(ConnectorTarget {
            revision: doc.doc.state_id(),
            ..target.clone()
        })
    }

    /// Starts inline editing of the selected shape or connector label, as F2 does.
    fn edit_board_label(&mut self, target: &ConnectorTarget) -> Result<(), String> {
        if !self
            .single_board_object()
            .is_some_and(|(current, enabled)| enabled && current == *target)
        {
            return Err(t("Not possible here").into());
        }
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        if doc.view.begin_board_label(&doc.doc, target.owner.object) {
            Ok(())
        } else {
            Err(t("Not possible here").into())
        }
    }

    fn apply_connector_change(
        &mut self,
        target: &ConnectorTarget,
        change: ConnectorChange,
    ) -> Result<ConnectorTarget, String> {
        if !self
            .connector_context()
            .is_some_and(|current| current.enabled && current.target == *target)
        {
            return Err(t("Not possible here").into());
        }
        let label = change.label();
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        doc.doc
            .update_canvas_objects(label, &target.owner.objects(), |object| {
                let CanvasObjectKind::Connector(connector) = &mut object.kind else {
                    unreachable!("connector ownership was checked before the edit")
                };
                change.apply(connector);
            })
            .map_err(|error| error.to_string())?;
        Ok(ConnectorTarget {
            revision: doc.doc.state_id(),
            ..target.clone()
        })
    }

    pub(crate) fn close_connector_popups(ctx: &Context, viewport: egui::ViewportId) {
        let slot = connector_popup_slot(viewport);
        let popups = ctx.data_mut(|data| {
            let popups = data.get_temp::<ConnectorPopups>(slot);
            data.remove::<ConnectorPopups>(slot);
            popups
        });
        if let Some(popups) = popups {
            for id in popups.ids {
                egui::Popup::close_id(ctx, id);
            }
        }
    }

    /// Phone-width replacement for the header Format/Symbols toggles: a right-edge rail that
    /// opens one inspector tab at a time, or closes the pane when its active tab is chosen again.
    pub(crate) fn compact_inspector_rail(&mut self, ctx: &Context, canvas: Rect) {
        use crate::app::{FormatTab, SidebarFamily};

        let has_fim = self.doc().is_some_and(|doc| doc.doc.sheet().fim.is_some());
        let open = self.settings.show_format_panel && self.sidebar_family == SidebarFamily::Format;
        let active = self.format_tab;
        let rows = 4.0 + f32::from(u8::from(has_fim));
        // Too-short canvases keep the rail off the context strip; the pane header still closes.
        if canvas.height() < BOARD_TOOLBAR_TOP_INSET + 20.0 + rows * 20.0 {
            return;
        }
        let row_height =
            ((canvas.height() - BOARD_TOOLBAR_TOP_INSET - 20.0) / rows).clamp(20.0, 34.0);
        let mut chosen = None;
        egui::Area::new(egui::Id::unique("thinoda_compact_inspector_rail"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(canvas.right_top() + vec2(-8.0, BOARD_TOOLBAR_TOP_INSET))
            .constrain_to(canvas)
            .movable(false)
            .show(ctx, |ui| {
                widgets::card(ui).show(ui, |ui| {
                    ui.set_width(34.0);
                    let tabs = [
                        (FormatTab::Style, icons::TOPIC_STYLE, "Style panel"),
                        (FormatTab::Data, icons::TABLE, "Data panel"),
                        (FormatTab::Map, icons::MAP, "Map panel"),
                        (FormatTab::Stencils, icons::BOARD_SHAPES, "Stencils panel"),
                        (FormatTab::Fim, icons::STACK, "FIM panel"),
                    ];
                    for (tab, icon, label) in &tabs[..4 + usize::from(has_fim)] {
                        if board_tool_button(
                            ui,
                            (*icon).into(),
                            label,
                            open && active == *tab,
                            true,
                            row_height,
                        )
                        .1
                        {
                            chosen = Some(*tab);
                        }
                    }
                });
            });
        let Some(tab) = chosen else {
            return;
        };
        if open && active == tab {
            self.settings.show_format_panel = false;
        } else {
            let result = self
                .doc_mut()
                .map_or(Ok(()), |doc| doc.flush_inspector_edit(ctx));
            if let Err(error) = result {
                self.toasts.error(error);
                return;
            }
            self.sidebar_family = SidebarFamily::Format;
            self.format_tab = tab;
            self.settings.show_format_panel = true;
        }
        self.save_settings();
    }

    pub(crate) fn board_toolbar(
        &mut self,
        ctx: &Context,
        canvas: Rect,
        editing_toolbar: Option<Rect>,
    ) -> Option<Rect> {
        let doc = self.doc()?;
        let tool = doc.view.board_tool;
        let show_minimap = doc.view.show_minimap;
        let show_layers = doc.show_layers;
        let compact_tools = self.studio_enabled()
            && (crate::ui::compact_inspector_layout(canvas.width())
                || !doc.doc.sheet().presentation.slides.is_empty());
        let collapsed_id = egui::Id::unique(("board_toolbar_collapsed", &doc.key));
        let mut collapsed = ctx
            .data(|data| data.get_temp::<bool>(collapsed_id))
            .unwrap_or(true);
        let mut command = None;
        let mut insert_shape = None;
        let mut insert_table = None;
        let mut insert_smart_view = None;
        let content_width = (canvas.width() - 36.0).max(0.0);
        let toolbar_width = if collapsed {
            content_width.min(34.0)
        } else {
            content_width.min(200.0)
        };
        let toolbar_left = canvas.left() + 12.0;
        let toolbar_right = toolbar_left + toolbar_width + 16.0;
        let editing_toolbar = editing_toolbar
            .filter(|rect| rect.right() > toolbar_left && rect.left() < toolbar_right);
        if editing_toolbar
            .is_some_and(|rect| rect.bottom() + 8.0 + MIN_BOARD_TOOLBAR_HEIGHT > canvas.bottom())
        {
            return None;
        }
        let top_inset = editing_toolbar
            .map_or(BOARD_TOOLBAR_TOP_INSET, |rect| {
                (rect.bottom() - canvas.top() + 8.0).max(BOARD_TOOLBAR_TOP_INSET)
            })
            .min((canvas.height() - MIN_BOARD_TOOLBAR_HEIGHT).max(0.0));
        let row_height = ((canvas.height() - top_inset - 20.0) * 0.5).clamp(20.0, 34.0);
        let inner_height = (canvas.height() - top_inset - 16.0).max(0.0);
        let toolbar = egui::Area::new(egui::Id::unique("thinoda_board_toolbar"))
            .order(egui::Order::Middle)
            .fixed_pos(canvas.left_top() + vec2(12.0, top_inset))
            .constrain_to(canvas)
            .movable(false)
            .show(ctx, |ui| {
                widgets::card(ui).show(ui, |ui| {
                    ui.set_width(toolbar_width);
                    ui.set_max_height(inner_height);
                    let inner_top = ui.cursor().min.y;
                    let (toggle_icon, toggle_label) = if collapsed {
                        (icons::ARROW_RIGHT, "Expand board toolbar")
                    } else {
                        (icons::ARROW_LEFT, "Collapse board toolbar")
                    };
                    if board_tool_button(
                        ui,
                        toggle_icon.into(),
                        toggle_label,
                        false,
                        collapsed,
                        row_height,
                    )
                    .1
                    {
                        collapsed = !collapsed;
                    }
                    if compact_tools && collapsed && tool == BoardTool::Select {
                        return;
                    }
                    let available_height =
                        (inner_height - (ui.cursor().min.y - inner_top)).max(0.0);
                    let scroll = egui::ScrollArea::vertical()
                        .id_salt("board_toolbar_scroll")
                        .min_scrolled_height(0.0)
                        .max_height(available_height);
                    scroll.show(ui, |ui| {
                        for (value, label) in [
                            (BoardTool::Select, "Select tool"),
                            (BoardTool::Hand, "Hand tool"),
                            (BoardTool::Sticky, "Sticky note"),
                            (BoardTool::Text, "Text card"),
                        ] {
                            if board_tool_button(
                                ui,
                                board_tool_glyph(value),
                                label,
                                value == tool,
                                collapsed,
                                row_height,
                            )
                            .1
                            {
                                command = Some(Cmd::BoardTool(value));
                            }
                        }
                        board_tool_popup(
                            ui,
                            board_tool_glyph(BoardTool::Shape(ShapeKind::Rectangle)),
                            "Shape library",
                            collapsed,
                            matches!(tool, BoardTool::Shape(_)),
                            row_height,
                            |ui| {
                                let current = match tool {
                                    BoardTool::Shape(shape) => Some(shape),
                                    _ => None,
                                };
                                match shape_grid(ui, canvas, current, t, true) {
                                    Some(ShapePick::Choose(shape)) => {
                                        // Choosing the armed tile again finishes placing shapes.
                                        command = Some(Cmd::BoardTool(
                                            if tool == BoardTool::Shape(shape) {
                                                BoardTool::Select
                                            } else {
                                                BoardTool::Shape(shape)
                                            },
                                        ));
                                    }
                                    Some(ShapePick::Insert(shape)) => insert_shape = Some(shape),
                                    // The board takes the drop, so get the menu out of the way.
                                    Some(ShapePick::Dragged) => {}
                                    None => return,
                                }
                                ui.close_kind(egui::UiKind::Menu);
                            },
                        );
                        board_tool_popup(
                            ui,
                            CommandIcon::from(icons::TABLE).with_tone(ribbon::IconTone::Create),
                            "Insert table",
                            collapsed,
                            false,
                            row_height,
                            |ui| {
                                if let Some(size) = crate::board_table_ui::insert_table_controls(ui)
                                {
                                    insert_table = Some(size);
                                    ui.close_kind(egui::UiKind::Menu);
                                }
                            },
                        );
                        let mut open_smart_gallery = false;
                        board_tool_popup(
                            ui,
                            CommandIcon::from(icons::SMART_OBJECTS)
                                .with_tone(ribbon::IconTone::Create),
                            "Smart Objects",
                            collapsed,
                            false,
                            row_height,
                            |ui| crate::ui::scroll_menu(ui, |ui| {
                                let allowed = widgets::touch_activation_allowed(ui.ctx());
                                if ui.button(t("SmartArt gallery…")).clicked() && allowed {
                                    open_smart_gallery = true;
                                    ui.close_kind(egui::UiKind::Menu);
                                }
                                ui.separator();
                                for definition in
                                    thinoda_core::smart_view::builtin_smart_view_definitions()
                                        .iter()
                                        .filter(|d| {
                                            d.mark
                                                != thinoda_core::smart_view::SmartMarkFamily::Diagram
                                        })
                                {
                                    if ui.button(t(&definition.title)).clicked() && allowed {
                                        insert_smart_view = Some(definition.id.clone());
                                        ui.close_kind(egui::UiKind::Menu);
                                    }
                                }
                            }),
                        );
                        if open_smart_gallery {
                            crate::board_smart_gallery::open_insert(ui.ctx());
                        }
                        for (value, label) in [
                            (BoardTool::Connector, "Connector tool"),
                            (BoardTool::Frame, "Frame tool"),
                            (BoardTool::Pen, "Pen"),
                            (BoardTool::Highlighter, "Highlighter"),
                            (BoardTool::ObjectEraser, "Object eraser"),
                            (BoardTool::PixelEraser, "Pixel eraser"),
                            (BoardTool::Lasso, "Lasso"),
                        ] {
                            if board_tool_button(
                                ui,
                                board_tool_glyph(value),
                                label,
                                value == tool,
                                collapsed,
                                row_height,
                            )
                            .1
                            {
                                command = Some(Cmd::BoardTool(value));
                            }
                        }
                        if board_tool_button(
                            ui,
                            CommandIcon::from(icons::IMAGE).with_tone(ribbon::IconTone::Create),
                            "Image card",
                            false,
                            collapsed,
                            row_height,
                        )
                        .1
                        {
                            command = Some(Cmd::BoardImage);
                        }
                        ui.separator();
                        if board_tool_button(
                            ui,
                            icons::BOARD_MINIMAP.into(),
                            "Board minimap",
                            show_minimap,
                            collapsed,
                            row_height,
                        )
                        .1
                        {
                            command = Some(Cmd::BoardMinimap);
                        }
                        if board_tool_button(
                            ui,
                            icons::STACK.into(),
                            "Layers",
                            show_layers,
                            collapsed,
                            row_height,
                        )
                        .1
                        {
                            command = Some(Cmd::BoardLayers);
                        }
                        crate::ui::reveal_changed_focus(ui);
                    });
                });
            });
        if compact_tools
            && (command.is_some()
                || insert_shape.is_some()
                || insert_table.is_some()
                || insert_smart_view.is_some())
        {
            collapsed = true;
        }
        ctx.data_mut(|data| data.insert_temp(collapsed_id, collapsed));
        if let Some(command) = command {
            self.exec(ctx, command);
        }
        if let Some(shape) = insert_shape {
            self.insert_board_shape(ctx, shape);
        }
        if let Some((rows, columns)) = insert_table {
            self.insert_board_table(ctx, rows, columns);
        }
        if let Some(definition_id) = insert_smart_view {
            self.insert_board_smart_object(ctx, &definition_id);
        }
        Some(toolbar.response.rect)
    }

    pub(crate) fn board_object_options_toolbar(
        &mut self,
        ctx: &Context,
        canvas: Rect,
        _card_text_open: bool,
    ) -> Option<Rect> {
        let viewport = self.current_viewport;
        let Some(context) = self.board_object_context() else {
            Self::close_connector_popups(ctx, viewport);
            return None;
        };
        let target = context.target().clone();
        let enabled = context.enabled();
        let selected = 1 + target.owner.others.len();
        let heading = match &context {
            BoardObjectContext::Connector(_) => "Connector options",
            BoardObjectContext::Shape(_) => "Shape options",
        };
        let popup_slot = connector_popup_slot(viewport);
        let previous = ctx.data(|data| data.get_temp::<ConnectorPopups>(popup_slot));
        if previous
            .as_ref()
            .is_some_and(|previous| !enabled || previous.target != target)
        {
            Self::close_connector_popups(ctx, viewport);
        }
        let format_panel_open =
            self.inspector_visible(ctx) && self.sidebar_family == crate::app::SidebarFamily::Format;
        let doc = self.doc_mut()?;
        let owner = format_menu::owner(&doc.doc, &doc.view);
        format_menu::prepare(ctx, owner);
        let (anchor, controls) = doc.view.selected_board_geometry(&doc.doc)?;
        if !anchor.intersects(canvas) {
            Self::close_connector_popups(ctx, viewport);
            return None;
        }
        let area_id = format_menu::area_id(ctx);
        let mut section = format_menu::section(ctx, owner, Section::Style);
        let mut sections = vec![(Section::Actions, t("Actions"))];
        if enabled {
            sections.splice(
                0..0,
                [(Section::Text, t("Text")), (Section::Style, t("Style"))],
            );
        }
        if self.has_context_arrange_controls() {
            sections.insert(sections.len() - 1, (Section::Arrange, t("Arrange")));
        }
        if !sections.iter().any(|(value, _)| *value == section) {
            section = Section::Actions;
        }
        let size = format_menu::desired_size(ctx, owner, section, canvas.width());
        let compact_open = crate::ui::compact_selection_menu_open(ctx);
        let sizing_pass =
            !compact_open && !format_menu::has_measurement(ctx, owner, section, canvas.width());
        let toolbox = Rect::from_min_size(canvas.min, vec2(76.0, canvas.height()));
        let layout = crate::ui::selection_menu_layout(
            canvas,
            anchor,
            size,
            &[toolbox],
            &controls,
            sizing_pass,
            compact_open,
        );
        let Some((strip, compact)) = layout else {
            Self::close_connector_popups(ctx, viewport);
            return None;
        };
        let mut connector_change = None;
        let mut shape_change = None;
        let mut popups = Vec::new();
        let mut action = None;
        let mut command = None;
        if !format_menu::claim(ctx, format_menu::Producer::Selection) {
            return ctx.memory(|memory| memory.area_rect(area_id));
        }
        let area = egui::Area::new(area_id)
            .order(format_menu::ORDER)
            .fixed_pos(strip.min)
            .constrain_to(canvas)
            .movable(false)
            .sizing_pass(sizing_pass)
            .show(ctx, |ui| {
                ui.set_max_width(strip.width());
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let mut content = |ui: &mut egui::Ui| {
                        let width = if compact {
                            size.x.min((canvas.width() - 12.0).max(1.0))
                        } else {
                            strip.width()
                        };
                        ui.set_width((width - 16.0).max(1.0));
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.spacing_mut().button_padding.x = 4.0;
                        ui.push_id(&target.owner, |ui| {
                            let previous_section = section;
                            format_menu::tabs(ui, &mut section, &sections, true);
                            if section != previous_section {
                                Self::close_connector_popups(ctx, viewport);
                                format_menu::set_section(ctx, owner, section);
                                section = previous_section;
                                ctx.request_repaint();
                            }
                            ui.add_enabled_ui(enabled || section == Section::Actions, |ui| {
                                match section {
                                    Section::Text => {
                                        if canvas.height() > 220.0 {
                                            ui.label(
                                                egui::RichText::new(t(if selected > 1 {
                                                    "Selected objects"
                                                } else {
                                                    "Selected object"
                                                }))
                                                .small(),
                                            );
                                        }
                                        popups = self.board_context_text_properties(ui);
                                    }
                                    Section::Arrange => command = self.context_arrange_controls(ui),
                                    Section::Actions => {
                                        if enabled {
                                            ui.horizontal_wrapped(|ui| {
                                                action = context_action_controls(
                                                    ui,
                                                    true,
                                                    28.0,
                                                    selected == 1,
                                                    format_panel_open,
                                                );
                                            });
                                        }
                                        command = self.selection_context_actions(ui);
                                    }
                                    Section::Style => {
                                        let heading = if selected > 1 {
                                            format!("{} ({selected})", t(heading))
                                        } else {
                                            t(heading).to_owned()
                                        };
                                        ui.label(egui::RichText::new(heading).small());
                                        ui.horizontal_wrapped(|ui| match &context {
                                            BoardObjectContext::Connector(connector) => {
                                                (connector_change, popups) =
                                                    connector_context_controls(
                                                        ui, canvas, true, 34.0, connector,
                                                    );
                                            }
                                            BoardObjectContext::Shape(shape) => {
                                                (shape_change, popups) = shape_context_controls(
                                                    ui, canvas, true, 34.0, shape,
                                                );
                                            }
                                        });
                                        if matches!(context, BoardObjectContext::Shape(_)) {
                                            crate::ui::menu_button(
                                                ui,
                                                t("More style options"),
                                                |ui| {
                                                    self.board_shape_style_properties(ui);
                                                },
                                            );
                                        }
                                    }
                                }
                            });
                            crate::ui::reveal_changed_focus(ui);
                        });
                    };
                    if compact {
                        crate::ui::compact_selection_menu(ui, false, content);
                    } else {
                        content(ui);
                    }
                });
            });
        if !compact {
            format_menu::measured(
                ctx,
                owner,
                section,
                canvas.width(),
                size.y,
                area.response.rect,
            );
        }
        if sizing_pass {
            ctx.request_repaint();
        }
        if enabled {
            let mut updated_target = target.clone();
            if let Some(current) = self.board_object_context()
                && current.target().owner == target.owner
            {
                updated_target = current.target().clone();
            }
            let result = if let Some(change) = connector_change {
                Some(self.apply_connector_change(&updated_target, change))
            } else {
                shape_change.map(|change| self.apply_shape_change(&updated_target, change))
            };
            if let Some(result) = result {
                match result {
                    Ok(updated) => updated_target = updated,
                    Err(error) => {
                        Self::close_connector_popups(ctx, viewport);
                        self.toasts.warning(error);
                        return Some(area.response.rect);
                    }
                }
            }
            ctx.data_mut(|data| {
                data.insert_temp(
                    popup_slot,
                    ConnectorPopups {
                        target: updated_target,
                        ids: popups,
                    },
                );
            });
        }
        match action {
            Some(ContextAction::EditLabel) => {
                Self::close_connector_popups(ctx, viewport);
                if let Err(error) = self.edit_board_label(&target) {
                    self.toasts.warning(error);
                }
            }
            Some(ContextAction::FormatPanel) => self.exec(ctx, Cmd::ToggleFormatPanel),
            None => {}
        }
        if let Some(command) = command {
            Self::close_connector_popups(ctx, viewport);
            self.exec(ctx, command);
        }
        let toolbar_focused = ctx
            .memory(|memory| memory.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| {
                response.enabled() && response.layer_id == area.response.layer_id
            });
        if enabled
            && toolbar_focused
            && !ctx.text_edit_focused()
            && !egui::Popup::is_any_open(ctx)
            && let Some((shortcut, Cmd::Canvas(action @ (Action::Undo | Action::Redo)))) = self
                .profile_bindings(&self.settings.keymaps, self.mode, ctx.os())
                .into_iter()
                .find(|(shortcut, _)| crate::keymaps::pressed(ctx, *shortcut))
            && ctx.input_mut(|input| input.consume_shortcut(&shortcut))
        {
            self.exec(ctx, Cmd::Canvas(action));
        }
        Some(area.response.rect)
    }

    pub(crate) fn close_ink_option_popups(ctx: &Context, viewport: egui::ViewportId) {
        let slot = ink_popup_slot(viewport);
        let popups = ctx.data_mut(|data| {
            let popups = data.get_temp::<InkOptionsPopups>(slot);
            data.remove::<InkOptionsPopups>(slot);
            popups
        });
        if let Some(popups) = popups {
            for id in popups.ids {
                egui::Popup::close_id(ctx, id);
            }
        }
    }

    pub(crate) fn ink_options_toolbar(
        &mut self,
        ctx: &Context,
        canvas: Rect,
        card_text_open: bool,
    ) -> Option<Rect> {
        let viewport = self.current_viewport;
        let doc = self.doc()?;
        let tool = doc.view.board_tool;
        if !has_ink_options(tool) {
            Self::close_ink_option_popups(ctx, viewport);
            return None;
        }
        let owner = InkOptionsOwner {
            document: doc.key.clone(),
            instance: doc.doc.instance_id(),
            sheet: doc.doc.active_index(),
            root: doc.doc.sheet().root,
            tool,
        };
        let popup_slot = ink_popup_slot(viewport);
        if ctx
            .data(|data| data.get_temp::<InkOptionsPopups>(popup_slot))
            .is_some_and(|previous| previous.owner != owner)
        {
            Self::close_ink_option_popups(ctx, viewport);
        }
        let auto_color_id = egui::Id::unique(("board_ink_auto_color", &doc.key));
        let mut ink_settings = doc.view.ink_settings;
        let mut auto_color = ctx
            .data(|data| data.get_temp::<bool>(auto_color_id))
            .unwrap_or(ink_settings.color == Color::BLACK);
        let background = thinoda_core::theme::Theme::for_settings(&doc.doc.sheet().theme)
            .background(&doc.doc.sheet().theme, doc.view.dark);
        let default_ink_color = Color::highest_contrast_on(background);
        if auto_color {
            ink_settings.color = default_ink_color;
        }
        let strip = context_strip_rects(canvas, card_text_open, true).1?;
        let mut command = None;
        let mut popups = Vec::new();
        let area = egui::Area::new(egui::Id::unique(("thinoda_ink_options", viewport)))
            .order(egui::Order::Middle)
            .fixed_pos(strip.min)
            .constrain_to(strip)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_min_size(strip.size());
                ui.set_max_width(strip.width());
                ui.shrink_clip_rect(strip);
                egui::Frame::new()
                    .fill(thinoda_ui::Palette::of_ui(ui).surface)
                    .inner_margin(egui::Margin::symmetric(6, 3))
                    .show(ui, |ui| {
                        ui.set_width((strip.width() - 12.0).max(0.0));
                        ui.set_min_height((strip.height() - 6.0).max(0.0));
                        ui.push_id(
                            (&owner.document, owner.instance, owner.sheet, owner.root),
                            |ui| {
                                egui::ScrollArea::horizontal()
                                    .id_salt("board_ink_options")
                                    .scroll_source(egui::scroll_area::ScrollSource::ALL)
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                    )
                                    .max_width(ui.available_width())
                                    .min_scrolled_width(0.0)
                                    .max_height((strip.height() - 6.0).max(0.0))
                                    .min_scrolled_height(34.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.horizontal_centered(|ui| {
                                            ui.label(
                                                egui::RichText::new(t("Ink options")).small(),
                                            );
                                            if matches!(tool, BoardTool::Pen | BoardTool::Highlighter)
                                            {
                                                let color_control = board_tool_popup(
                                                    ui,
                                                    icons::FORMAT.into(),
                                                    "Ink color",
                                                    true,
                                                    false,
                                                    34.0,
                                                    |ui| {
                                                        ui.set_width(
                                                            (canvas.width() - 24.0)
                                                                .clamp(1.0, 164.0),
                                                        );
                                                        reserve_popup_scrollbar_space(ui);
                                                        let max_height = (canvas.height() - 32.0)
                                                            .clamp(1.0, 180.0);
                                                        egui::ScrollArea::vertical()
                                                            .id_salt("board_ink_color_choices")
                                                            .min_scrolled_height(
                                                                max_height.min(120.0),
                                                            )
                                                            .max_height(max_height)
                                                            .show(ui, |ui| {
                                                                ui.checkbox(
                                                                    &mut auto_color,
                                                                    t("Auto"),
                                                                );
                                                                let selected = (!auto_color)
                                                                    .then(|| {
                                                                        Color32::from_rgb(
                                                                            ink_settings.color.r,
                                                                            ink_settings.color.g,
                                                                            ink_settings.color.b,
                                                                        )
                                                                    });
                                                                if let Some(color) =
                                                                    widgets::color_swatches(
                                                                        ui,
                                                                        &crate::ui::SWATCHES,
                                                                        selected,
                                                                    )
                                                                {
                                                                    let [r, g, b, _] = color
                                                                        .to_srgba_unmultiplied();
                                                                    ink_settings.color =
                                                                        Color::rgba(
                                                                            r,
                                                                            g,
                                                                            b,
                                                                            ink_settings.color.a,
                                                                        );
                                                                    auto_color = false;
                                                                }
                                                                if !auto_color {
                                                                    let mut color = crate::ui::from_color(
                                                                        ink_settings.color,
                                                                    );
                                                                    if ui
                                                                        .color_edit_button_srgba(
                                                                            &mut color,
                                                                        )
                                                                        .accessible_name(t("Ink color"))
                                                                        .changed()
                                                                    {
                                                                        let [r, g, b, a] = color
                                                                            .to_srgba_unmultiplied();
                                                                        ink_settings.color =
                                                                            Color::rgba(r, g, b, a);
                                                                    }
                                                                }
                                                            });
                                                    },
                                                );
                                                popups.push(
                                                    egui::Popup::menu(&color_control).get_id(),
                                                );
                                                let color = if auto_color {
                                                    default_ink_color
                                                } else {
                                                    ink_settings.color
                                                };
                                                let swatch = Rect::from_min_size(
                                                    color_control.rect.left_bottom()
                                                        + vec2(8.0, -6.0),
                                                    vec2(16.0, 3.0),
                                                );
                                                ui.painter().rect_filled(
                                                    swatch,
                                                    1,
                                                    Color32::from_rgba_unmultiplied(
                                                        color.r, color.g, color.b, color.a,
                                                    ),
                                                );
                                                ui.painter().rect_stroke(
                                                    swatch,
                                                    1,
                                                    egui::Stroke::new(
                                                        1.0,
                                                        thinoda_ui::Palette::of_ui(ui).border,
                                                    ),
                                                    egui::StrokeKind::Inside,
                                                );
                                                let width_control = board_tool_popup(
                                                    ui,
                                                    icons::STROKE_WIDTH.into(),
                                                    "Ink width",
                                                    true,
                                                    false,
                                                    34.0,
                                                    |ui| {
                                                        ui.set_width(
                                                            (canvas.width() - 24.0)
                                                                .clamp(1.0, 206.0),
                                                        );
                                                        reserve_popup_scrollbar_space(ui);
                                                        let max_height = (canvas.height() - 32.0)
                                                            .clamp(1.0, 180.0);
                                                        egui::ScrollArea::vertical()
                                                            .id_salt("board_ink_width_choices")
                                                            .min_scrolled_height(
                                                                max_height.min(120.0),
                                                            )
                                                            .max_height(max_height)
                                                            .show(ui, |ui| {
                                                                width_presets(
                                                                    ui,
                                                                    &mut ink_settings.width,
                                                                    "Ink width",
                                                                );
                                                                ui.add(
                                                                    egui::DragValue::new(
                                                                        &mut ink_settings.width,
                                                                    )
                                                                    .range(
                                                                        thinoda_core::board::MIN_STROKE_WIDTH
                                                                            ..=thinoda_core::board::MAX_STROKE_WIDTH,
                                                                    ),
                                                                )
                                                                .accessible_name(t("Ink width"));
                                                            });
                                                    },
                                                );
                                                popups.push(
                                                    egui::Popup::menu(&width_control).get_id(),
                                                );
                                                let stroke_control = board_tool_popup(
                                                    ui,
                                                    board_tool_glyph(tool),
                                                    "Stroke type",
                                                    true,
                                                    false,
                                                    34.0,
                                                    |ui| {
                                                        for (value, label) in [
                                                            (BoardTool::Pen, "Pen"),
                                                            (BoardTool::Highlighter, "Highlighter"),
                                                        ] {
                                                            if board_tool_button(
                                                                ui,
                                                                board_tool_glyph(value),
                                                                label,
                                                                value == tool,
                                                                false,
                                                                34.0,
                                                            )
                                                            .1
                                                            {
                                                                command = Some(Cmd::BoardTool(value));
                                                                ui.close_kind(egui::UiKind::Menu);
                                                            }
                                                        }
                                                    },
                                                );
                                                popups.push(
                                                    egui::Popup::menu(&stroke_control).get_id(),
                                                );
                                                let opacity_control = board_tool_popup(
                                                    ui,
                                                    icons::OPACITY.into(),
                                                    "Opacity",
                                                    true,
                                                    false,
                                                    34.0,
                                                    |ui| {
                                                        ui.add(
                                                            egui::DragValue::new(
                                                                &mut ink_settings.opacity,
                                                            )
                                                            .range(0.0..=1.0)
                                                            .speed(0.01),
                                                        )
                                                        .accessible_name(t("Opacity"));
                                                    },
                                                );
                                                popups.push(
                                                    egui::Popup::menu(&opacity_control).get_id(),
                                                );
                                            } else {
                                                let radius_control = board_tool_popup(
                                                    ui,
                                                    icons::STROKE_WIDTH.into(),
                                                    "Eraser radius",
                                                    true,
                                                    false,
                                                    34.0,
                                                    |ui| {
                                                        ui.add(
                                                            egui::DragValue::new(
                                                                &mut ink_settings.eraser_radius,
                                                            )
                                                            .range(0.1..=200.0),
                                                        )
                                                        .accessible_name(t("Eraser radius"));
                                                    },
                                                );
                                                popups.push(
                                                    egui::Popup::menu(&radius_control).get_id(),
                                                );
                                            }
                                        });
                                        crate::ui::reveal_changed_focus(ui);
                                    });
                            },
                        );
                    });
            });
        if auto_color {
            ink_settings.color = default_ink_color;
        }
        ctx.data_mut(|data| {
            data.insert_temp(auto_color_id, auto_color);
            data.insert_temp(popup_slot, InkOptionsPopups { owner, ids: popups });
        });
        if let Some(doc) = self.doc_mut() {
            doc.view.ink_settings = ink_settings;
        }
        if let Some(command) = command {
            self.exec(ctx, command);
        }
        Some(area.response.rect)
    }

    /// Shift+Enter on a library tile: places the shape in free space beside
    /// the selection (or near the viewport centre) without changing the tool.
    fn insert_board_shape(&mut self, ctx: &Context, shape: ShapeKind) {
        if !self.command_available(&Cmd::BoardTool(BoardTool::Shape(shape))) {
            self.toasts.warning(t("Not possible here"));
            return;
        }
        if !self.finish_canvas_text_edit() {
            return;
        }
        let Some(doc) = self.doc_mut() else { return };
        match doc.view.insert_board_shape(&mut doc.doc, shape) {
            Ok(_) => {
                ctx.memory_mut(|memory| memory.request_focus(thinoda_canvas::MapCanvas::id()));
            }
            Err(error) => {
                self.toasts
                    .error(format!("{}: {error}", t("Not possible here")));
            }
        }
    }

    pub(crate) fn insert_board_smart_object_public(&mut self, ctx: &Context, definition_id: &str) {
        self.insert_board_smart_object(ctx, definition_id);
    }

    fn insert_board_smart_object(&mut self, ctx: &Context, definition_id: &str) {
        if !self.command_available(&Cmd::BoardTool(BoardTool::Select)) {
            self.toasts.warning(t("Not possible here"));
            return;
        }
        if !self.finish_canvas_text_edit() {
            return;
        }
        let Some(doc) = self.doc_mut() else { return };
        match doc
            .view
            .insert_board_smart_object(&mut doc.doc, definition_id)
        {
            Ok(_) => {
                ctx.memory_mut(|memory| memory.request_focus(thinoda_canvas::MapCanvas::id()));
            }
            Err(error) => {
                self.toasts
                    .error(format!("{}: {error}", t("Not possible here")));
            }
        }
    }

    /// Bottom-centre hint while a shape is armed; dismissible for the session.
    pub(crate) fn armed_shape_hint(&mut self, ctx: &Context, canvas: Rect) -> Option<Rect> {
        let doc = self.doc()?;
        if !matches!(doc.view.board_tool, BoardTool::Shape(_))
            || doc.view.editing_board_object().is_some()
            || doc.view.editing_topic().is_some()
            || canvas.width() < ARMED_SHAPE_HINT_MIN_WIDTH
            || canvas.height() < 160.0
            || ctx.data(|data| data.get_temp::<bool>(armed_shape_hint_dismissed_id())) == Some(true)
        {
            return None;
        }
        let mut dismiss = false;
        let area = egui::Area::new(egui::Id::unique("thinoda_armed_shape_hint"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(egui::pos2(canvas.center().x, canvas.bottom() - 12.0))
            .constrain_to(canvas)
            .movable(false)
            .show(ctx, |ui| {
                widgets::card(ui).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::caption(ui, t(ARMED_SHAPE_HINT));
                        let close = widgets::icon_button(ui, icons::CLOSE, t("Dismiss"), false);
                        dismiss = close.clicked() && widgets::touch_activation_allowed(ctx);
                    });
                });
            });
        if dismiss {
            ctx.data_mut(|data| data.insert_temp(armed_shape_hint_dismissed_id(), true));
        }
        Some(area.response.rect)
    }

    /// Shows properties for a selected free object instead of topic styling.
    fn apply_scene_structure(
        &mut self,
        target: &ConnectorTarget,
        change: SceneStructureChange,
    ) -> Result<(), String> {
        let (current, enabled) = self
            .single_board_object()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        if !enabled || current != *target {
            return Err(t("Not possible here").to_owned());
        }
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        let id = target.owner.object;
        if doc.doc.sheet().canvas.is_locked(id) {
            return Err(t("Locked").to_owned());
        }
        match change {
            SceneStructureChange::Container(enabled) => doc.doc.set_canvas_container(id, enabled),
            SceneStructureChange::Parent(parent) => doc.doc.reparent_canvas_objects(&[id], parent),
        }
        .map_err(|error| error.to_string())?;
        doc.view.reveal_board_object(id);
        Ok(())
    }

    fn board_structure_properties(&mut self, ui: &mut Ui) -> bool {
        let Some((target, enabled)) = self.single_board_object() else {
            return false;
        };
        let Some(doc) = self.doc() else { return false };
        let sheet = doc.doc.sheet();
        let id = target.owner.object;
        let Some(object) = sheet.canvas.object(id) else {
            return false;
        };
        if matches!(object.kind, CanvasObjectKind::Connector(_)) {
            return false;
        }
        let enabled = enabled && !sheet.canvas.is_locked(id);
        let mut container = sheet.canvas.scene.containers.contains(&id);
        let mut parent = sheet.canvas.scene.parents.get(&id).copied();
        let previous_parent = parent;
        let can_toggle = matches!(object.kind, CanvasObjectKind::Shape { .. })
            && object.rotation == 0.0
            && object.group.is_none()
            && (!container
                || (!sheet
                    .canvas
                    .scene
                    .parents
                    .values()
                    .any(|parent| *parent == id)
                    && !sheet.canvas.scene.collapsed.contains_key(&id)));
        let mut change = None;
        ui.push_id(("scene_structure", &target.owner), |ui| {
            ui.strong(t("Structure"));
            if matches!(object.kind, CanvasObjectKind::Shape { .. }) {
                ui.add_enabled_ui(enabled && can_toggle, |ui| {
                    if ui.checkbox(&mut container, t("Use as container")).changed() {
                        change = Some(SceneStructureChange::Container(container));
                    }
                }).response.on_hover_text(t(
                    "Containers must be unrotated and ungrouped. Empty and expand a container before clearing it.",
                ));
            }
            if !sheet.canvas.scene.containers.is_empty() {
                let choices = (|| {
                    let hierarchy = thinoda_core::scene_hierarchy::SceneHierarchy::from_canvas(&sheet.canvas)?;
                    let descendants: std::collections::BTreeSet<_> = hierarchy
                        .descendant_closure(&[id])?.into_iter().collect();
                    let projection = thinoda_core::scene::CollapsePreview::new(sheet, &[])?;
                    Ok::<_, String>(sheet.canvas.objects.iter().filter(|object| {
                        let candidate = object.id;
                        sheet.canvas.scene.containers.contains(&candidate)
                            && !descendants.contains(&candidate)
                            && !hierarchy.is_locked(candidate)
                            && !sheet.canvas.scene.collapsed.contains_key(&candidate)
                            && projection.visible_representative(candidate) == Some(candidate)
                    }).map(|object| {
                        let name = if object.label().is_empty() {
                            t("Container")
                        } else {
                            object.label()
                        };
                        (object.id, format!("{name} ({})", object.id))
                    }).collect::<Vec<_>>())
                })();
                match choices {
                    Ok(choices) => {
                        let selected = parent.and_then(|id| sheet.canvas.object(id))
                            .map(|object| {
                                let name = if object.label().is_empty() {
                                    t("Container")
                                } else {
                                    object.label()
                                };
                                format!("{name} ({})", object.id)
                            }).unwrap_or_else(|| t("No parent container").to_owned());
                        ui.add_enabled_ui(enabled, |ui| {
                            widgets::property_field(ui, t("Parent container"), |ui| {
                                egui::ComboBox::from_id_salt(("scene_parent", &target))
                                    .selected_text(selected)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut parent, None, t("No parent container"));
                                        for (id, name) in choices {
                                            ui.selectable_value(&mut parent, Some(id), name);
                                        }
                                    }).response
                            });
                        });
                        if parent != previous_parent {
                            change = Some(SceneStructureChange::Parent(parent));
                        }
                    }
                    Err(error) => {
                        widgets::caption(ui, &error);
                    }
                }
            }
            widgets::caption(ui, t("Free containers preserve child positions; they do not arrange contents."));
            ui.separator();
        });
        if let Some(change) = change {
            if let Err(error) = self.apply_scene_structure(&target, change) {
                self.toasts.error(error);
            }
            return true;
        }
        false
    }

    fn container_context(&self) -> Option<ContainerContext> {
        let (target, enabled) = self.single_board_object()?;
        let sheet = self.doc()?.doc.sheet();
        let id = target.owner.object;
        // Tables and their cells are arranged by the table section instead.
        if !sheet.canvas.scene.containers.contains(&id)
            || thinoda_core::scene_table::selected_table(&sheet.canvas, id).is_some()
        {
            return None;
        }
        Some(ContainerContext {
            rect: sheet.canvas.object(id)?.rect,
            collapsed: sheet.canvas.scene.collapsed.contains_key(&id),
            enabled: enabled && !sheet.canvas.is_locked(id) && !sheet.has_sankey(),
            target,
        })
    }

    fn apply_container_collapse(
        &mut self,
        target: &ConnectorTarget,
        compact: Option<thinoda_core::Rect>,
    ) -> Result<(), String> {
        let context = self
            .container_context()
            .filter(|context| context.enabled && context.target == *target)
            .ok_or_else(|| t("Not possible here").to_owned())?;
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        doc.doc
            .set_canvas_container_collapsed(context.target.owner.object, compact)
            .map_err(|error| error.to_string())?;
        doc.view.reveal_board_object(context.target.owner.object);
        Ok(())
    }

    fn apply_container_layout_policy(
        &mut self,
        target: &ConnectorTarget,
        policy: Option<ContainerLayoutPolicy>,
    ) -> Result<(), String> {
        let context = self
            .container_context()
            .filter(|context| context.enabled && context.target == *target)
            .ok_or_else(|| t("Not possible here").to_owned())?;
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        doc.doc
            .set_canvas_container_layout_policy(context.target.owner.object, policy)
            .map_err(|error| error.to_string())?;
        doc.view.reveal_board_object(context.target.owner.object);
        Ok(())
    }

    fn apply_container_layout(&mut self, target: &ConnectorTarget) -> Result<(), String> {
        let context = self
            .container_context()
            .filter(|context| context.enabled && !context.collapsed && context.target == *target)
            .ok_or_else(|| t("Not possible here").to_owned())?;
        let doc = self
            .doc_mut()
            .ok_or_else(|| t("Not possible here").to_owned())?;
        doc.doc
            .layout_canvas_container(context.target.owner.object)
            .map_err(|error| error.to_string())?;
        doc.view.reveal_board_object(context.target.owner.object);
        Ok(())
    }

    /// Returns true when a command was attempted, so properties use a fresh snapshot next frame.
    fn board_container_properties(&mut self, ui: &mut Ui) -> bool {
        let slot = egui::Id::unique(("container_collapse_draft", self.current_viewport));
        let Some(context) = self.container_context() else {
            ui.ctx().data_mut(|data| {
                data.remove::<ContainerCollapseDraft>(slot);
            });
            return false;
        };
        let mut draft = ui
            .ctx()
            .data(|data| data.get_temp::<ContainerCollapseDraft>(slot))
            .filter(|draft| context.enabled && draft.target == context.target)
            .unwrap_or_else(|| ContainerCollapseDraft {
                target: context.target.clone(),
                size: context.rect.size,
            });
        let mut apply = false;
        let policy_slot = egui::Id::unique(("container_layout_draft", self.current_viewport));
        let Some(doc) = self.doc() else { return false };
        let sheet = doc.doc.sheet();
        let Some(object) = sheet.canvas.object(context.target.owner.object) else {
            return false;
        };
        let header_supported = thinoda_core::stencil_object::supports_container_header(object);
        let expanded_frame = sheet
            .canvas
            .scene
            .collapsed
            .get(&context.target.owner.object)
            .copied()
            .unwrap_or(object.rect);
        let stored_policy = sheet
            .canvas
            .scene
            .layout_policies
            .get(&context.target.owner.object)
            .copied();
        let mut layout_draft = ui
            .ctx()
            .data(|data| data.get_temp::<ContainerLayoutDraft>(policy_slot))
            .filter(|draft| draft.target == context.target)
            .unwrap_or_else(|| ContainerLayoutDraft {
                target: context.target.clone(),
                policy: stored_policy
                    .unwrap_or_else(|| default_container_layout_policy(object, expanded_frame)),
            });
        let mut save_layout = false;
        let mut apply_layout = false;
        let mut clear_layout = false;
        ui.push_id(&context.target.owner, |ui| {
            ui.strong(t("Container"));
            ui.label(t(if context.collapsed {
                "Collapsed"
            } else {
                "Expanded"
            }));
            ui.add_enabled_ui(context.enabled, |ui| {
                if !context.collapsed {
                    widgets::caption(
                        ui,
                        t("Collapse hides contents without moving them. Set compact dimensions before collapsing."),
                    );
                    ui.push_id(context.target.revision, |ui| {
                        widgets::property_field(ui, t("Compact width"), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut draft.size.x)
                                    .speed(1.0)
                                    .range(1.0..=MAX_BOARD_COORDINATE),
                            )
                        });
                        widgets::property_field(ui, t("Compact height"), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut draft.size.y)
                                    .speed(1.0)
                                    .range(1.0..=MAX_BOARD_COORDINATE),
                            )
                        });
                    });
                }
                ui.push_id("toggle_container_collapse", |ui| {
                    apply = ui
                        .button(t(if context.collapsed {
                            "Expand container"
                        } else {
                            "Collapse container"
                        }))
                        .clicked();
                });
            });
            ui.separator();
            ui.strong(t("Child layout"));
            ui.add_enabled_ui(context.enabled, |ui| {
                let choice = match layout_draft.policy.layout {
                    ContainerLayout::Free => ContainerLayoutChoice::Free,
                    ContainerLayout::Stack {
                        axis: StackAxis::Horizontal,
                        ..
                    } => ContainerLayoutChoice::Horizontal,
                    ContainerLayout::Stack {
                        axis: StackAxis::Vertical,
                        ..
                    } => ContainerLayoutChoice::Vertical,
                };
                let mut choice = choice;
                widgets::property_field(ui, t("Layout mode"), |ui| {
                    egui::ComboBox::from_id_salt(("container_layout", &context.target))
                        .selected_text(t(match choice {
                            ContainerLayoutChoice::Free => "Free placement",
                            ContainerLayoutChoice::Horizontal => "Horizontal stack",
                            ContainerLayoutChoice::Vertical => "Vertical stack",
                        }))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut choice,
                                ContainerLayoutChoice::Free,
                                t("Free placement"),
                            );
                            ui.selectable_value(
                                &mut choice,
                                ContainerLayoutChoice::Horizontal,
                                t("Horizontal stack"),
                            );
                            ui.selectable_value(
                                &mut choice,
                                ContainerLayoutChoice::Vertical,
                                t("Vertical stack"),
                            );
                        })
                        .response
                });
                let (spacing, padding, cross_axis, resize) = match layout_draft.policy.layout {
                    ContainerLayout::Free => (
                        5.0,
                        10.0,
                        StackCrossAxisPolicy::Preserve,
                        StackResizePolicy::Preserve,
                    ),
                    ContainerLayout::Stack {
                        spacing,
                        padding,
                        cross_axis,
                        resize,
                        ..
                    } => (spacing, padding, cross_axis, resize),
                };
                let mut spacing = spacing;
                let mut padding = padding;
                let mut cross_axis = cross_axis;
                let mut resize = resize;
                if choice != ContainerLayoutChoice::Free {
                    widgets::property_field(ui, t("Cross-axis sizing"), |ui| {
                        egui::ComboBox::from_id_salt(("container_stack_cross_axis", &context.target))
                            .selected_text(t(match cross_axis {
                                StackCrossAxisPolicy::Preserve => "Preserve child cross-axis sizes",
                                StackCrossAxisPolicy::Fill => "Fill container cross-axis",
                            }))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut cross_axis,
                                    StackCrossAxisPolicy::Preserve,
                                    t("Preserve child cross-axis sizes"),
                                );
                                ui.selectable_value(
                                    &mut cross_axis,
                                    StackCrossAxisPolicy::Fill,
                                    t("Fill container cross-axis"),
                                );
                            })
                            .response
                    });
                    widgets::property_field(ui, t("Stack resizing"), |ui| {
                        egui::ComboBox::from_id_salt(("container_stack_resize", &context.target))
                            .selected_text(t(match resize {
                                StackResizePolicy::Preserve => "Preserve child sizes",
                                StackResizePolicy::FillLast => "Fill last child",
                                StackResizePolicy::GrowParent => "Grow parent to fit",
                                StackResizePolicy::FitParent => "Fit parent to contents",
                                StackResizePolicy::Distribute => "Distribute gaps",
                            }))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut resize,
                                    StackResizePolicy::Preserve,
                                    t("Preserve child sizes"),
                                );
                                ui.selectable_value(
                                    &mut resize,
                                    StackResizePolicy::FillLast,
                                    t("Fill last child"),
                                );
                                ui.selectable_value(
                                    &mut resize,
                                    StackResizePolicy::GrowParent,
                                    t("Grow parent to fit"),
                                );
                                ui.selectable_value(
                                    &mut resize,
                                    StackResizePolicy::FitParent,
                                    t("Fit parent to contents"),
                                );
                                ui.selectable_value(
                                    &mut resize,
                                    StackResizePolicy::Distribute,
                                    t("Distribute gaps"),
                                );
                            })
                            .response
                    });
                    widgets::property_field(ui, t("Stack spacing"), |ui| {
                        ui.add(
                            egui::DragValue::new(&mut spacing)
                                .range(0.0..=MAX_BOARD_COORDINATE)
                                .speed(0.5),
                        )
                    });
                    widgets::property_field(ui, t("Stack padding"), |ui| {
                        ui.add(
                            egui::DragValue::new(&mut padding)
                                .range(0.0..=MAX_BOARD_COORDINATE)
                                .speed(0.5),
                        )
                    });
                }
                layout_draft.policy.layout = match choice {
                    ContainerLayoutChoice::Free => ContainerLayout::Free,
                    ContainerLayoutChoice::Horizontal => ContainerLayout::Stack {
                        axis: StackAxis::Horizontal,
                        spacing,
                        padding,
                        cross_axis,
                        resize,
                    },
                    ContainerLayoutChoice::Vertical => ContainerLayout::Stack {
                        axis: StackAxis::Vertical,
                        spacing,
                        padding,
                        cross_axis,
                        resize,
                    },
                };
                widgets::caption(ui, t("Header side and extent affect child layout; supported stencils also use them to draw the header."));
                widgets::property_field(ui, t("Header side"), |ui| {
                    if header_supported {
                        egui::ComboBox::from_id_salt(("container_header_side", &context.target))
                            .selected_text(t(match layout_draft.policy.header.side {
                                HeaderSide::Top => "Top",
                                HeaderSide::Right => "Right",
                                HeaderSide::Bottom => "Bottom",
                                HeaderSide::Left => "Left",
                            }))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut layout_draft.policy.header.side,
                                    HeaderSide::Top,
                                    t("Top"),
                                );
                                ui.selectable_value(
                                    &mut layout_draft.policy.header.side,
                                    HeaderSide::Right,
                                    t("Right"),
                                );
                                ui.selectable_value(
                                    &mut layout_draft.policy.header.side,
                                    HeaderSide::Bottom,
                                    t("Bottom"),
                                );
                                ui.selectable_value(
                                    &mut layout_draft.policy.header.side,
                                    HeaderSide::Left,
                                    t("Left"),
                                );
                            })
                            .response
                    } else {
                        ui.label(t(match layout_draft.policy.header.side {
                            HeaderSide::Top => "Top",
                            HeaderSide::Right => "Right",
                            HeaderSide::Bottom => "Bottom",
                            HeaderSide::Left => "Left",
                        }))
                    }
                });
                let header_limit = match layout_draft.policy.header.side {
                    HeaderSide::Top | HeaderSide::Bottom => expanded_frame.size.y,
                    HeaderSide::Right | HeaderSide::Left => expanded_frame.size.x,
                }
                .min(MAX_BOARD_COORDINATE);
                layout_draft.policy.header.extent =
                    layout_draft.policy.header.extent.clamp(0.0, header_limit);
                widgets::property_field(ui, t("Header extent"), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut layout_draft.policy.header.extent)
                            .range(0.0..=header_limit)
                            .speed(0.5),
                    )
                });
                let save_enabled = stored_policy != Some(layout_draft.policy);
                ui.horizontal(|ui| {
                    save_layout = ui
                        .add_enabled(save_enabled, egui::Button::new(t("Save layout policy")))
                        .clicked();
                    apply_layout = ui
                        .add_enabled(
                            stored_policy.is_some() && !context.collapsed,
                            egui::Button::new(t("Arrange contents")),
                        )
                        .clicked();
                    clear_layout = ui
                        .add_enabled(stored_policy.is_some(), egui::Button::new(t("Clear layout")))
                        .clicked();
                });
            });
            ui.separator();
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(slot, draft.clone()));
        ui.ctx()
            .data_mut(|data| data.insert_temp(policy_slot, layout_draft.clone()));
        if apply {
            let compact = (!context.collapsed)
                .then(|| thinoda_core::Rect::from_min_size(context.rect.min, draft.size));
            if let Err(error) = self.apply_container_collapse(&context.target, compact) {
                self.toasts.error(error);
            }
            return true;
        }
        let action = if save_layout {
            Some(Some(layout_draft.policy))
        } else if clear_layout {
            Some(None)
        } else {
            None
        };
        if let Some(policy) = action {
            if let Err(error) = self.apply_container_layout_policy(&context.target, policy) {
                self.toasts.error(error);
            }
            return true;
        }
        if apply_layout {
            if let Err(error) = self.apply_container_layout(&context.target) {
                self.toasts.error(error);
            }
            return true;
        }
        false
    }

    pub(crate) fn board_semantic_properties(&mut self, ui: &mut Ui) -> bool {
        if !self.settings.enable_software_board_features {
            return false;
        }
        let Some(doc) = self.doc() else { return false };
        if doc.view.board_selection.len() != 1 || !doc.view.selection.is_empty() {
            widgets::caption(ui, t("Select one board object to edit its meaning."));
            return true;
        }
        let id = doc.view.board_selection[0];
        let sheet = doc.doc.sheet();
        let Some(object) = sheet.canvas.object(id).cloned() else {
            return true;
        };
        let locked = sheet
            .expand_board_selection(&[BoardMember::Object(id)])
            .map_or(true, |members| {
                members
                    .iter()
                    .any(|member| sheet.is_board_member_locked(*member))
            });
        let binding = sheet
            .semantic
            .as_ref()
            .and_then(|semantic| semantic.bindings.get(&id).copied());
        let is_container = sheet.canvas.scene.containers.contains(&id);
        let semantic_diagnostics = sheet.semantic.as_ref().map_or_else(Vec::new, |semantic| {
            let cache_id = ui.make_persistent_id((
                "semantic_diagnostics",
                doc.doc.instance_id(),
                doc.doc.active_index(),
                doc.doc.state_id(),
            ));
            if let Some(cached) = ui.ctx().data(|data| {
                data.get_temp::<Vec<thinoda_core::semantic::SemanticDiagnostic>>(cache_id)
            }) {
                cached
            } else {
                let diagnostics = semantic.diagnostics(sheet);
                ui.ctx()
                    .data_mut(|data| data.insert_temp(cache_id, diagnostics.clone()));
                diagnostics
            }
        });
        let mut action: Option<(SemanticRecordAction, String)> = None;
        let mut entity_update = None;
        widgets::section(ui, t("Socio-technical meaning"), true, |ui| match binding {
            Some(thinoda_core::semantic::SemanticBinding::Entity(entity_id)) => {
                if let Some(entity) = sheet
                    .semantic
                    .as_ref()
                    .and_then(|semantic| semantic.entities.get(&entity_id))
                {
                    let kind = match entity.kind() {
                        thinoda_core::semantic::SemanticEntityKind::Participant => "Participant",
                        thinoda_core::semantic::SemanticEntityKind::Role => "Role",
                        thinoda_core::semantic::SemanticEntityKind::Process => "Process",
                        thinoda_core::semantic::SemanticEntityKind::Lane => "Lane",
                        thinoda_core::semantic::SemanticEntityKind::Step => "Step",
                        thinoda_core::semantic::SemanticEntityKind::UseCase => "Use case",
                        thinoda_core::semantic::SemanticEntityKind::Boundary => "Boundary",
                    };
                    ui.label(format!("{}: {}", t(kind), entity.name()));
                    let mut edited = entity.clone();
                    let mut changed = false;
                    ui.add_enabled_ui(!locked, |ui| match &mut edited {
                        thinoda_core::semantic::SemanticEntity::Participant(value) => {
                            let original = value.kind;
                            widgets::property_field(ui, t("Participant kind"), |ui| {
                                egui::ComboBox::from_id_salt(("semantic_participant_kind", id))
                                    .selected_text(t(match value.kind {
                                        thinoda_core::semantic::ParticipantKind::Unspecified => {
                                            "Unspecified"
                                        }
                                        thinoda_core::semantic::ParticipantKind::Human => "Human",
                                        thinoda_core::semantic::ParticipantKind::Team => "Team",
                                        thinoda_core::semantic::ParticipantKind::Software => {
                                            "Software"
                                        }
                                        thinoda_core::semantic::ParticipantKind::Api => "API",
                                    }))
                                    .show_ui(ui, |ui| {
                                        for (kind, label) in [
                                            (
                                                thinoda_core::semantic::ParticipantKind::Unspecified,
                                                "Unspecified",
                                            ),
                                            (
                                                thinoda_core::semantic::ParticipantKind::Human,
                                                "Human",
                                            ),
                                            (
                                                thinoda_core::semantic::ParticipantKind::Team,
                                                "Team",
                                            ),
                                            (
                                                thinoda_core::semantic::ParticipantKind::Software,
                                                "Software",
                                            ),
                                            (
                                                thinoda_core::semantic::ParticipantKind::Api,
                                                "API",
                                            ),
                                        ] {
                                            ui.selectable_value(&mut value.kind, kind, t(label));
                                        }
                                    })
                                    .response
                            });
                            changed |= value.kind != original;
                        }
                        thinoda_core::semantic::SemanticEntity::Process(value) => {
                            changed |= ui
                                .checkbox(&mut value.black_box, t("Black-box process"))
                                .changed();
                        }
                        thinoda_core::semantic::SemanticEntity::Step(value) => {
                            let original_kind = value.kind;
                            widgets::property_field(ui, t("Step kind"), |ui| {
                                egui::ComboBox::from_id_salt(("semantic_step_kind", id))
                                    .selected_text(t(match value.kind {
                                        thinoda_core::semantic::StepKind::Task => "Task",
                                        thinoda_core::semantic::StepKind::Start => "Start",
                                        thinoda_core::semantic::StepKind::End => "End",
                                        thinoda_core::semantic::StepKind::ExclusiveDecision => {
                                            "Decision"
                                        }
                                    }))
                                    .show_ui(ui, |ui| {
                                        for (kind, label) in [
                                            (thinoda_core::semantic::StepKind::Task, "Task"),
                                            (thinoda_core::semantic::StepKind::Start, "Start"),
                                            (thinoda_core::semantic::StepKind::End, "End"),
                                            (
                                                thinoda_core::semantic::StepKind::ExclusiveDecision,
                                                "Decision",
                                            ),
                                        ] {
                                            ui.selectable_value(&mut value.kind, kind, t(label));
                                        }
                                    })
                                    .response
                            });
                            changed |= value.kind != original_kind;
                            let original_automation = value.automation;
                            widgets::property_field(ui, t("Automation"), |ui| {
                                egui::ComboBox::from_id_salt(("semantic_step_automation", id))
                                    .selected_text(t(match value.automation {
                                        thinoda_core::semantic::AutomationMode::Manual => "Manual",
                                        thinoda_core::semantic::AutomationMode::Assisted => {
                                            "Assisted"
                                        }
                                        thinoda_core::semantic::AutomationMode::Automated => {
                                            "Automated"
                                        }
                                    }))
                                    .show_ui(ui, |ui| {
                                        for (mode, label) in [
                                            (
                                                thinoda_core::semantic::AutomationMode::Manual,
                                                "Manual",
                                            ),
                                            (
                                                thinoda_core::semantic::AutomationMode::Assisted,
                                                "Assisted",
                                            ),
                                            (
                                                thinoda_core::semantic::AutomationMode::Automated,
                                                "Automated",
                                            ),
                                        ] {
                                            ui.selectable_value(
                                                &mut value.automation,
                                                mode,
                                                t(label),
                                            );
                                        }
                                    })
                                    .response
                            });
                            changed |= value.automation != original_automation;
                        }
                        thinoda_core::semantic::SemanticEntity::Boundary(value) => {
                            let original = value.kind;
                            widgets::property_field(ui, t("Boundary kind"), |ui| {
                                egui::ComboBox::from_id_salt(("semantic_boundary_kind", id))
                                    .selected_text(t(match value.kind {
                                        thinoda_core::semantic::BoundaryKind::Organization => {
                                            "Organization"
                                        }
                                        thinoda_core::semantic::BoundaryKind::SoftwareScope => {
                                            "Software scope"
                                        }
                                        thinoda_core::semantic::BoundaryKind::Trust => "Trust",
                                        thinoda_core::semantic::BoundaryKind::Visibility => {
                                            "Visibility"
                                        }
                                    }))
                                    .show_ui(ui, |ui| {
                                        for (kind, label) in [
                                            (
                                                thinoda_core::semantic::BoundaryKind::Organization,
                                                "Organization",
                                            ),
                                            (
                                                thinoda_core::semantic::BoundaryKind::SoftwareScope,
                                                "Software scope",
                                            ),
                                            (
                                                thinoda_core::semantic::BoundaryKind::Trust,
                                                "Trust",
                                            ),
                                            (
                                                thinoda_core::semantic::BoundaryKind::Visibility,
                                                "Visibility",
                                            ),
                                        ] {
                                            ui.selectable_value(&mut value.kind, kind, t(label));
                                        }
                                    })
                                    .response
                            });
                            changed |= value.kind != original;
                        }
                        _ => {}
                    });
                    let description_id = ui.make_persistent_id((
                        "semantic_description",
                        doc.doc.instance_id(),
                        doc.doc.active_index(),
                        doc.doc.state_id(),
                        id,
                        entity_id,
                    ));
                    let mut description = None;
                    ui.add_enabled_ui(!locked, |ui| {
                        widgets::property_field(ui, t("Description"), |ui| {
                            let (response, value) = semantic_text_field(
                                ui,
                                description_id,
                                semantic_description(&edited),
                            );
                            description = value;
                            response
                        });
                    });
                    if let Some(value) = description {
                        set_semantic_description(&mut edited, value);
                        changed = true;
                    }
                    if let thinoda_core::semantic::SemanticEntity::UseCase(value) = &mut edited {
                        let intent_id = ui.make_persistent_id((
                            "semantic_intent",
                            doc.doc.instance_id(),
                            doc.doc.active_index(),
                            doc.doc.state_id(),
                            id,
                            entity_id,
                        ));
                        let mut intent = None;
                        ui.add_enabled_ui(!locked, |ui| {
                            widgets::property_field(ui, t("Intent"), |ui| {
                                let (response, value) =
                                    semantic_text_field(ui, intent_id, &value.intent);
                                intent = value;
                                response
                            });
                        });
                        if let Some(intent) = intent {
                            value.intent = intent;
                            changed = true;
                        }
                    }
                    if let thinoda_core::semantic::SemanticEntity::Step(value) = &mut edited
                        && value.kind == thinoda_core::semantic::StepKind::ExclusiveDecision
                    {
                        let rationale_id = ui.make_persistent_id((
                            "semantic_rationale",
                            doc.doc.instance_id(),
                            doc.doc.active_index(),
                            doc.doc.state_id(),
                            id,
                            entity_id,
                        ));
                        let mut rationale = None;
                        ui.add_enabled_ui(!locked, |ui| {
                            widgets::property_field(ui, t("Decision and reason"), |ui| {
                                let (response, value) = semantic_text_field(
                                    ui,
                                    rationale_id,
                                    value.rationale.as_deref().unwrap_or_default(),
                                );
                                rationale = value;
                                response
                            });
                        });
                        if let Some(rationale) = rationale {
                            value.rationale = (!rationale.is_empty()).then_some(rationale);
                            changed = true;
                        }
                    }
                    if let Some(semantic) = sheet.semantic.as_ref() {
                        let bound_relations = semantic
                            .bindings
                            .values()
                            .filter_map(|binding| match binding {
                                thinoda_core::semantic::SemanticBinding::Relation(id) => Some(*id),
                                thinoda_core::semantic::SemanticBinding::Entity(_) => None,
                            })
                            .collect::<std::collections::HashSet<_>>();
                        let targets = semantic
                            .entities
                            .iter()
                            .filter_map(|(target_id, target)| {
                                let relation = semantic_relation_between_entities(
                                    entity_id,
                                    edited.kind(),
                                    *target_id,
                                    target.kind(),
                                )?;
                                let already_exists = semantic
                                    .relations
                                    .values()
                                    .any(|existing| existing == &relation);
                                (!already_exists).then_some((
                                    *target_id,
                                    target.name().to_owned(),
                                    semantic_relation_label(&relation),
                                ))
                            })
                            .collect::<Vec<_>>();
                        ui.separator();
                        widgets::caption(ui, t("Relationships"));
                        if targets.is_empty() {
                            widgets::caption(ui, t("No compatible relationship targets."));
                        } else {
                            let picker_id = ui.make_persistent_id((
                                "semantic_relationship_target",
                                doc.doc.instance_id(),
                                doc.doc.active_index(),
                                id,
                                entity_id,
                            ));
                            let mut selected = ui.ctx().data(|data| {
                                data.get_temp::<thinoda_core::semantic::SemanticEntityId>(picker_id)
                            });
                            if selected.is_none_or(|selected| {
                                !targets.iter().any(|(id, _, _)| *id == selected)
                            }) {
                                selected = targets.first().map(|(id, _, _)| *id);
                            }
                            let selected_name = selected
                                .and_then(|selected| {
                                    targets.iter().find(|(id, _, _)| *id == selected).map(
                                        |(_, name, relation)| format!("{} ({})", name, t(relation)),
                                    )
                                })
                                .unwrap_or_default();
                            widgets::property_field(ui, t("Related entity"), |ui| {
                                egui::ComboBox::from_id_salt(picker_id)
                                    .selected_text(selected_name)
                                    .show_ui(ui, |ui| {
                                        for (target_id, target_name, relation) in &targets {
                                            ui.selectable_value(
                                                &mut selected,
                                                Some(*target_id),
                                                format!("{} ({})", target_name, t(relation)),
                                            );
                                        }
                                    })
                                    .response
                            });
                            ui.ctx().data_mut(|data| {
                                if let Some(selected) = selected {
                                    data.insert_temp(picker_id, selected);
                                } else {
                                    data.remove::<thinoda_core::semantic::SemanticEntityId>(
                                        picker_id,
                                    );
                                }
                            });
                            if ui
                                .add_enabled(!locked, egui::Button::new(t("Add relationship")))
                                .clicked()
                                && let Some(target_id) = selected
                                && let Some(target) = semantic.entities.get(&target_id)
                                && let Some(relation) = semantic_relation_between_entities(
                                    entity_id,
                                    edited.kind(),
                                    target_id,
                                    target.kind(),
                                )
                            {
                                action =
                                    Some((SemanticRecordAction::Link(relation), String::new()));
                            }
                        }
                        let accountability_targets = semantic
                            .entities
                            .iter()
                            .filter_map(|(target_id, target)| {
                                let relation = semantic_accountability_between_entities(
                                    entity_id,
                                    edited.kind(),
                                    *target_id,
                                    target.kind(),
                                )?;
                                let already_exists = semantic
                                    .relations
                                    .values()
                                    .any(|existing| existing == &relation);
                                (!already_exists).then_some((*target_id, target.name().to_owned()))
                            })
                            .collect::<Vec<_>>();
                        if !accountability_targets.is_empty() {
                            let picker_id = ui.make_persistent_id((
                                "semantic_accountability_target",
                                doc.doc.instance_id(),
                                doc.doc.active_index(),
                                id,
                                entity_id,
                            ));
                            let mut selected = ui.ctx().data(|data| {
                                data.get_temp::<thinoda_core::semantic::SemanticEntityId>(picker_id)
                            });
                            if selected.is_none_or(|selected| {
                                !accountability_targets.iter().any(|(id, _)| *id == selected)
                            }) {
                                selected = accountability_targets.first().map(|(id, _)| *id);
                            }
                            let selected_name = selected
                                .and_then(|selected| {
                                    accountability_targets
                                        .iter()
                                        .find(|(id, _)| *id == selected)
                                        .map(|(_, name)| name.as_str())
                                })
                                .unwrap_or_default();
                            widgets::property_field(ui, t("Accountable performer"), |ui| {
                                egui::ComboBox::from_id_salt(picker_id)
                                    .selected_text(selected_name)
                                    .show_ui(ui, |ui| {
                                        for (target_id, target_name) in &accountability_targets {
                                            ui.selectable_value(
                                                &mut selected,
                                                Some(*target_id),
                                                target_name,
                                            );
                                        }
                                    })
                                    .response
                            });
                            ui.ctx().data_mut(|data| {
                                if let Some(selected) = selected {
                                    data.insert_temp(picker_id, selected);
                                } else {
                                    data.remove::<thinoda_core::semantic::SemanticEntityId>(
                                        picker_id,
                                    );
                                }
                            });
                            if ui
                                .add_enabled(!locked, egui::Button::new(t("Add accountability")))
                                .clicked()
                                && let Some(target_id) = selected
                                && let Some(target) = semantic.entities.get(&target_id)
                                && let Some(relation) = semantic_accountability_between_entities(
                                    entity_id,
                                    edited.kind(),
                                    target_id,
                                    target.kind(),
                                )
                            {
                                action =
                                    Some((SemanticRecordAction::Link(relation), String::new()));
                            }
                        }
                        for (relation_id, relation) in &semantic.relations {
                            if bound_relations.contains(relation_id) {
                                continue;
                            }
                            let Some(target_id) =
                                semantic_relation_other_entity(relation, entity_id)
                            else {
                                continue;
                            };
                            let Some(target) = semantic.entities.get(&target_id) else {
                                continue;
                            };
                            let candidates =
                                semantic
                                    .entities
                                    .iter()
                                    .filter_map(|(candidate_id, candidate)| {
                                        let replacement = if matches!(
                                        relation,
                                        thinoda_core::semantic::SemanticRelation::Accountability {
                                            ..
                                        }
                                    ) {
                                            semantic_accountability_between_entities(
                                                entity_id,
                                                edited.kind(),
                                                *candidate_id,
                                                candidate.kind(),
                                            )
                                        } else {
                                            semantic_relation_between_entities(
                                                entity_id,
                                                edited.kind(),
                                                *candidate_id,
                                                candidate.kind(),
                                            )
                                        }?;
                                        (std::mem::discriminant(&replacement)
                                            == std::mem::discriminant(relation)
                                            && !semantic.relations.iter().any(
                                                |(existing_id, existing)| {
                                                    existing_id != relation_id
                                                        && existing == &replacement
                                                },
                                            ))
                                        .then_some((
                                            *candidate_id,
                                            candidate.name().to_owned(),
                                            replacement,
                                        ))
                                    })
                                    .collect::<Vec<_>>();
                            let picker_id = ui.make_persistent_id((
                                "semantic_relationship_edit_target",
                                doc.doc.instance_id(),
                                doc.doc.active_index(),
                                id,
                                entity_id,
                                relation_id,
                            ));
                            let mut selected = ui.ctx().data(|data| {
                                data.get_temp::<thinoda_core::semantic::SemanticEntityId>(picker_id)
                            });
                            if selected.is_none_or(|selected| {
                                !candidates.iter().any(|(id, _, _)| *id == selected)
                            }) {
                                selected = Some(target_id);
                            }
                            let selected_name = selected
                                .and_then(|selected| {
                                    candidates
                                        .iter()
                                        .find(|(id, _, _)| *id == selected)
                                        .map(|(_, name, _)| name.as_str())
                                })
                                .unwrap_or_default();
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{}: {}",
                                    t(semantic_relation_label(relation)),
                                    target.name()
                                ));
                                if ui
                                    .add_enabled(!locked, egui::Button::new(t("Remove")))
                                    .clicked()
                                {
                                    action = Some((
                                        SemanticRecordAction::RemoveRelation(*relation_id),
                                        String::new(),
                                    ));
                                }
                            });
                            widgets::property_field(ui, t("Relationship target"), |ui| {
                                egui::ComboBox::from_id_salt(picker_id)
                                    .selected_text(selected_name)
                                    .show_ui(ui, |ui| {
                                        for (candidate_id, candidate_name, _) in &candidates {
                                            ui.selectable_value(
                                                &mut selected,
                                                Some(*candidate_id),
                                                candidate_name,
                                            );
                                        }
                                    })
                                    .response
                            });
                            ui.ctx().data_mut(|data| {
                                if let Some(selected) = selected {
                                    data.insert_temp(picker_id, selected);
                                } else {
                                    data.remove::<thinoda_core::semantic::SemanticEntityId>(
                                        picker_id,
                                    );
                                }
                            });
                            if ui
                                .add_enabled(
                                    !locked && selected != Some(target_id),
                                    egui::Button::new(t("Change target")),
                                )
                                .clicked()
                                && let Some((_, _, replacement)) = selected.and_then(|selected| {
                                    candidates.iter().find(|(id, _, _)| *id == selected)
                                })
                            {
                                action = Some((
                                    SemanticRecordAction::UpdateRelation {
                                        id: *relation_id,
                                        relation: replacement.clone(),
                                    },
                                    String::new(),
                                ));
                            }
                        }
                    }
                    if ui
                        .add_enabled(!locked, egui::Button::new(t("Unbind occurrence")))
                        .clicked()
                    {
                        action = Some((SemanticRecordAction::UnbindEntity, String::new()));
                    }
                    let can_delete = sheet.semantic.as_ref().is_some_and(|semantic| {
                        let occurrences = semantic
                            .bindings
                            .values()
                            .filter(|binding| {
                                matches!(
                                    binding,
                                    thinoda_core::semantic::SemanticBinding::Entity(bound_id)
                                        if *bound_id == entity_id
                                )
                            })
                            .count();
                        occurrences == 1
                            && !semantic.relations.values().any(|relation| {
                                semantic_relation_references_entity(relation, entity_id)
                            })
                    });
                    if ui
                        .add_enabled(
                            !locked && can_delete,
                            egui::Button::new(t("Delete semantic entity")),
                        )
                        .clicked()
                    {
                        action = Some((
                            SemanticRecordAction::DeleteBoundEntity(entity_id),
                            String::new(),
                        ));
                    }
                    if !can_delete {
                        widgets::caption(
                            ui,
                            t(
                                "Remove relationships and other occurrences before deleting this entity.",
                            ),
                        );
                    }
                    show_semantic_diagnostics(ui, &semantic_diagnostics, Some(entity_id));
                    if changed {
                        entity_update = Some((entity_id, edited));
                    }
                }
            }
            Some(thinoda_core::semantic::SemanticBinding::Relation(relation_id)) => {
                if let Some(relation) = sheet
                    .semantic
                    .as_ref()
                    .and_then(|semantic| semantic.relations.get(&relation_id))
                {
                    ui.label(match relation {
                        thinoda_core::semantic::SemanticRelation::Sequence { .. } => t("Sequence"),
                        thinoda_core::semantic::SemanticRelation::Exchange { .. } => t("Exchange"),
                        _ => t("Semantic relation"),
                    });
                    if ui
                        .add_enabled(!locked, egui::Button::new(t("Remove semantic relation")))
                        .clicked()
                    {
                        action = Some((
                            SemanticRecordAction::RemoveBoundRelation(relation_id),
                            String::new(),
                        ));
                    }
                    let entity = match relation {
                        thinoda_core::semantic::SemanticRelation::Sequence { from, .. } => {
                            Some(*from)
                        }
                        _ => None,
                    };
                    show_semantic_diagnostics(ui, &semantic_diagnostics, entity);
                }
            }
            None => match &object.kind {
                CanvasObjectKind::Shape { .. } => {
                    let label = object.label().trim();
                    if label.is_empty() {
                        widgets::caption(ui, t("Set a label before adding semantic meaning."));
                    } else {
                        widgets::caption(ui, t("Add this shape as:"));
                        let kinds = [
                            (
                                thinoda_core::semantic::SemanticEntityKind::Participant,
                                "Participant",
                                true,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::Role,
                                "Role",
                                true,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::Process,
                                "Process",
                                is_container,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::Lane,
                                "Lane",
                                is_container,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::Step,
                                "Step",
                                !is_container,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::UseCase,
                                "Use case",
                                true,
                            ),
                            (
                                thinoda_core::semantic::SemanticEntityKind::Boundary,
                                "Boundary",
                                true,
                            ),
                        ];
                        ui.horizontal_wrapped(|ui| {
                            for (kind, title, compatible) in kinds {
                                if ui
                                    .add_enabled(!locked && compatible, egui::Button::new(t(title)))
                                    .clicked()
                                {
                                    action = Some((
                                        SemanticRecordAction::Entity(kind),
                                        label.to_owned(),
                                    ));
                                }
                            }
                        });
                        if !is_container {
                            widgets::caption(
                                ui,
                                t("Use a scene container for processes and lanes."),
                            );
                        }
                    }
                }
                CanvasObjectKind::Connector(connector) => {
                    let semantic = sheet.semantic.as_ref();
                    let sequence = semantic.and_then(|semantic| {
                        Some((
                            semantic.step_for_endpoint(connector.from)?,
                            semantic.step_for_endpoint(connector.to)?,
                        ))
                    });
                    let exchange = semantic.and_then(|semantic| {
                        Some((
                            semantic.process_for_endpoint(sheet, connector.from)?,
                            semantic.process_for_endpoint(sheet, connector.to)?,
                        ))
                    });
                    ui.horizontal_wrapped(|ui| {
                            if let Some((from, to)) = sequence
                                && ui
                                    .add_enabled(!locked, egui::Button::new(t("Sequence")))
                                    .clicked()
                            {
                                action = Some((
                                    SemanticRecordAction::Sequence {
                                        from,
                                        to,
                                        label: connector.label.clone(),
                                    },
                                    String::new(),
                                ));
                            }
                            if let Some((from_process, to_process)) =
                                exchange.filter(|(from, to)| from != to)
                                && ui
                                    .add_enabled(!locked, egui::Button::new(t("Exchange")))
                                    .clicked()
                            {
                                let owner = |process| {
                                    semantic
                                        .into_iter()
                                        .flat_map(|semantic| semantic.relations.values())
                                        .find_map(|relation| match relation {
                                            thinoda_core::semantic::SemanticRelation::ProcessOwnership {
                                                process: owner_process,
                                                owner,
                                            } if *owner_process == process => Some(*owner),
                                            _ => None,
                                        })
                                };
                                action = Some((
                                    SemanticRecordAction::Exchange {
                                        from_process,
                                        to_process,
                                        internal: owner(from_process).is_some()
                                            && owner(from_process) == owner(to_process),
                                        label: connector.label.clone(),
                                    },
                                    String::new(),
                                ));
                            }
                    });
                    if sequence.is_none() && exchange.is_none() {
                        widgets::caption(
                            ui,
                            t(
                                "Bind endpoint steps or process scopes before classifying this connector.",
                            ),
                        );
                    }
                }
                CanvasObjectKind::Ink(_) => {
                    widgets::caption(
                        ui,
                        t("Semantic meaning is available for shapes and connectors."),
                    );
                }
            },
        });
        if let Some((action, name)) = action {
            let result = (|| {
                let doc = self
                    .doc_mut()
                    .ok_or_else(|| t("Not possible here").to_owned())?;
                doc.doc
                    .edit_sheet("Add semantic meaning", |sheet| {
                        let binding = match action {
                            SemanticRecordAction::Entity(kind) => {
                                let entity = match kind {
                                    thinoda_core::semantic::SemanticEntityKind::Participant => {
                                        thinoda_core::semantic::SemanticEntity::Participant(
                                            thinoda_core::semantic::Participant {
                                                kind: thinoda_core::semantic::ParticipantKind::Unspecified,
                                                name,
                                                description: String::new(),
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::Role => {
                                        thinoda_core::semantic::SemanticEntity::Role(
                                            thinoda_core::semantic::Role {
                                                name,
                                                description: String::new(),
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::Process => {
                                        thinoda_core::semantic::SemanticEntity::Process(
                                            thinoda_core::semantic::ProcessScope {
                                                name,
                                                description: String::new(),
                                                black_box: false,
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::Lane => {
                                        thinoda_core::semantic::SemanticEntity::Lane(
                                            thinoda_core::semantic::Lane {
                                                name,
                                                description: String::new(),
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::Step => {
                                        thinoda_core::semantic::SemanticEntity::Step(
                                            thinoda_core::semantic::Step {
                                                kind: thinoda_core::semantic::StepKind::Task,
                                                automation:
                                                    thinoda_core::semantic::AutomationMode::Manual,
                                                name,
                                                description: String::new(),
                                                rationale: None,
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::UseCase => {
                                        thinoda_core::semantic::SemanticEntity::UseCase(
                                            thinoda_core::semantic::UseCase {
                                                name,
                                                intent: String::new(),
                                                description: String::new(),
                                            },
                                        )
                                    }
                                    thinoda_core::semantic::SemanticEntityKind::Boundary => {
                                        thinoda_core::semantic::SemanticEntity::Boundary(
                                            thinoda_core::semantic::Boundary {
                                                kind: thinoda_core::semantic::BoundaryKind::Trust,
                                                name,
                                                description: String::new(),
                                            },
                                        )
                                    }
                                };
                                let entity_id = sheet
                                    .add_semantic_entity(entity)
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                Some(thinoda_core::semantic::SemanticBinding::Entity(entity_id))
                            }
                            SemanticRecordAction::Sequence { from, to, label } => {
                                let relation_id = sheet
                                    .add_semantic_relation(
                                        thinoda_core::semantic::SemanticRelation::Sequence {
                                            from,
                                            to,
                                            label,
                                        },
                                    )
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                Some(thinoda_core::semantic::SemanticBinding::Relation(relation_id))
                            }
                            SemanticRecordAction::Exchange {
                                from_process,
                                to_process,
                                internal,
                                label,
                            } => {
                                let relation_id = sheet
                                    .add_semantic_relation(
                                        thinoda_core::semantic::SemanticRelation::Exchange {
                                            from_process,
                                            to_process,
                                            label,
                                            payload_description: String::new(),
                                            internal,
                                        },
                                    )
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                Some(thinoda_core::semantic::SemanticBinding::Relation(relation_id))
                            }
                            SemanticRecordAction::Link(relation) => {
                                sheet
                                    .add_semantic_relation(relation)
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                            SemanticRecordAction::UpdateRelation { id, relation } => {
                                sheet
                                    .update_semantic_relation(id, relation)
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                            SemanticRecordAction::RemoveRelation(relation_id) => {
                                sheet
                                    .remove_semantic_relation(relation_id)
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                            SemanticRecordAction::UnbindEntity => {
                                sheet
                                    .remove_semantic_binding(id)
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                            SemanticRecordAction::DeleteBoundEntity(entity_id) => {
                                sheet
                                    .remove_semantic_binding(id)
                                    .and_then(|()| sheet.remove_semantic_entity(entity_id))
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                            SemanticRecordAction::RemoveBoundRelation(relation_id) => {
                                sheet
                                    .remove_semantic_binding(id)
                                    .and_then(|()| sheet.remove_semantic_relation(relation_id))
                                    .map_err(thinoda_core::edit::EditError::Invalid)?;
                                None
                            }
                        };
                        if let Some(binding) = binding {
                            sheet
                                .bind_semantic_occurrence(id, binding)
                                .map_err(thinoda_core::edit::EditError::Invalid)
                        } else {
                            Ok(())
                        }
                    })
                    .map_err(|error| error.to_string())
            })();
            if let Err(error) = result {
                self.toasts.error(error);
            }
            return true;
        }
        if let Some((entity_id, entity)) = entity_update {
            let result = self
                .doc_mut()
                .ok_or_else(|| t("Not possible here").to_owned())
                .and_then(|doc| {
                    doc.doc
                        .edit_sheet("Edit semantic properties", |sheet| {
                            let semantic = sheet.semantic.as_mut().ok_or_else(|| {
                                thinoda_core::edit::EditError::Invalid(
                                    "semantic model not found".into(),
                                )
                            })?;
                            let current =
                                semantic.entities.get_mut(&entity_id).ok_or_else(|| {
                                    thinoda_core::edit::EditError::Invalid(format!(
                                        "semantic entity {entity_id} not found"
                                    ))
                                })?;
                            *current = entity;
                            Ok(())
                        })
                        .map_err(|error| error.to_string())
                });
            if let Err(error) = result {
                self.toasts.error(error);
            }
        }
        true
    }

    pub(crate) fn selected_smart_object(&self) -> Option<CanvasObjectId> {
        let doc = self.doc()?;
        let &[id] = doc.view.board_selection.as_slice() else {
            return None;
        };
        (doc.view.selection.is_empty()
            && doc.view.selected_object.is_none()
            && doc.doc.sheet().canvas.object(id)?.smart.is_some())
        .then_some(id)
    }

    pub(crate) fn board_smart_properties(&mut self, ui: &mut Ui) {
        let Some(id) = self.selected_smart_object() else {
            return;
        };
        let Some(doc) = self.doc_mut() else { return };
        let sheet = doc.doc.sheet();
        let Some(original) = sheet
            .canvas
            .object(id)
            .and_then(|object| object.smart.as_ref())
        else {
            return;
        };
        let locked = crate::board_smart_data::is_locked(sheet, id);
        let resolved_def = thinoda_core::smart_view::resolve_smart_view_definition(
            &original.view,
            &sheet.resources,
        )
        .ok()
        .flatten();
        let is_diagram = resolved_def
            .as_ref()
            .is_some_and(|d| d.mark == thinoda_core::smart_view::SmartMarkFamily::Diagram);
        let current_def_id = original.view.definition.clone();
        let active_part_row = if is_diagram && !locked {
            doc.view.active_smart_part(sheet).map(|(_, row)| row)
        } else {
            None
        };
        let original = original.clone();
        let mut edited = original.clone();
        let mut open_switch = false;
        let mut add_root = false;
        let mut part_field_edit: Option<(thinoda_core::data_table::RowId, &'static str, String)> =
            None;
        let mut part_cmd: Option<(thinoda_core::data_table::RowId, u8)> = None;
        let mut err: Option<String> = None;
        let open = ui
            .horizontal(|ui| {
                let edit_clicked = ui
                    .add_enabled(!locked, egui::Button::new(t("Edit data…")))
                    .clicked()
                    && widgets::touch_activation_allowed(ui.ctx());
                if is_diagram
                    && ui
                        .add_enabled(!locked, egui::Button::new(t("Change layout…")))
                        .clicked()
                    && widgets::touch_activation_allowed(ui.ctx())
                {
                    open_switch = true;
                }
                edit_clicked
            })
            .inner;
        if locked {
            widgets::caption(ui, t("Locked"));
        }
        ui.add_enabled_ui(!locked, |ui| smart_object_properties(ui, &mut edited));
        if is_diagram && !locked {
            ui.separator();
            if let Some(row_id) = active_part_row {
                ui.strong(t("Selected item"));
                let table_opt =
                    sheet
                        .data_tables
                        .get(&original.table)
                        .and_then(|record| match record {
                            thinoda_core::data_table::DataTableRecord::Typed(t) => Some(t),
                            thinoda_core::data_table::DataTableRecord::Opaque(_) => None,
                        });
                let read_role = |role: &str| -> String {
                    let Some(table) = table_opt else {
                        return String::new();
                    };
                    let Some(col_id) = original
                        .bindings
                        .get(role)
                        .and_then(|cols| cols.first().copied())
                    else {
                        return String::new();
                    };
                    let Some(c_idx) = table.columns.iter().position(|c| c.id == col_id) else {
                        return String::new();
                    };
                    let Some(row) = table.rows.iter().find(|r| r.id == row_id) else {
                        return String::new();
                    };
                    match &row.cells[c_idx] {
                        thinoda_core::data_table::Cell::Text(s) => s.clone(),
                        _ => String::new(),
                    }
                };
                for (role, label) in [
                    (thinoda_core::smart_diagram::TITLE_ROLE, "Title"),
                    (thinoda_core::smart_diagram::DESCRIPTION_ROLE, "Description"),
                    (thinoda_core::smart_diagram::BADGE_ROLE, "Badge"),
                ] {
                    let cur = read_role(role);
                    let mut val = cur.clone();
                    let resp = widgets::property_field(ui, t(label), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut val).char_limit(256))
                    });
                    if resp.changed() && val != cur {
                        part_field_edit = Some((row_id, role, val));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button(t("+ After")).clicked() {
                        part_cmd = Some((row_id, 1));
                    }
                    if ui.small_button(t("+ Child")).clicked() {
                        part_cmd = Some((row_id, 2));
                    }
                    if ui.small_button(t("Promote")).clicked() {
                        part_cmd = Some((row_id, 3));
                    }
                    if ui.small_button(t("Demote")).clicked() {
                        part_cmd = Some((row_id, 4));
                    }
                    if ui.small_button(t("Delete")).clicked() {
                        part_cmd = Some((row_id, 5));
                    }
                });
            } else if ui.button(t("Add item")).clicked() {
                add_root = true;
            }
        }
        if let Some((row_id, role, val)) = part_field_edit {
            let cell = if val.is_empty() {
                thinoda_core::data_table::Cell::Empty
            } else {
                thinoda_core::data_table::Cell::Text(val)
            };
            if let Err(error) =
                doc.view
                    .smart_diagram_set_part_field(&mut doc.doc, id, row_id, role, cell)
            {
                err = Some(error.to_string());
            }
        }
        if let Some((row_id, cmd)) = part_cmd {
            let new_title = t("New item").to_owned();
            let res = match cmd {
                1 => doc
                    .view
                    .smart_diagram_add_part(
                        &mut doc.doc,
                        id,
                        Some(row_id),
                        thinoda_core::smart_diagram::AddNodePosition::After,
                        &new_title,
                    )
                    .map(|_| ()),
                2 => doc
                    .view
                    .smart_diagram_add_part(
                        &mut doc.doc,
                        id,
                        Some(row_id),
                        thinoda_core::smart_diagram::AddNodePosition::Child,
                        &new_title,
                    )
                    .map(|_| ()),
                3 => doc
                    .view
                    .smart_diagram_promote_part(&mut doc.doc, id, row_id)
                    .map(|_| ()),
                4 => doc
                    .view
                    .smart_diagram_demote_part(&mut doc.doc, id, row_id)
                    .map(|_| ()),
                5 => doc.view.smart_diagram_delete_part(&mut doc.doc, id, row_id),
                _ => Ok(()),
            };
            if let Err(error) = res {
                err = Some(error.to_string());
            }
        }
        if edited != original {
            let result = doc.commit_canvas_drafts().and_then(|()| {
                doc.doc
                    .update_canvas_object("Board properties", id, |object| {
                        if let Some(smart) = &mut object.smart {
                            smart.elements = edited.elements;
                            smart.options = edited.options;
                        }
                    })
                    .map_err(|error| error.to_string())
            });
            if let Err(error) = result {
                err = Some(error);
            }
        }
        if add_root {
            let new_title = t("New item").to_owned();
            if let Err(error) = doc.view.smart_diagram_add_part(
                &mut doc.doc,
                id,
                None,
                thinoda_core::smart_diagram::AddNodePosition::After,
                &new_title,
            ) {
                err = Some(error.to_string());
            }
        }
        if let Some(error) = err {
            self.toasts.error(error);
            return;
        }
        if open_switch {
            crate::board_smart_gallery::open_switch_layout(ui.ctx(), doc, id, &current_def_id);
        }
        if open {
            self.exec(ui.ctx(), Cmd::EditSmartData);
        }
    }

    pub(crate) fn board_object_properties(&mut self, ui: &mut Ui) -> bool {
        let table = self.board_table_properties(ui);
        if self.board_container_properties(ui) {
            return true;
        }
        let Some(doc) = self.doc() else { return table };
        if doc.view.board_selection.is_empty() {
            return table;
        }
        if doc.view.board_selection.len() != 1 || !doc.view.selection.is_empty() {
            let shapes = self.board_shape_style_properties(ui);
            if shapes {
                self.board_label_style_properties(ui);
            }
            if !shapes && !table {
                widgets::caption(ui, t("Select one board object to edit its properties."));
            }
            return true;
        }
        let id = doc.view.board_selection[0];
        let Some(original) = doc.doc.sheet().canvas.object(id).cloned() else {
            return true;
        };
        let sheet = doc.doc.sheet();
        let locked = sheet
            .expand_board_selection(&[BoardMember::Object(id)])
            .map_or(true, |members| {
                members
                    .iter()
                    .any(|member| sheet.is_board_member_locked(*member))
            });
        let inspector_owner = (
            doc.doc.instance_id(),
            doc.doc.active_index(),
            doc.doc.state_id(),
            id,
        );
        let gesture_active = doc.view.has_active_canvas_gesture();
        let mut edited = original.clone();
        let mut clear_waypoints = false;
        let mut open_link = None;
        let mut label_error = None;
        let mut edit_extra_label = None;
        let mut removed_extra_label = None;
        let page_titles: Vec<(String, String)> = doc
            .doc
            .workbook()
            .sheets
            .iter()
            .filter_map(|sheet| {
                let page = sheet.drawio.as_ref()?.diagram_id.clone()?;
                Some((page, sheet.title.clone()))
            })
            .collect();
        ui.label(
            egui::RichText::new(t(match &original.kind {
                CanvasObjectKind::Shape { shape, .. } => shape_name(*shape),
                CanvasObjectKind::Connector(_) => "Connector",
                CanvasObjectKind::Ink(_) => "Ink stroke",
            }))
            .strong(),
        );
        if locked {
            widgets::caption(ui, t("Locked"));
        }
        ui.add_enabled_ui(!locked, |ui| {
            widgets::property_field(ui, t("Description"), |ui| {
                ui.add(egui::TextEdit::multiline(&mut edited.alt_text).desired_rows(2))
            });
            widgets::property_field(ui, t("Opacity"), |ui| {
                ui.add(egui::Slider::new(&mut edited.style.opacity, 0.0..=1.0))
            });
            match &mut edited.kind {
                CanvasObjectKind::Shape { shape, .. } => {
                    let previous_shape = *shape;
                    let selected = edited.stencil.as_ref().map_or_else(
                        || t(shape_name(previous_shape)).to_owned(),
                        |stencil| {
                            stencil.resolve().map_or_else(
                                || stencil.definition.clone(),
                                |(_, definition)| {
                                    crate::stencils::builtin_title(&definition.title)
                                },
                            )
                        },
                    );
                    let had_stencil = edited.stencil.is_some();
                    let mut picked = false;
                    widgets::property_field(ui, t("Shape"), |ui| {
                        egui::ComboBox::from_id_salt(("board_object_shape", id))
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                for kind in ShapeKind::ALL {
                                    let current = !had_stencil && *shape == kind;
                                    if ui
                                        .selectable_label(current, t(shape_name(kind)))
                                        .clicked()
                                    {
                                        *shape = kind;
                                        picked = true;
                                    }
                                }
                            })
                            .response
                    });
                    if *shape != previous_shape || picked && had_stencil {
                        edited.rounding = None;
                        edited.rectangle_sides = None;
                        edited.double_ellipse_margin = None;
                        // Choosing a built-in shape replaces the parametric stencil.
                        edited.stencil = None;
                    }
                    let stencil = edited.stencil.is_some();
                    if let Some(rounding) = &mut edited.rounding {
                        let standard = rounding.is_standard();
                        if standard {
                            let mut relative = rounding.mode == ShapeRoundingMode::Relative;
                            let shortest = edited.rect.size.x.min(edited.rect.size.y);
                            if ui
                                .add_enabled(
                                    shortest > 0.0,
                                    egui::Checkbox::new(&mut relative, t("Relative corner radius")),
                                )
                                .changed()
                            {
                                let radius = rounding.radius_for_rect(edited.rect);
                                rounding.mode = if relative {
                                    ShapeRoundingMode::Relative
                                } else {
                                    ShapeRoundingMode::AbsoluteArc
                                };
                                rounding.radius = if relative {
                                    (radius / shortest * 100.0).min(MAX_BOARD_COORDINATE)
                                } else {
                                    (radius * 2.0).min(MAX_BOARD_COORDINATE)
                                };
                            }
                        }
                        let relative = rounding.mode == ShapeRoundingMode::Relative;
                        let absolute = rounding.mode == ShapeRoundingMode::AbsoluteArc;
                        let mut radius = if absolute {
                            rounding.radius / 2.0
                        } else {
                            rounding.radius
                        };
                        let response = widgets::property_field(ui, t("Corner radius"), |ui| {
                            let limit = if absolute {
                                MAX_BOARD_COORDINATE / 2.0
                            } else {
                                MAX_BOARD_COORDINATE
                            };
                            let field = egui::DragValue::new(&mut radius)
                                .range(0.0..=limit)
                                .speed(if standard { 0.5 } else { 1.0 });
                            let field = if standard {
                                let field = field.max_decimals(2);
                                if relative { field.suffix("%") } else { field }
                            } else {
                                field.fixed_decimals(0)
                            };
                            ui.add(field)
                        });
                        if response.changed() {
                            rounding.radius = if absolute {
                                radius * 2.0
                            } else if standard {
                                radius
                            } else {
                                radius.round()
                            };
                        }
                        if standard {
                            ui.checkbox(
                                &mut rounding.rounded_perimeter,
                                t("Connect at rounded corners"),
                            );
                        }
                    }
                    if !stencil && *shape == ShapeKind::Rectangle && edited.rounding.is_none() {
                        let mut sides = edited.rectangle_sides.unwrap_or_default();
                        ui.label(t("Outline sides"));
                        let changed = ui
                            .horizontal_wrapped(|ui| {
                                let mut changed = false;
                                changed |= ui.checkbox(&mut sides.top, t("Top outline")).changed();
                                changed |=
                                    ui.checkbox(&mut sides.right, t("Right outline")).changed();
                                changed |= ui
                                    .checkbox(&mut sides.bottom, t("Bottom outline"))
                                    .changed();
                                changed |=
                                    ui.checkbox(&mut sides.left, t("Left outline")).changed();
                                changed
                            })
                            .inner;
                        if changed {
                            edited.rectangle_sides = Some(sides);
                        }
                        widgets::caption(ui, t("Sides rotate with the shape."));
                    }
                    if !stencil && *shape == ShapeKind::DoubleEllipse {
                        let mut automatic = edited.double_ellipse_margin.is_none();
                        if ui
                            .checkbox(&mut automatic, t("Automatic inner inset"))
                            .changed()
                        {
                            edited.double_ellipse_margin = (!automatic).then(|| {
                                thinoda_core::board::double_ellipse_inset(
                                    edited.rect,
                                    edited.style.effective_shape_stroke_width(),
                                    None,
                                )
                            });
                        }
                        if let Some(inset) = &mut edited.double_ellipse_margin {
                            widgets::property_field(ui, t("Inner outline inset"), |ui| {
                                ui.add(
                                    egui::DragValue::new(inset)
                                        .range(0.0..=MAX_BOARD_COORDINATE)
                                        .speed(0.5),
                                )
                            });
                        }
                    }
                    optional_color(ui, "Fill", &mut edited.style.fill, Color::WHITE);
                    optional_color(ui, "Stroke", &mut edited.style.stroke, Color::BLACK);
                    width_field(ui, &mut edited.style.stroke_width);
                }
                CanvasObjectKind::Connector(connector) => {
                    if connector.sankey.is_some() {
                        widgets::caption(ui,t("Sankey ribbons use automatic ports and routing; waypoints and arrow markers are unavailable."));
                    }
                    ui.add_enabled_ui(connector.sankey.is_none(), |ui| {
                    widgets::property_field(ui, t("Connector route"), |ui| {
                        egui::ComboBox::from_id_salt(("board_connector_route", id))
                            .selected_text(t(route_name(connector.route)))
                            .show_ui(ui, |ui| {
                                for route in ConnectorRoute::ALL {
                                    ui.selectable_value(
                                        &mut connector.route,
                                        route,
                                        t(route_name(route)),
                                    );
                                }
                            })
                            .response
                    });
                    if connector.route == ConnectorRoute::EntityRelation
                        && !connector.waypoints.is_empty()
                    {
                        widgets::caption(ui, t("Entity relation routes ignore waypoints; they are kept for other routes."));
                    } else if connector.route.uses_waypoint_hint() && connector.waypoints.len() > 1 {
                        widgets::caption(ui, t("This route uses only the first waypoint as its routing hint; later waypoints are kept but ignored."));
                    }
                    line_jump_fields(ui, id, connector.route, &mut connector.line_jumps);
                    edge_shape_fields(ui, id, connector.line_jumps.is_some(), &mut connector.edge_shape);
                    clear_waypoints = ui
                        .push_id(("clear-connector-waypoints", inspector_owner), |ui| {
                            ui.add_enabled(
                                !gesture_active && !connector.waypoints.is_empty(),
                                egui::Button::new(t("Clear connector waypoints")),
                            )
                            .clicked()
                        })
                        .inner;
                    let mut arrow_start = connector.arrow_start;
                    if ui.checkbox(&mut arrow_start, t("Arrow at start")).changed() {
                        connector.set_arrow_start(arrow_start);
                    }
                    marker_field(
                        ui,
                        "Start arrow style",
                        id,
                        arrow_start,
                        &mut connector.start_marker,
                        &mut connector.start_marker_size,
                        &mut connector.start_marker_unfilled,
                    );
                    marker_size_field(
                        ui,
                        "Start arrow size",
                        arrow_start && connector.start_marker.is_some(),
                        &mut connector.start_marker_size,
                    );
                    marker_fill_field(
                        ui,
                        "Fill start arrow",
                        arrow_start,
                        connector.start_marker,
                        &mut connector.start_marker_unfilled,
                    );
                    let mut arrow_end = connector.arrow_end;
                    if ui.checkbox(&mut arrow_end, t("Arrow at end")).changed() {
                        connector.set_arrow_end(arrow_end);
                    }
                    marker_field(
                        ui,
                        "End arrow style",
                        id,
                        arrow_end,
                        &mut connector.end_marker,
                        &mut connector.end_marker_size,
                        &mut connector.end_marker_unfilled,
                    );
                    marker_size_field(
                        ui,
                        "End arrow size",
                        arrow_end && connector.end_marker.is_some(),
                        &mut connector.end_marker_size,
                    );
                    marker_fill_field(
                        ui,
                        "Fill end arrow",
                        arrow_end,
                        connector.end_marker,
                        &mut connector.end_marker_unfilled,
                    );
                    });
                    optional_color(ui, "Stroke", &mut connector.color, Color::BLACK);
                    if connector.sankey.is_none() {width_field(ui, &mut connector.width);}
                    (label_error, edit_extra_label, removed_extra_label) =
                        connector_label_fields(ui, id, connector);
                }
                CanvasObjectKind::Ink(ink) => {
                    color_field(ui, "Stroke", &mut ink.color);
                    width_field(ui, &mut ink.width);
                }
            }
            let definition = edited
                .stencil
                .as_ref()
                .and_then(|stencil| stencil.resolve())
                .map(|(_, definition)| definition.parameters.clone());
            if let (Some(stencil), Some(parameters)) = (edited.stencil.as_mut(), definition)
                && !parameters.is_empty()
            {
                ui.separator();
                ui.strong(t("Stencil parameters"));
                for (name, parameter) in &parameters {
                    let mut value = parameter.clamp(
                        stencil
                            .parameters
                            .get(name)
                            .copied()
                            .unwrap_or(parameter.default),
                    );
                    let label = if parameter.label.is_empty() {
                        name.as_str()
                    } else {
                        parameter.label.as_str()
                    };
                    let label = if stencil.is_installed_builtin() {
                        crate::stencils::builtin_title(label)
                    } else {
                        label.to_owned()
                    };
                    let changed = match parameter.kind {
                        thinoda_core::stencil::ParameterKind::Number => {
                            widgets::property_field(ui, &label, |ui| {
                                let mut drag = egui::DragValue::new(&mut value).speed(0.1);
                                if let Some(unit) = &parameter.unit {
                                    drag = drag.suffix(unit);
                                }
                                ui.add(drag)
                            })
                            .changed()
                        }
                        thinoda_core::stencil::ParameterKind::Choice => {
                            let mut selected = value as usize;
                            let selected_text = parameter
                                .options
                                .get(selected)
                                .map_or("", String::as_str);
                            widgets::property_field(ui, &label, |ui| {
                                egui::ComboBox::from_id_salt(("stencil_parameter", id, name))
                                    .selected_text(selected_text)
                                    .show_ui(ui, |ui| {
                                        for (index, option) in
                                            parameter.options.iter().enumerate()
                                        {
                                            ui.selectable_value(&mut selected, index, option);
                                        }
                                    })
                                    .response
                            });
                            let changed = selected != value as usize;
                            value = selected as f64;
                            changed
                        }
                        thinoda_core::stencil::ParameterKind::Toggle => {
                            let mut enabled = value != 0.0;
                            let changed = ui.checkbox(&mut enabled, &label).changed();
                            value = if enabled { 1.0 } else { 0.0 };
                            changed
                        }
                    };
                    let reset = stencil.parameters.contains_key(name)
                        && ui
                            .small_button(t("Reset"))
                            .on_hover_text(t("Reset to the stencil default"))
                            .clicked();
                    if changed || reset {
                        if reset {
                            stencil.parameters.remove(name);
                        } else {
                            let value = parameter.clamp(value);
                            if value == parameter.default {
                                stencil.parameters.remove(name);
                            } else {
                                stencil.parameters.insert(name.clone(), value);
                            }
                        }
                    }
                }
            }
            if !matches!(edited.kind, CanvasObjectKind::Ink(_)) {
                open_link = object_data_fields(ui, id, &mut edited, &page_titles);
            }
        });
        if let Some(link) = open_link {
            self.open_link(&link);
        }
        if let Some(error) = label_error {
            self.toasts.error(error);
        }
        let labels_changed = matches!(
            (&original.kind, &edited.kind),
            (CanvasObjectKind::Connector(before), CanvasObjectKind::Connector(after))
                if before.extra_labels != after.extra_labels
        );
        let mut properties_applied = true;
        if edited != original || clear_waypoints {
            let result = (|| {
                let doc = self
                    .doc_mut()
                    .ok_or_else(|| t("Not possible here").to_owned())?;
                let mut merge_extra_label = None;
                if labels_changed
                    && doc.view.has_board_label_changes()
                    && let Some(target) = doc.view.editing_board_label_target()
                    && target.object == id
                    && let Some(index) = target.extra_label
                    && removed_extra_label != Some(index)
                {
                    let new_index = index
                        - usize::from(removed_extra_label.is_some_and(|removed| removed < index));
                    let (CanvasObjectKind::Connector(before), CanvasObjectKind::Connector(after)) =
                        (&original.kind, &edited.kind)
                    else {
                        return Err(t("Not possible here").to_owned());
                    };
                    let before = before
                        .extra_labels
                        .get(index)
                        .ok_or_else(|| t("Not possible here").to_owned())?;
                    let after = after
                        .extra_labels
                        .get(new_index)
                        .ok_or_else(|| t("Not possible here").to_owned())?;
                    if before.text != after.text || before.rich_text != after.rich_text {
                        return Err(t(
                            "Finish editing the connector label before changing its text.",
                        )
                        .to_owned());
                    }
                    merge_extra_label = Some((index, new_index));
                }
                doc.commit_canvas_drafts()?;
                if let Some((old_index, new_index)) = merge_extra_label {
                    let committed = doc
                        .doc
                        .sheet()
                        .canvas
                        .object(id)
                        .and_then(|object| match &object.kind {
                            CanvasObjectKind::Connector(connector) => {
                                connector.extra_labels.get(old_index)
                            }
                            _ => None,
                        })
                        .ok_or_else(|| t("Not possible here").to_owned())?;
                    let CanvasObjectKind::Connector(connector) = &mut edited.kind else {
                        return Err(t("Not possible here").to_owned());
                    };
                    let label = connector
                        .extra_labels
                        .get_mut(new_index)
                        .ok_or_else(|| t("Not possible here").to_owned())?;
                    label.text.clone_from(&committed.text);
                    label.rich_text.clone_from(&committed.rich_text);
                }
                doc.doc
                    .update_canvas_object("Board properties", id, |current| {
                        current.alt_text = edited.alt_text;
                        current.style = edited.style;
                        current.rounding = edited.rounding;
                        current.rectangle_sides = edited.rectangle_sides;
                        current.double_ellipse_margin = edited.double_ellipse_margin;
                        current.stencil = edited.stencil;
                        current.data = edited.data;
                        match (&mut current.kind, edited.kind) {
                            (
                                CanvasObjectKind::Shape { shape, .. },
                                CanvasObjectKind::Shape { shape: value, .. },
                            ) => *shape = value,
                            (
                                CanvasObjectKind::Connector(current),
                                CanvasObjectKind::Connector(value),
                            ) => {
                                current.route = value.route;
                                current.arrow_start = value.arrow_start;
                                current.arrow_end = value.arrow_end;
                                current.start_marker = value.start_marker;
                                current.end_marker = value.end_marker;
                                current.start_marker_size = value.start_marker_size;
                                current.end_marker_size = value.end_marker_size;
                                current.start_marker_unfilled = value.start_marker_unfilled;
                                current.end_marker_unfilled = value.end_marker_unfilled;
                                current.line_jumps = value.line_jumps;
                                current.edge_shape = value.edge_shape;
                                current.label_placement = value.label_placement;
                                if labels_changed {
                                    current.extra_labels = value.extra_labels;
                                }
                                current.color = value.color;
                                current.width = value.width;
                                if clear_waypoints {
                                    current.waypoints = Default::default();
                                }
                            }
                            (CanvasObjectKind::Ink(current), CanvasObjectKind::Ink(value)) => {
                                current.color = value.color;
                                current.width = value.width;
                            }
                            _ => {}
                        }
                    })
                    .map_err(|error| error.to_string())
            })();
            if let Err(error) = result {
                properties_applied = false;
                self.toasts.error(error);
            }
        }
        if properties_applied && let Some(index) = edit_extra_label {
            let result = (|| {
                let doc = self
                    .doc_mut()
                    .ok_or_else(|| t("Not possible here").to_owned())?;
                doc.commit_canvas_drafts()?;
                if doc.view.begin_board_extra_label(&doc.doc, id, index) {
                    Ok(())
                } else {
                    Err(t("Not possible here").to_owned())
                }
            })();
            if let Err(error) = result {
                self.toasts.error(error);
            }
        }
        if self.board_shape_style_properties(ui) {
            self.board_label_style_properties(ui);
        }
        self.board_structure_properties(ui);
        true
    }

    pub(crate) fn board_card_properties(&mut self, ui: &mut Ui) {
        self.board_card_properties_inner(ui, true);
    }

    pub(crate) fn board_card_geometry_properties(&mut self, ui: &mut Ui) {
        self.board_card_properties_inner(ui, false);
    }

    fn board_card_properties_inner(&mut self, ui: &mut Ui, fill: bool) {
        let Some(doc) = self.doc() else { return };
        if doc.view.selection.len() != 1 || !doc.view.board_selection.is_empty() {
            return;
        }
        let id = doc.view.selection[0];
        let Some(card) = doc.doc.sheet().topic(id).and_then(|topic| topic.card) else {
            return;
        };
        let sheet = doc.doc.sheet();
        let locked = sheet
            .expand_board_selection(&[BoardMember::Card(id)])
            .map_or(true, |members| {
                members
                    .iter()
                    .any(|member| sheet.is_board_member_locked(*member))
            });
        let mut edited = card;
        widgets::section(ui, t("Card"), true, |ui| {
            if locked {
                widgets::caption(ui, t("Locked"));
            }
            ui.add_enabled_ui(!locked, |ui| {
                if fill { optional_color(ui, "Fill", &mut edited.color, Color::WHITE); }
                for (label, value) in [
                    ("Width", &mut edited.size.x),
                    ("Height", &mut edited.size.y),
                ] {
                    widgets::property_field(ui, t(label), |ui| {
                        ui.add(
                            egui::DragValue::new(value).range(MIN_CARD_SIZE..=MAX_BOARD_COORDINATE),
                        )
                    });
                }
                let weighted=sheet.canvas.objects.iter().any(|o|
                    matches!(&o.kind,CanvasObjectKind::Connector(c) if c.sankey.is_some() && [c.from,c.to].contains(&thinoda_core::board::Endpoint::Topic(id))));
                if weighted {widgets::caption(ui,t("Remove Sankey links before rotating this node."));}
                ui.add_enabled_ui(!weighted,|ui| widgets::property_field(ui, t("Rotation"), |ui| {
                    ui.add(egui::DragValue::new(&mut edited.rotation).range(0.0..=359.9))
                }));
            });
        });
        if edited != card {
            let result = (|| {
                let doc = self
                    .doc_mut()
                    .ok_or_else(|| t("Not possible here").to_owned())?;
                doc.commit_canvas_drafts()?;
                doc.doc
                    .edit_sheet("Card properties", |sheet| {
                        sheet
                            .set_topic_card(id, Some(edited))
                            .map_err(thinoda_core::EditError::Invalid)
                    })
                    .map_err(|error| error.to_string())
            })();
            if let Err(error) = result {
                self.toasts.error(error);
            }
        }
    }
}

fn board_tool_button(
    ui: &mut Ui,
    icon: CommandIcon,
    label: &'static str,
    selected: bool,
    collapsed: bool,
    row_height: f32,
) -> (egui::Response, bool) {
    let detail = if collapsed {
        Detail::CompactIcon
    } else {
        Detail::CompactLabeled
    };
    let width = ui
        .available_width()
        .min(if collapsed { 34.0 } else { 200.0 });
    ribbon::command_button_with_size(
        ui,
        icon,
        t(label),
        detail,
        selected,
        None,
        vec2(width, row_height),
    )
}

fn board_tool_popup(
    ui: &mut Ui,
    icon: CommandIcon,
    label: &'static str,
    collapsed: bool,
    selected: bool,
    row_height: f32,
    content: impl FnOnce(&mut Ui),
) -> egui::Response {
    let (response, activated) = board_tool_button(ui, icon, label, selected, collapsed, row_height);
    let popup = egui::Popup::menu(&response)
        .accessible_name(t(label))
        .open_memory(None)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let id = popup.get_id();
    if activated {
        if popup.is_open() {
            egui::Popup::close_id(ui.ctx(), id);
        } else {
            egui::Popup::open_id(ui.ctx(), id);
        }
    }
    let escape = popup.is_open() && ui.input(|input| input.key_pressed(egui::Key::Escape));
    popup.show(content);
    if escape {
        egui::Popup::close_id(ui.ctx(), id);
        ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        });
        response.request_focus();
    }
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(open);
    });
    response
}

fn connector_context_controls(
    ui: &mut Ui,
    canvas: Rect,
    collapsed: bool,
    row_height: f32,
    context: &ConnectorContext,
) -> (Option<ConnectorChange>, Vec<egui::Id>) {
    let properties = context.properties;
    if properties.semantic {
        widgets::caption(
            ui,
            t(
                "Sankey ribbons use automatic ports and routing; waypoints and arrow markers are unavailable.",
            ),
        );
        return (None, Vec::new());
    }
    let mut change = None;
    let mut popups = Vec::with_capacity(3);
    let route = board_tool_popup(
        ui,
        icons::BRANCH.into(),
        "Connector route",
        collapsed,
        false,
        row_height,
        |ui| {
            ui.set_width((canvas.width() - 24.0).clamp(1.0, 170.0));
            reserve_popup_scrollbar_space(ui);
            let max_height = (canvas.height() - 32.0).clamp(1.0, 180.0);
            egui::ScrollArea::vertical()
                .id_salt("connector_route_choices")
                .min_scrolled_height(0.0)
                .max_height(max_height)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for route in ConnectorRoute::ALL {
                            if connector_route_tile(ui, route, properties.route)
                                && (properties.mixed_route || route != properties.route)
                            {
                                change = Some(ConnectorChange::Route(route));
                            }
                        }
                    });
                    if ui
                        .add_enabled(
                            properties.has_waypoints,
                            egui::Button::new(t("Clear connector waypoints")),
                        )
                        .clicked()
                    {
                        change = Some(ConnectorChange::ClearWaypoints);
                    }
                    crate::ui::reveal_changed_focus(ui);
                });
        },
    );
    popups.push(egui::Popup::menu(&route).get_id());
    if board_tool_button(
        ui,
        icons::ARROW_LEFT.into(),
        "Arrow at start",
        properties.arrow_start,
        collapsed,
        row_height,
    )
    .1
    {
        change = Some(ConnectorChange::ArrowStart(!properties.arrow_start));
    }
    if board_tool_button(
        ui,
        icons::ARROW_RIGHT.into(),
        "Arrow at end",
        properties.arrow_end,
        collapsed,
        row_height,
    )
    .1
    {
        change = Some(ConnectorChange::ArrowEnd(!properties.arrow_end));
    }
    let (color, picked) = color_popup(
        ui,
        canvas,
        collapsed,
        row_height,
        CONNECTOR_COLOR,
        &context.target,
        properties.color,
        properties.effective_color,
        Some(properties.effective_color),
    );
    popups.push(color);
    if let Some(color) = picked {
        change = Some(ConnectorChange::Color(color));
    }
    let (width, picked) = width_popup(
        ui,
        canvas,
        collapsed,
        row_height,
        CONNECTOR_WIDTH,
        &context.target,
        properties.width,
    );
    popups.push(width);
    if let Some(width) = picked {
        change = Some(ConnectorChange::Width(width));
    }
    (change, popups)
}

fn shape_context_controls(
    ui: &mut Ui,
    canvas: Rect,
    collapsed: bool,
    row_height: f32,
    context: &ShapeContext,
) -> (Option<ShapeChange>, Vec<egui::Id>) {
    let properties = context.properties;
    let mut change = None;
    let mut popups = Vec::with_capacity(5);
    let shape = board_tool_popup(
        ui,
        icons::BOARD_SHAPES.into(),
        "Change shape",
        collapsed,
        false,
        row_height,
        |ui| {
            if let Some(shape) = shape_library(ui, canvas, Some(properties.shape), t)
                && (properties.mixed_shape || shape != properties.shape)
            {
                change = Some(ShapeChange::Shape(shape));
            }
        },
    );
    popups.push(egui::Popup::menu(&shape).get_id());
    let (fill, picked) = color_popup(
        ui,
        canvas,
        collapsed,
        row_height,
        SHAPE_FILL,
        &context.target,
        properties.fill,
        properties.fill.unwrap_or(Color::WHITE),
        properties.fill,
    );
    popups.push(fill);
    if let Some(color) = picked {
        change = Some(ShapeChange::Fill(color));
    }
    let (outline, picked) = color_popup(
        ui,
        canvas,
        collapsed,
        row_height,
        SHAPE_OUTLINE,
        &context.target,
        properties.stroke,
        properties.stroke.unwrap_or(properties.auto_stroke),
        properties.visible_stroke(),
    );
    popups.push(outline);
    if let Some(color) = picked {
        change = Some(ShapeChange::Stroke(color));
    }
    let (width, picked) = width_popup(
        ui,
        canvas,
        collapsed,
        row_height,
        SHAPE_OUTLINE_WIDTH,
        &context.target,
        properties.stroke_width,
    );
    popups.push(width);
    if let Some(width) = picked {
        change = Some(ShapeChange::StrokeWidth(width));
    }
    (change, popups)
}

/// "Edit label" and "More formatting options" shortcuts shared by shapes and connectors.
fn context_action_controls(
    ui: &mut Ui,
    collapsed: bool,
    row_height: f32,
    enabled: bool,
    format_panel_open: bool,
) -> Option<ContextAction> {
    let mut action = None;
    ui.add_enabled_ui(enabled, |ui| {
        if board_tool_button(
            ui,
            icons::EDIT.into(),
            "Edit label",
            false,
            collapsed,
            row_height,
        )
        .1
        {
            action = Some(ContextAction::EditLabel);
        }
    });
    if board_tool_button(
        ui,
        icons::TUNE.into(),
        "More formatting options",
        format_panel_open,
        collapsed,
        row_height,
    )
    .1
    {
        action = Some(ContextAction::FormatPanel);
    }
    action
}

/// Board-toolbar color menu: a "none" choice, swatches and a custom picker.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_color_popup(
    ui: &mut Ui,
    canvas: Rect,
    target: &(impl std::hash::Hash + std::fmt::Debug),
    current: Option<Color>,
    picker_start: Color,
) -> (egui::Id, Option<Option<Color>>) {
    let height = ui.spacing().interact_size.y;
    color_popup(
        ui,
        canvas,
        true,
        height,
        ColorControl {
            key: "object-text-color",
            icon: "A",
            label: "Text Color",
            none: "Auto",
        },
        target,
        current,
        picker_start,
        current,
    )
}

#[allow(clippy::too_many_arguments)]
fn color_popup(
    ui: &mut Ui,
    canvas: Rect,
    collapsed: bool,
    row_height: f32,
    control: ColorControl,
    target: &(impl std::hash::Hash + std::fmt::Debug),
    current: Option<Color>,
    picker_start: Color,
    swatch: Option<Color>,
) -> (egui::Id, Option<Option<Color>>) {
    let mut change = None;
    let response = board_tool_popup(
        ui,
        control.icon.into(),
        control.label,
        collapsed,
        false,
        row_height,
        |ui| {
            ui.set_width((canvas.width() - 24.0).clamp(1.0, 275.0));
            reserve_popup_scrollbar_space(ui);
            crate::ui::scroll_menu(ui, |ui| {
                let none = ui
                    .selectable_label(current.is_none(), t(control.none))
                    .accessible_name(format!("{} · {}", t(control.label), t(control.none)));
                if none.clicked() && widgets::touch_activation_allowed(ui.ctx()) {
                    change = Some(None);
                }
                let selected = current.map(|color| Color32::from_rgb(color.r, color.g, color.b));
                if let Some(color) = widgets::color_swatches(ui, &crate::ui::SWATCHES, selected) {
                    let [r, g, b, _] = color.to_srgba_unmultiplied();
                    let alpha = current.map_or(255, |color| color.a);
                    let color = Some(Color::rgba(r, g, b, alpha));
                    if color != current {
                        change = Some(color);
                    }
                }
                let custom = ui.collapsing(t("Custom color"), |ui| {
                    ui.spacing_mut().slider_width = ui.available_width().min(260.0);
                    if let Some(color) = custom_color_picker(ui, control.key, target, picker_start)
                        && Some(color) != current
                    {
                        change = Some(Some(color));
                    }
                });
                if custom.header_response.clicked() && custom.body_response.is_some() {
                    custom.header_response.scroll_to_me(Some(egui::Align::Min));
                }
            });
        },
    );
    let rect = Rect::from_min_size(
        response.rect.left_bottom() + vec2(8.0, -6.0),
        vec2(16.0, 3.0),
    );
    let border = thinoda_ui::Palette::of_ui(ui).border;
    if let Some(color) = swatch {
        ui.painter()
            .rect_filled(rect, 1, crate::ui::from_color(color));
    } else {
        // A diagonal slash marks "no color", as in common design tools.
        ui.painter().line_segment(
            [rect.left_bottom(), rect.right_top()],
            egui::Stroke::new(1.0, border),
        );
    }
    ui.painter().rect_stroke(
        rect,
        1,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    (egui::Popup::menu(&response).get_id(), change)
}

/// Board-toolbar width menu: presets plus an exact field committed on Enter or focus loss.
fn width_popup(
    ui: &mut Ui,
    canvas: Rect,
    collapsed: bool,
    row_height: f32,
    control: WidthControl,
    target: &ConnectorTarget,
    current: f32,
) -> (egui::Id, Option<f32>) {
    let mut change = None;
    let response = board_tool_popup(
        ui,
        icons::STROKE_WIDTH.into(),
        control.label,
        collapsed,
        false,
        row_height,
        |ui| {
            ui.set_width((canvas.width() - 24.0).clamp(1.0, 206.0));
            reserve_popup_scrollbar_space(ui);
            let max_height = (canvas.height() - 32.0).clamp(1.0, 180.0);
            egui::ScrollArea::vertical()
                .id_salt((control.key, "width_choices"))
                .min_scrolled_height(0.0)
                .max_height(max_height)
                .show(ui, |ui| {
                    let mut width = current;
                    width_presets(ui, &mut width, control.label);
                    let preset_changed = width != current;
                    if preset_changed {
                        change = Some(width);
                    }
                    let id = ui.make_persistent_id((control.key, "width_text_draft"));
                    let frame = ui.ctx().cumulative_frame_nr();
                    let allowed = widgets::touch_activation_allowed(ui.ctx());
                    let owner = egui::Id::unique((control.key, "width", target));
                    let pending = ui.data(|data| data.get_temp::<WidthDraft>(id));
                    let pending = pending.filter(|draft| {
                        allowed && draft.owner == owner && frame <= draft.frame.saturating_add(1)
                    });
                    if !preset_changed && let Some(draft) = pending {
                        width = draft.value;
                    }
                    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
                    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                    let (response, commit) = crate::ui::touch_numeric_value(
                        ui,
                        &mut width,
                        control.salt,
                        Some(owner),
                        |ui, value| {
                            ui.add(
                                egui::DragValue::new(value)
                                    .range(
                                        thinoda_core::board::MIN_STROKE_WIDTH
                                            ..=thinoda_core::board::MAX_STROKE_WIDTH,
                                    )
                                    .speed(0.5),
                            )
                            .accessible_name(t(control.label))
                        },
                    );
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if response.lost_focus() && ui.is_enabled() {
                        ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                            input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                        });
                    }
                    let editing = response.has_focus() && ui.ctx().text_edit_focused();
                    if preset_changed || escape || !allowed {
                        ui.data_mut(|data| data.remove::<WidthDraft>(id));
                    } else if editing && !enter {
                        if commit || pending.is_some() {
                            ui.data_mut(|data| {
                                data.insert_temp(
                                    id,
                                    WidthDraft {
                                        owner,
                                        value: width,
                                        frame,
                                    },
                                );
                            });
                        }
                    } else {
                        ui.data_mut(|data| data.remove::<WidthDraft>(id));
                        if (commit || pending.is_some() && (enter || response.lost_focus()))
                            && width != current
                            && width.is_finite()
                        {
                            change = Some(width);
                        }
                    }
                    crate::ui::reveal_changed_focus(ui);
                });
        },
    );
    (egui::Popup::menu(&response).get_id(), change)
}

fn connector_route_tile(ui: &mut Ui, route: ConnectorRoute, current: ConnectorRoute) -> bool {
    let selected = route == current;
    let label = t(route_name(route));
    let response = ui.add_sized(vec2(46.0, 36.0), egui::Button::new("").selected(selected));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(response.rect) {
        let rect = response.rect.shrink(8.0);
        let start = egui::pos2(rect.left(), rect.bottom());
        let end = egui::pos2(rect.right(), rect.top());
        let center = rect.center();
        // draw.io edge styles show their two terminals, and the movable
        // routing hint where the style honours one.
        let terminal = |center: egui::Pos2| egui::Rect::from_center_size(center, vec2(8.0, 6.0));
        let mut terminals: Vec<egui::Rect> = Vec::new();
        let mut hint = None;
        let points = match route {
            ConnectorRoute::Straight => vec![start, end],
            ConnectorRoute::Elbow => vec![
                start,
                egui::pos2(rect.center().x, start.y),
                egui::pos2(rect.center().x, end.y),
                end,
            ],
            ConnectorRoute::Curve => (0..=16)
                .map(|step| {
                    let t = step as f32 / 16.0;
                    let x = egui::lerp(start.x..=end.x, t);
                    let smooth = t * t * (3.0 - 2.0 * t);
                    egui::pos2(x, egui::lerp(start.y..=end.y, smooth))
                })
                .collect(),
            ConnectorRoute::ElbowHorizontal | ConnectorRoute::SideToSide => {
                let a = terminal(egui::pos2(rect.left() + 4.0, rect.bottom() - 3.0));
                let b = terminal(egui::pos2(rect.right() - 4.0, rect.top() + 3.0));
                terminals.extend([a, b]);
                if route == ConnectorRoute::ElbowHorizontal {
                    hint = Some(center);
                }
                vec![
                    a.right_center(),
                    egui::pos2(center.x, a.center().y),
                    egui::pos2(center.x, b.center().y),
                    b.left_center(),
                ]
            }
            ConnectorRoute::ElbowVertical | ConnectorRoute::TopToBottom => {
                let a = terminal(egui::pos2(rect.left() + 4.0, rect.top() + 3.0));
                let b = terminal(egui::pos2(rect.right() - 4.0, rect.bottom() - 3.0));
                terminals.extend([a, b]);
                if route == ConnectorRoute::ElbowVertical {
                    hint = Some(center);
                }
                vec![
                    a.center_bottom(),
                    egui::pos2(a.center().x, center.y),
                    egui::pos2(b.center().x, center.y),
                    b.center_top(),
                ]
            }
            ConnectorRoute::EntityRelation => {
                let a = terminal(egui::pos2(rect.left() + 4.0, rect.top() + 3.0));
                let b = terminal(egui::pos2(rect.left() + 4.0, rect.bottom() - 3.0));
                terminals.extend([a, b]);
                let x = rect.right() - 6.0;
                vec![
                    a.right_center(),
                    egui::pos2(x, a.center().y),
                    egui::pos2(x, b.center().y),
                    b.right_center(),
                ]
            }
            ConnectorRoute::Segment => {
                let a = terminal(egui::pos2(rect.left() + 4.0, rect.bottom() - 3.0));
                let b = terminal(egui::pos2(rect.right() - 4.0, rect.top() + 3.0));
                terminals.extend([a, b]);
                let (x1, x2) = (center.x - 5.0, center.x + 5.0);
                hint = Some(egui::pos2(x1, center.y));
                vec![
                    a.right_center(),
                    egui::pos2(x1, a.center().y),
                    egui::pos2(x1, center.y),
                    egui::pos2(x2, center.y),
                    egui::pos2(x2, b.center().y),
                    b.left_center(),
                ]
            }
            ConnectorRoute::IsometricHorizontal | ConnectorRoute::IsometricVertical => {
                // Spans along the 30° isometric axes, the first one longer.
                let slope = 30f32.to_radians().tan();
                let span = rect.width() - 6.0;
                let rise = |dx: f32| dx * slope;
                let (first_dx, start_x) = if route == ConnectorRoute::IsometricHorizontal {
                    (span, rect.left())
                } else {
                    (-span, rect.right())
                };
                let start = egui::pos2(start_x, rect.bottom());
                let bend = start + vec2(first_dx, -rise(span));
                let end = bend + vec2(-first_dx.signum() * 6.0, -rise(6.0));
                hint = Some(bend);
                vec![start, bend, end]
            }
        };
        let palette = thinoda_ui::Palette::of_ui(ui);
        let color = if !ui.is_enabled() {
            palette.text_muted
        } else if selected {
            palette.accent
        } else {
            palette.text
        };
        for terminal in terminals {
            ui.painter().rect_stroke(
                terminal,
                1.0,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter()
            .add(egui::Shape::line(points, egui::Stroke::new(2.0, color)));
        if let Some(hint) = hint {
            ui.painter().circle_filled(hint, 2.5, color);
        }
    }
    let keyboard = ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::Space)
        });
    let activated = ui.is_enabled()
        && ((widgets::touch_activation_allowed(ui.ctx()) && response.clicked()) || keyboard);
    response.on_hover_text(label);
    activated
}

pub(crate) fn custom_color_picker(
    ui: &mut Ui,
    key: &'static str,
    target: &(impl std::hash::Hash + std::fmt::Debug),
    start: Color,
) -> Option<Color> {
    let id = ui.make_persistent_id((key, "color_draft"));
    let owner = egui::Id::unique((key, "color", target));
    let frame = ui.ctx().cumulative_frame_nr();
    let pending = ui.data(|data| data.get_temp::<ColorDraft>(id));
    let allowed = widgets::touch_activation_allowed(ui.ctx());
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let canceled = !ui.is_enabled()
        || !allowed
        || ui.input(|input| input.key_pressed(egui::Key::Escape))
        || pending.is_some_and(|draft| {
            draft.canceled || draft.owner != owner || frame > draft.frame.saturating_add(1)
        });
    let mut value = pending.filter(|_| !canceled).map_or_else(
        || {
            let color = start;
            let mut value = egui::ecolor::Hsva::from_srgb([color.r, color.g, color.b]);
            value.a = f32::from(color.a) / 255.0;
            value
        },
        |draft| draft.value,
    );
    let changed = egui::color_picker::color_picker_hsva_2d(
        ui,
        &mut value,
        egui::color_picker::Alpha::OnlyBlend,
    );
    let pointer_down = ui.input(|input| input.pointer.primary_down());
    let editing = ui.ctx().text_edit_focused()
        && ui
            .memory(|memory| memory.focused())
            .and_then(|focused| ui.ctx().read_response(focused))
            .is_some_and(|response| crate::ui::response_is_within(ui, &response));
    if canceled {
        ui.data_mut(|data| {
            if pointer_down {
                data.insert_temp(
                    id,
                    ColorDraft {
                        owner,
                        value,
                        frame,
                        canceled: true,
                    },
                );
            } else {
                data.remove::<ColorDraft>(id);
            }
        });
        return None;
    }
    if !changed && pending.is_none() {
        return None;
    }
    let [r, g, b, a] = value.to_srgba_unmultiplied();
    let color = Color::rgba(r, g, b, a);
    // A gamma round trip during collapse is not an edit. Once a channel has
    // actually changed, returning it to the inherited value is an explicit choice.
    if pending.is_none() && color == start {
        return None;
    }
    if pointer_down || editing && !enter {
        ui.data_mut(|data| {
            data.insert_temp(
                id,
                ColorDraft {
                    owner,
                    value,
                    frame,
                    canceled: false,
                },
            );
        });
        return None;
    }
    ui.data_mut(|data| data.remove::<ColorDraft>(id));
    Some(color)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapePick {
    /// Click, tap, Enter or Space.
    Choose(ShapeKind),
    /// Shift+Enter on a tile of the inserting library.
    Insert(ShapeKind),
    /// A tile started dragging a [`thinoda_canvas::ShapeDrop`] payload.
    Dragged,
}

/// Searchable shape grid that only picks a shape (e.g. Change shape).
fn shape_library(
    ui: &mut Ui,
    canvas: Rect,
    current: Option<ShapeKind>,
    translate: fn(&'static str) -> &'static str,
) -> Option<ShapeKind> {
    match shape_grid(ui, canvas, current, translate, false)? {
        ShapePick::Choose(shape) => Some(shape),
        ShapePick::Insert(_) | ShapePick::Dragged => None,
    }
}

/// Shape grid; with `inserting`, mouse and pen drag tiles onto the board and
/// Shift+Enter inserts the focused tile's shape.
fn shape_grid(
    ui: &mut Ui,
    canvas: Rect,
    current: Option<ShapeKind>,
    translate: fn(&'static str) -> &'static str,
    inserting: bool,
) -> Option<ShapePick> {
    const TILE: f32 = 44.0;
    const GAP: f32 = 4.0;
    const COLUMNS: f32 = 6.0;

    reserve_popup_scrollbar_space(ui);
    let available = canvas.size().min(ui.ctx().content_rect().size());
    let frame = egui::Frame::popup(ui.style()).total_margin().sum();
    let width = (available.x - frame.x - 8.0)
        .max(1.0)
        .min(COLUMNS * TILE + (COLUMNS - 1.0) * GAP + ui.spacing().scroll.allocated_width());
    ui.set_width(width);

    let top = ui.cursor().min.y;
    let id = ui.make_persistent_id("board_shape_search");
    let mut query = ui.data(|data| data.get_temp::<String>(id).unwrap_or_default());
    let search = ui
        .add(
            egui::TextEdit::singleline(&mut query)
                .hint_text(translate("Search shapes"))
                .desired_width(width),
        )
        .accessible_name(translate("Search shapes"));
    ui.data_mut(|data| data.insert_temp(id, query.clone()));
    // The hint is supplementary; tiny popups keep their rows for the tiles.
    if inserting && width >= 160.0 && available.y >= 240.0 {
        widgets::caption(
            ui,
            translate("Drag onto the board or press Shift+Enter to insert"),
        );
    }
    let query = query.to_lowercase();
    let shapes: Vec<_> = ShapeKind::ALL
        .into_iter()
        .filter_map(|shape| {
            let name = translate(shape_name(shape));
            (query.is_empty() || name.to_lowercase().contains(&query)).then_some((shape, name))
        })
        .collect();

    let height = (available.y - frame.y - (ui.cursor().min.y - top) - 8.0).clamp(0.0, 280.0);
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("board_shape_grid")
        .min_scrolled_height(0.0)
        .max_height(height);
    if search.changed() {
        scroll = scroll.vertical_scroll_offset(0.0);
    }

    let mut selected = None;
    scroll.show(ui, |ui| {
        if shapes.is_empty() {
            widgets::caption(ui, translate("No results"));
        } else {
            let tile_size = TILE.min(ui.available_width()).min(height).max(1.0);
            let columns = ((ui.available_width() + GAP) / (tile_size + GAP))
                .floor()
                .max(1.0) as usize;
            ui.spacing_mut().interact_size.y = tile_size;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                let mut focused = None;
                let mut ids = Vec::with_capacity(shapes.len());
                for (index, (shape, name)) in shapes.iter().copied().enumerate() {
                    let (response, pick) = shape_tile(
                        ui,
                        shape,
                        name,
                        current == Some(shape),
                        tile_size,
                        inserting,
                    );
                    ids.push(response.id);
                    if response.has_focus() {
                        focused = Some(index);
                    }
                    selected = selected.or(pick);
                }
                if let Some(index) = focused {
                    let direction = ui.input_mut(|input| {
                        [
                            egui::Key::ArrowLeft,
                            egui::Key::ArrowRight,
                            egui::Key::ArrowUp,
                            egui::Key::ArrowDown,
                        ]
                        .into_iter()
                        .find(|key| input.consume_key(egui::Modifiers::NONE, *key))
                    });
                    if let Some(direction) = direction {
                        let next = match direction {
                            egui::Key::ArrowLeft if index % columns != 0 => Some(index - 1),
                            egui::Key::ArrowRight
                                if index % columns + 1 < columns && index + 1 < ids.len() =>
                            {
                                Some(index + 1)
                            }
                            egui::Key::ArrowUp => index.checked_sub(columns),
                            egui::Key::ArrowDown if index + columns < ids.len() => {
                                Some(index + columns)
                            }
                            _ => None,
                        };
                        ui.memory_mut(|memory| {
                            memory.move_focus(egui::FocusDirection::None);
                            if let Some(next) = next {
                                memory.request_focus(ids[next]);
                            }
                        });
                        ui.ctx().request_repaint();
                    }
                }
            });
        }
    });
    selected
}

fn smart_object_properties(ui: &mut Ui, smart: &mut thinoda_core::smart_object::SmartObjectRef) {
    let Some(definition) =
        thinoda_core::smart_view::builtin_smart_view(&smart.view.package, &smart.view.definition)
    else {
        widgets::caption(ui, t("Unsupported Smart Object view"));
        return;
    };

    ui.separator();
    let is_timeline = definition.mark == thinoda_core::smart_view::SmartMarkFamily::Timeline;
    let is_diagram = definition.mark == thinoda_core::smart_view::SmartMarkFamily::Diagram;
    ui.strong(t(if is_timeline {
        "Timeline"
    } else if is_diagram {
        "SmartArt diagram"
    } else {
        "Smart chart"
    }));
    if is_diagram {
        for (key, label, default) in [
            ("title", "Show title", false),
            ("subtitle", "Show subtitle", false),
            ("hoverValues", "Show hover values", true),
        ] {
            let mut enabled = smart.elements.get(key).copied().unwrap_or(default);
            if ui.checkbox(&mut enabled, t(label)).changed() {
                smart.elements.insert(key.into(), enabled);
            }
        }
        for (key, label, default) in [
            ("titleText", "Chart title", definition.title.as_str()),
            ("subtitleText", "Chart subtitle", ""),
        ] {
            let mut value = smart
                .options
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or(default)
                .to_owned();
            let response = widgets::property_field(ui, t(label), |ui| {
                ui.add(egui::TextEdit::singleline(&mut value).char_limit(256))
            });
            if response.changed() {
                smart
                    .options
                    .insert(key.into(), serde_json::Value::String(value));
            }
        }
        let mut reverse = smart
            .options
            .get("reverse")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if ui.checkbox(&mut reverse, t("Reverse direction")).changed() {
            smart
                .options
                .insert("reverse".into(), serde_json::Value::Bool(reverse));
        }
        let default_mode = definition
            .diagram
            .as_ref()
            .map_or("by-node", |s| s.color_mode.as_str());
        let current_mode = smart
            .options
            .get("colorMode")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(default_mode);
        let mut selected_mode = current_mode.to_owned();
        let modes = [
            ("by-node", "By item"),
            ("by-level", "By level"),
            ("by-branch", "By branch"),
            ("monochrome", "Monochrome"),
        ];
        widgets::property_field(ui, t("Color mode"), |ui| {
            egui::ComboBox::from_id_salt(("smart_diagram_color_mode", smart.table))
                .selected_text(t(modes
                    .iter()
                    .find(|(v, _)| *v == selected_mode)
                    .map_or(modes[0].1, |(_, l)| *l)))
                .show_ui(ui, |ui| {
                    for (value, label) in modes {
                        ui.selectable_value(&mut selected_mode, value.into(), t(label));
                    }
                })
                .response
        });
        if selected_mode != current_mode {
            smart
                .options
                .insert("colorMode".into(), serde_json::Value::String(selected_mode));
        }
        return;
    }
    let mut elements = vec![
        ("title", "Show title"),
        ("subtitle", "Show subtitle"),
        ("legend", "Show legend"),
        ("hoverValues", "Show hover values"),
    ];
    if is_timeline {
        elements.extend([
            ("axis", "Show timeline axis"),
            ("labels", "Show event labels"),
            ("unplaced", "Show unplaced events"),
        ]);
    } else if !matches!(
        definition.mark,
        thinoda_core::smart_view::SmartMarkFamily::Pie
            | thinoda_core::smart_view::SmartMarkFamily::Doughnut
    ) {
        elements.push(("categoryAxis", "Show category axis"));
    }
    for (key, label) in elements {
        let mut enabled = smart.elements.get(key).copied().unwrap_or(true);
        if ui.checkbox(&mut enabled, t(label)).changed() {
            smart.elements.insert(key.into(), enabled);
        }
    }

    for (key, label, default) in [
        ("titleText", "Chart title", definition.title.as_str()),
        ("subtitleText", "Chart subtitle", ""),
    ] {
        let mut value = smart
            .options
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(default)
            .to_owned();
        let response = widgets::property_field(ui, t(label), |ui| {
            ui.add(egui::TextEdit::singleline(&mut value).char_limit(256))
        });
        if response.changed() {
            smart
                .options
                .insert(key.into(), serde_json::Value::String(value));
        }
    }

    if is_timeline {
        for (key, label, default, values) in [
            (
                "layout",
                "Timeline layout",
                "alternating",
                &[
                    ("single", "Single lane"),
                    ("alternating", "Alternating"),
                    ("lanes", "Swimlanes"),
                ][..],
            ),
            (
                "timeScale",
                "Timeline scale",
                "proportional",
                &[
                    ("proportional", "Proportional time"),
                    ("sequence", "Sequence (not proportional)"),
                ][..],
            ),
            (
                "labels",
                "Timeline labels",
                "titleDate",
                &[
                    ("title", "Title"),
                    ("titleDate", "Title and date"),
                    ("titleDateDescription", "Title, date and description"),
                ][..],
            ),
        ] {
            let current = smart
                .options
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or(default);
            let mut selected = current.to_owned();
            widgets::property_field(ui, t(label), |ui| {
                egui::ComboBox::from_id_salt(("smart_timeline_option", smart.table, key))
                    .selected_text(t(values
                        .iter()
                        .find(|(value, _)| *value == selected)
                        .map_or(values[0].1, |(_, label)| *label)))
                    .show_ui(ui, |ui| {
                        for (value, label) in values {
                            ui.selectable_value(&mut selected, (*value).into(), t(label));
                        }
                    })
                    .response
            });
            if selected != current {
                smart
                    .options
                    .insert(key.into(), serde_json::Value::String(selected));
            }
        }
        let mut today_marker = smart
            .options
            .get("todayMarker")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if ui
            .checkbox(&mut today_marker, t("Show today marker"))
            .changed()
        {
            smart
                .options
                .insert("todayMarker".into(), serde_json::Value::Bool(today_marker));
        }
        return;
    }

    let part_to_whole = matches!(
        definition.mark,
        thinoda_core::smart_view::SmartMarkFamily::Pie
            | thinoda_core::smart_view::SmartMarkFamily::Doughnut
    );
    let current_labels = smart
        .options
        .get("dataLabels")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("off");
    let mut labels = current_labels.to_owned();
    widgets::property_field(ui, t("Data labels"), |ui| {
        egui::ComboBox::from_id_salt(("smart_data_labels", smart.table))
            .selected_text(t(match labels.as_str() {
                "value" => "Value",
                "category" => "Category",
                "percent" => "Percent",
                _ => "Off",
            }))
            .show_ui(ui, |ui| {
                for (value, label) in [("off", "Off"), ("value", "Value"), ("category", "Category")]
                {
                    ui.selectable_value(&mut labels, value.into(), t(label));
                }
                if part_to_whole {
                    ui.selectable_value(&mut labels, "percent".into(), t("Percent"));
                }
            })
            .response
    });
    if labels != current_labels {
        smart
            .options
            .insert("dataLabels".into(), serde_json::Value::String(labels));
    }

    if matches!(
        definition.mark,
        thinoda_core::smart_view::SmartMarkFamily::Column
            | thinoda_core::smart_view::SmartMarkFamily::Bar
            | thinoda_core::smart_view::SmartMarkFamily::Line
            | thinoda_core::smart_view::SmartMarkFamily::Area
    ) {
        let current_empty = smart
            .options
            .get("emptyCells")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("gap");
        let mut empty = current_empty.to_owned();
        widgets::property_field(ui, t("Empty cells"), |ui| {
            egui::ComboBox::from_id_salt(("smart_empty_cells", smart.table))
                .selected_text(t(match empty.as_str() {
                    "zero" => "Zero",
                    "connect" => "Connect gaps",
                    _ => "Gap",
                }))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut empty, "gap".into(), t("Gap"));
                    ui.selectable_value(&mut empty, "zero".into(), t("Zero"));
                    if matches!(
                        definition.mark,
                        thinoda_core::smart_view::SmartMarkFamily::Line
                            | thinoda_core::smart_view::SmartMarkFamily::Area
                    ) {
                        ui.selectable_value(&mut empty, "connect".into(), t("Connect gaps"));
                    }
                })
                .response
        });
        if empty != current_empty {
            smart
                .options
                .insert("emptyCells".into(), serde_json::Value::String(empty));
        }
    }
}

fn shape_tile(
    ui: &mut Ui,
    shape: ShapeKind,
    name: &str,
    selected: bool,
    size: f32,
    inserting: bool,
) -> (egui::Response, Option<ShapePick>) {
    let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
    let palette = thinoda_ui::Palette::of_ui(ui);
    let (_, rect) = ui.allocate_space(egui::Vec2::splat(size));
    let id = ui.make_persistent_id(("board_shape_tile", shape.id()));
    // Touch swipes keep scrolling the grid instead of dragging a tile.
    let sense = if inserting && !ui.input(|input| input.any_touches()) {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::click()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, name)
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() || response.is_pointer_button_down_on();
        let fill = if selected {
            palette.accent_soft
        } else if hovered {
            ui.style().interact(&response).bg_fill
        } else {
            palette.surface_alt
        };
        let border = if selected {
            palette.accent
        } else {
            palette.border
        };
        ui.painter().rect(
            rect.shrink(0.5),
            7,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() && ui.is_enabled() {
            ui.painter().rect_stroke(
                rect.shrink(2.0),
                6,
                egui::Stroke::new(2.0, palette.text),
                egui::StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.accent
        } else {
            palette.text
        };
        let icon = Rect::from_center_size(rect.center(), vec2(size * 0.62, size * 0.52));
        let point =
            |p: thinoda_core::Vec2| icon.min + vec2(p.x * icon.width(), p.y * icon.height());
        let stroke = egui::Stroke::new(1.5, color);
        ui.painter().add(egui::Shape::closed_line(
            shape.unit_outline().into_iter().map(point).collect(),
            stroke,
        ));
        for detail in shape.unit_details() {
            let points = detail.into_iter().map(point).collect();
            if shape == ShapeKind::FinalState {
                ui.painter()
                    .add(egui::Shape::convex_polygon(points, color, stroke));
            } else {
                ui.painter().add(egui::Shape::line(points, stroke));
            }
        }
    }
    if inserting && ui.is_enabled() && response.drag_started() {
        response.dnd_set_drag_payload(thinoda_canvas::ShapeDrop(shape));
        return (response, Some(ShapePick::Dragged));
    }
    // egui also reports Shift+Enter as a click, so take it first.
    let insert = inserting
        && ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter));
    if insert {
        return (response.on_hover_text(name), Some(ShapePick::Insert(shape)));
    }
    let keyboard = ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::Space)
        });
    let activated = ui.is_enabled() && ((touch_allowed && response.clicked()) || keyboard);
    (
        response.on_hover_text(name),
        activated.then_some(ShapePick::Choose(shape)),
    )
}

fn reserve_popup_scrollbar_space(ui: &mut Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    if scroll.floating {
        // Floating bars otherwise intercept clicks on controls under their full hit area.
        scroll.floating_allocated_width = scroll
            .floating_allocated_width
            .max(scroll.bar_width + scroll.bar_outer_margin);
    }
}

fn width_presets(ui: &mut Ui, current: &mut f32, field: &'static str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for width in [1.0, 2.0, 4.0, 8.0, 16.0] {
            let selected = (*current - width).abs() < f32::EPSILON;
            let label = format!("{}: {width}", t(field));
            let response = ui
                .add_sized(vec2(38.0, 32.0), egui::Button::new("").selected(selected))
                .on_hover_text(&label);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &label)
            });
            let center = response.rect.center();
            ui.painter().line_segment(
                [center - vec2(11.0, 0.0), center + vec2(11.0, 0.0)],
                egui::Stroke::new(width, thinoda_ui::Palette::of_ui(ui).text),
            );
            if widgets::touch_activation_allowed(ui.ctx()) && response.clicked() {
                *current = width;
            }
        }
    });
}

fn route_name(route: ConnectorRoute) -> &'static str {
    match route {
        ConnectorRoute::Straight => "Straight",
        ConnectorRoute::Elbow => "Elbow",
        ConnectorRoute::Curve => "Curve",
        ConnectorRoute::ElbowHorizontal => "Horizontal elbow",
        ConnectorRoute::ElbowVertical => "Vertical elbow",
        ConnectorRoute::SideToSide => "Side to side",
        ConnectorRoute::TopToBottom => "Top to bottom",
        ConnectorRoute::EntityRelation => "Entity relation",
        ConnectorRoute::Segment => "Segmented",
        ConnectorRoute::IsometricHorizontal => "Horizontal isometric",
        ConnectorRoute::IsometricVertical => "Vertical isometric",
    }
}

fn marker_field(
    ui: &mut Ui,
    label: &'static str,
    id: CanvasObjectId,
    enabled: bool,
    marker: &mut Option<ConnectorMarker>,
    size: &mut Option<f32>,
    unfilled: &mut bool,
) {
    let name = |marker: Option<ConnectorMarker>| match marker.map(|marker| marker.kind) {
        None => "Legacy triangle",
        Some(ConnectorMarkerKind::Classic) => "Classic arrow",
        Some(ConnectorMarkerKind::ClassicThin) => "Thin classic arrow",
        Some(ConnectorMarkerKind::Open) => "Open arrow",
        Some(ConnectorMarkerKind::OpenThin) => "Thin open arrow",
        Some(ConnectorMarkerKind::Block) => "Block arrow",
        Some(ConnectorMarkerKind::BlockThin) => "Thin block arrow",
        Some(ConnectorMarkerKind::Diamond) => "Diamond",
        Some(ConnectorMarkerKind::DiamondThin) => "Thin diamond",
        Some(ConnectorMarkerKind::Oval) => "Oval",
        Some(ConnectorMarkerKind::HalfCircle) => "Half circle",
        Some(ConnectorMarkerKind::BaseDash) => "Bar",
        Some(ConnectorMarkerKind::Dash) => "Diagonal bar",
        Some(ConnectorMarkerKind::ErOne) => "ER one",
        Some(ConnectorMarkerKind::ErMandOne) => "ER mandatory one",
        Some(ConnectorMarkerKind::ErMany) => "ER many",
        Some(ConnectorMarkerKind::ErOneToMany) => "ER one to many",
        Some(ConnectorMarkerKind::ErZeroToOne) => "ER zero to one",
        Some(ConnectorMarkerKind::ErZeroToMany) => "ER zero to many",
        Some(ConnectorMarkerKind::ManyOptional) => "ER many optional",
        Some(ConnectorMarkerKind::Box) => "Box",
        Some(ConnectorMarkerKind::Cross) => "Cross",
        Some(ConnectorMarkerKind::Circle) => "Circle",
        Some(ConnectorMarkerKind::CirclePlus) => "Circle plus",
        Some(ConnectorMarkerKind::Async) => "Async arrow",
        Some(ConnectorMarkerKind::OpenAsync) => "Open async arrow",
        Some(ConnectorMarkerKind::DoubleBlock) => "Double block arrow",
        Some(ConnectorMarkerKind::SysmlX) => "SysML X",
        Some(ConnectorMarkerKind::SysmlLost) => "SysML lost",
        Some(ConnectorMarkerKind::SysmlFound) => "SysML found",
        Some(ConnectorMarkerKind::SysmlPackCont) => "SysML package containment",
    };
    ui.add_enabled_ui(enabled, |ui| {
        widgets::property_field(ui, t(label), |ui| {
            egui::ComboBox::from_id_salt(("board_connector_marker", id, label))
                .selected_text(t(name(*marker)))
                .show_ui(ui, |ui| {
                    for choice in [
                        None,
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Classic,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ClassicThin,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Open,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::OpenThin,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Block,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::BlockThin,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Diamond,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::DiamondThin,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Oval,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::HalfCircle,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::BaseDash,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Dash,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErOne,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErMandOne,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErMany,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErOneToMany,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErZeroToOne,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ErZeroToMany,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::ManyOptional,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Box,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Cross,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Circle,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::CirclePlus,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::Async,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::OpenAsync,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::DoubleBlock,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::SysmlX,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::SysmlLost,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::SysmlFound,
                        }),
                        Some(ConnectorMarker {
                            kind: ConnectorMarkerKind::SysmlPackCont,
                        }),
                    ] {
                        ui.selectable_value(marker, choice, t(name(choice)));
                    }
                })
                .response
        });
    });
    if marker.is_none() {
        *size = None;
        *unfilled = false;
    }
}

fn edge_shape_name(kind: Option<EdgeShapeKind>) -> &'static str {
    match kind {
        None => "Plain line",
        Some(EdgeShapeKind::FlexArrow) => "Flexible arrow",
        Some(EdgeShapeKind::TaperedArrow) => "Tapered arrow",
        Some(EdgeShapeKind::Link) => "Double line",
        Some(EdgeShapeKind::Pipe) => "Pipe",
        Some(EdgeShapeKind::FilledEdge) => "Filled line",
        Some(EdgeShapeKind::Wire) => "Wire",
    }
}

fn edge_shape_width_field(ui: &mut Ui, label: &'static str, value: &mut Option<f32>, default: f32) {
    let mut width = value.unwrap_or(default);
    let changed = widgets::property_field(ui, t(label), |ui| {
        ui.add(
            egui::DragValue::new(&mut width)
                .range(0.0..=MAX_EDGE_SHAPE_WIDTH)
                .speed(0.5),
        )
    })
    .changed();
    if changed {
        *value = (width != default).then_some(width);
    }
}

fn edge_shape_fields(
    ui: &mut Ui,
    id: CanvasObjectId,
    line_jumps: bool,
    shape: &mut Option<EdgeShape>,
) {
    let mut kind = shape.map(|shape| shape.kind);
    widgets::property_field(ui, t("Line shape"), |ui| {
        egui::ComboBox::from_id_salt(("board_connector_edge_shape", id))
            .selected_text(t(edge_shape_name(kind)))
            .show_ui(ui, |ui| {
                for option in std::iter::once(None).chain(EdgeShapeKind::ALL.map(Some)) {
                    ui.selectable_value(&mut kind, option, t(edge_shape_name(option)));
                }
            })
            .response
    });
    *shape = kind.map(|kind| shape.map_or(EdgeShape::new(kind), |shape| shape.with_kind(kind)));
    let Some(shape) = shape else { return };
    if shape.kind.has_width() {
        edge_shape_width_field(
            ui,
            "Line shape width",
            &mut shape.width,
            shape.kind.default_width(),
        );
    }
    if shape.kind.has_end_widths() {
        edge_shape_width_field(
            ui,
            "Start width",
            &mut shape.start_width,
            shape.kind.default_end_width(true),
        );
        edge_shape_width_field(
            ui,
            "End width",
            &mut shape.end_width,
            shape.kind.default_end_width(false),
        );
    }
    if shape.kind.has_fill() {
        optional_color(ui, "Line shape fill", &mut shape.fill, Color::WHITE);
    }
    if line_jumps && !shape.kind.supports_line_jumps() {
        widgets::caption(
            ui,
            t("This line shape keeps line jumps but does not draw them."),
        );
    }
}

/// The object's draw.io data: link, tags, custom properties and placeholders.
/// Returns a link the user asked to open or a page link to follow;
/// `pages` pairs draw.io page ids with sheet titles.
fn object_data_fields(
    ui: &mut Ui,
    id: CanvasObjectId,
    object: &mut CanvasObject,
    pages: &[(String, String)],
) -> Option<String> {
    use thinoda_core::object_data::{ObjectData, page_link_target, valid_property_name};
    let mut open = None;
    let original = object.data.as_deref().cloned().unwrap_or_default();
    let mut data = original.clone();
    let mut error = None;
    egui::CollapsingHeader::new(t("Data"))
        .id_salt(("board_object_data", id))
        .default_open(!data.is_empty())
        .show(ui, |ui| {
            let mut link = data.link.clone().unwrap_or_default();
            widgets::property_field(ui, t("Link"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut link).hint_text("https://"))
            });
            data.link = (!link.trim().is_empty()).then_some(link);
            if let Some(link) = &data.link {
                if let Some(page) = page_link_target(link) {
                    let title = pages
                        .iter()
                        .find(|(id, _)| id == page)
                        .map(|(_, title)| title.as_str());
                    widgets::caption(ui, format!("{}: {}", t("Page link"), title.unwrap_or(page)));
                    if ui
                        .add_enabled(title.is_some(), egui::Button::new(t("Go to page")))
                        .clicked()
                    {
                        open = Some(link.clone());
                    }
                } else if ui
                    .add_enabled(
                        thinoda_platform::system::is_openable_url(link),
                        egui::Button::new(t("Open Link")),
                    )
                    .clicked()
                {
                    open = Some(link.clone());
                }
            }
            let tags_id = egui::Id::unique(("board_object_tags", id));
            let mut tags = ui
                .data_mut(|memory| memory.get_temp::<String>(tags_id))
                .unwrap_or_else(|| data.tags_text());
            let response = widgets::property_field(ui, t("Tags"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut tags))
            });
            if response.changed() {
                data.tags = ObjectData::parse_tags(&tags);
            }
            let focused = response.has_focus();
            ui.data_mut(|memory| {
                if focused {
                    memory.insert_temp(tags_id, tags);
                } else {
                    memory.remove::<String>(tags_id);
                }
            });
            ui.checkbox(&mut data.placeholders, t("Replace placeholders"))
                .on_hover_text(t("Replace %name% in the text with property values"));
            let mut remove = None;
            for (index, (name, value)) in data.properties.iter_mut().enumerate() {
                widgets::property_field(ui, name, |ui| {
                    if ui
                        .small_button(t("Remove"))
                        .on_hover_text(t("Remove property"))
                        .clicked()
                    {
                        remove = Some(index);
                    }
                    ui.add(egui::TextEdit::singleline(value).desired_width(140.0))
                });
            }
            if let Some(index) = remove {
                data.properties.remove(index);
            }
            let name_id = egui::Id::unique(("board_object_new_property", id));
            let mut name = ui
                .data_mut(|memory| memory.get_temp::<String>(name_id))
                .unwrap_or_default();
            let taken = |name: &str| {
                data.property(name).is_some()
                    || object
                        .drawio
                        .as_ref()
                        .is_some_and(|drawio| drawio.attributes.iter().any(|(key, _)| key == name))
            };
            let addable = valid_property_name(name.trim()) && !taken(name.trim());
            let mut add = false;
            widgets::property_field(ui, t("New property"), |ui| {
                add = ui
                    .add_enabled(addable, egui::Button::new(t("Add property")))
                    .clicked();
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(110.0))
            });
            if add {
                data.properties
                    .push((name.trim().to_owned(), String::new()));
                name.clear();
            }
            ui.data_mut(|memory| memory.insert_temp(name_id, name));
            if let Err(message) = data.validate() {
                error = Some(message);
            }
        });
    if let Some(message) = error {
        widgets::caption(ui, message);
    } else if data != original {
        object.data = (!data.is_empty()).then(|| std::sync::Arc::new(data));
    }
    open
}

/// Positioned connector labels (draw.io edge-label children).
fn connector_label_fields(
    ui: &mut Ui,
    id: CanvasObjectId,
    connector: &mut CanvasConnector,
) -> (Option<String>, Option<usize>, Option<usize>) {
    ui.separator();
    ui.strong(t("Connector labels"));
    if connector.sankey.is_none() {
        let mut positioned = connector.label_placement.is_some();
        if ui
            .checkbox(&mut positioned, t("Position main label"))
            .changed()
        {
            connector.label_placement = positioned.then(ConnectorLabelPlacement::default);
        }
        if let Some(placement) = &mut connector.label_placement {
            ui.push_id(("main-connector-label", id), |ui| {
                label_placement_fields(ui, placement)
            });
        }
    }
    let mut remove = None;
    let mut error = None;
    let mut edit = None;
    for (index, label) in connector.extra_labels.iter_mut().enumerate() {
        ui.push_id(("connector-label", id, index), |ui| {
            ui.separator();
            let mut text = label.text.clone();
            widgets::property_field(ui, t("Label text"), |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut text)
                        .desired_rows(1)
                        .char_limit(MAX_BOARD_TEXT_CHARS),
                )
                .on_hover_text(t("Use Remove label to delete a label."))
            });
            if (!text.is_empty() || label.has_list())
                && text != label.text
                && let Err(message) = label.set_text(text)
            {
                error = Some(message);
            }
            label_placement_fields(ui, &mut label.placement);
            if ui
                .button(format!("{} {}", t("Edit label formatting"), index + 1))
                .clicked()
            {
                edit = Some(index);
            }
            if ui.button(t("Remove label")).clicked() {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        connector.extra_labels.remove(index);
        edit = edit.and_then(|selected| {
            if selected == index {
                None
            } else {
                Some(if selected > index {
                    selected - 1
                } else {
                    selected
                })
            }
        });
    }
    if ui
        .add_enabled(
            connector.extra_labels.len() < MAX_CONNECTOR_LABELS,
            egui::Button::new(t("Add label")),
        )
        .clicked()
    {
        connector.extra_labels.push(ConnectorLabel {
            text: t("Label").to_owned(),
            placement: ConnectorLabelPlacement {
                orthogonal: -16.0,
                ..ConnectorLabelPlacement::default()
            },
            rich_text: None,
        });
    }
    (error, edit, remove)
}

fn label_placement_fields(ui: &mut Ui, placement: &mut ConnectorLabelPlacement) {
    let limit = MAX_CONNECTOR_LABEL_OFFSET;
    widgets::property_field(ui, t("Label position"), |ui| {
        ui.add(egui::Slider::new(&mut placement.along, -1.0..=1.0).fixed_decimals(2))
    });
    for (label, value) in [
        ("Label distance", &mut placement.orthogonal),
        ("Label offset X", &mut placement.offset.x),
        ("Label offset Y", &mut placement.offset.y),
    ] {
        widgets::property_field(ui, t(label), |ui| {
            ui.add(
                egui::DragValue::new(value)
                    .range(-limit..=limit)
                    .speed(0.5)
                    .max_decimals(1),
            )
        });
    }
}

fn line_jump_style_name(style: Option<LineJumpStyle>) -> &'static str {
    match style {
        None => "No line jumps",
        Some(LineJumpStyle::Arc) => "Arc jumps",
        Some(LineJumpStyle::Gap) => "Gap jumps",
        Some(LineJumpStyle::Sharp) => "Sharp jumps",
        Some(LineJumpStyle::Line) => "Tick jumps",
    }
}

fn line_jump_fields(
    ui: &mut Ui,
    id: CanvasObjectId,
    route: ConnectorRoute,
    jumps: &mut Option<LineJumps>,
) {
    let mut style = jumps.map(|jumps| jumps.style);
    widgets::property_field(ui, t("Line jumps"), |ui| {
        egui::ComboBox::from_id_salt(("board_connector_line_jumps", id))
            .selected_text(t(line_jump_style_name(style)))
            .show_ui(ui, |ui| {
                for option in std::iter::once(None).chain(LineJumpStyle::ALL.map(Some)) {
                    ui.selectable_value(&mut style, option, t(line_jump_style_name(option)));
                }
            })
            .response
    })
    .on_hover_text(t(
        "Draw a jump where this connector crosses connectors painted before it.",
    ));
    let size = jumps.map_or(DEFAULT_LINE_JUMP_SIZE, |jumps| jumps.size);
    *jumps = style.map(|style| LineJumps { style, size });
    if let Some(jumps) = jumps {
        let changed = widgets::property_field(ui, t("Line jump size"), |ui| {
            ui.add(
                egui::DragValue::new(&mut jumps.size)
                    .range(0.0..=MAX_LINE_JUMP_SIZE)
                    .speed(0.5)
                    .fixed_decimals(0),
            )
        })
        .changed();
        if changed {
            // draw.io stores whole-pixel jump sizes.
            jumps.size = jumps.size.round();
        }
        if route == ConnectorRoute::Curve {
            widgets::caption(
                ui,
                t("Curved connectors keep line jumps but do not draw them."),
            );
        }
    }
}

fn marker_size_field(ui: &mut Ui, label: &'static str, enabled: bool, size: &mut Option<f32>) {
    let mut value = size.unwrap_or(DEFAULT_CONNECTOR_MARKER_SIZE);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            widgets::property_field(ui, t(label), |ui| {
                ui.add(
                    egui::DragValue::new(&mut value)
                        .range(0.0..=MAX_CONNECTOR_MARKER_SIZE)
                        .speed(0.1),
                )
            })
        })
        .inner;
    if enabled && response.changed() {
        *size = (value != DEFAULT_CONNECTOR_MARKER_SIZE).then_some(value);
    }
    if !enabled {
        response.on_disabled_hover_text(t(
            "Enable an arrow and select a draw.io arrow style to set its size.",
        ));
    }
}

fn marker_fill_field(
    ui: &mut Ui,
    label: &'static str,
    enabled: bool,
    marker: Option<ConnectorMarker>,
    unfilled: &mut bool,
) {
    let open = marker.is_some_and(|marker| !marker.kind.is_fillable());
    let can_fill = enabled && marker.is_some() && !open;
    let mut filled = !*unfilled;
    let response = ui.add_enabled(can_fill, egui::Checkbox::new(&mut filled, t(label)));
    if response.changed() {
        *unfilled = !filled;
    }
    if !enabled || marker.is_none() {
        response.on_disabled_hover_text(t(
            "Enable an arrow and select a draw.io arrow style to set its fill.",
        ));
    } else if open {
        response.on_disabled_hover_text(t(
            "Open markers cannot be filled. The fill setting is retained when changing to a fillable marker.",
        ));
    }
}

fn width_field(ui: &mut Ui, width: &mut f32) {
    widgets::property_field(ui, t("Width"), |ui| {
        ui.add(egui::DragValue::new(width).range(0.1..=200.0))
    });
}

fn color_field(ui: &mut Ui, label: &'static str, color: &mut Color) {
    let mut value = Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a);
    if widgets::property_field(ui, t(label), |ui| ui.color_edit_button_srgba(&mut value)).changed()
    {
        let [r, g, b, a] = value.to_srgba_unmultiplied();
        *color = Color::rgba(r, g, b, a);
    }
}

fn optional_color(ui: &mut Ui, label: &'static str, color: &mut Option<Color>, fallback: Color) {
    let mut custom = color.is_some();
    widgets::property_field(ui, t(label), |ui| {
        ui.checkbox(&mut custom, t("Custom color"))
    });
    if custom {
        let mut value = color.unwrap_or(fallback);
        color_field(ui, label, &mut value);
        *color = Some(value);
    } else {
        *color = None;
    }
}

#[cfg(test)]
#[path = "connector_context_tests.rs"]
mod connector_context_tests;

#[cfg(test)]
#[path = "shape_context_tests.rs"]
mod shape_context_tests;

#[cfg(test)]
#[path = "shape_insert_tests.rs"]
mod shape_insert_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    use thinoda_core::{
        CanvasConnector, CanvasObject, Endpoint, InkStroke, Rect as BoardRect, Vec2,
        board::{Card, CardKind},
    };

    fn start_expanded(ctx: &Context, app: &ThinodaApp) {
        let id = egui::Id::unique(("board_toolbar_collapsed", &app.doc().unwrap().key));
        ctx.data_mut(|data| {
            if data.get_temp::<bool>(id).is_none() {
                data.insert_temp(id, false);
            }
        });
    }

    fn expanded_toolbar(ui: &mut Ui, app: &mut ThinodaApp) {
        start_expanded(ui.ctx(), app);
        app.board_toolbar(ui.ctx(), ui.max_rect(), None);
        app.ink_options_toolbar(ui.ctx(), ui.max_rect(), false);
    }

    fn shape_test_theme(ctx: &Context, dark: bool) {
        thinoda_ui::theme::install(
            ctx,
            if dark {
                thinoda_ui::theme::ThemeMode::Dark
            } else {
                thinoda_ui::theme::ThemeMode::Light
            },
            thinoda_ui::tokens::DEFAULT_ACCENT,
        );
    }

    fn harness() -> Harness<'static, ThinodaApp> {
        let mut harness = Harness::builder()
            .with_size(vec2(1400.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    start_expanded(ui.ctx(), app);
                    app.draw(ui);
                },
                ThinodaApp::headless(),
            );
        harness.run_steps(3);
        harness
    }

    fn click_scrolled_into_view(harness: &mut Harness<'_, ThinodaApp>, label: &str) {
        harness.get_by_label(label).scroll_to_me();
        harness.run_steps(4);
        harness.get_by_label(label).click();
        harness.run_steps(2);
    }

    fn click_point(harness: &mut Harness<'_, ThinodaApp>, pos: egui::Pos2) {
        harness.event(egui::Event::PointerMoved(pos));
        harness.run_steps(1);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(1);
        }
        harness.run_steps(2);
    }

    #[test]
    fn maps_and_board_documents_start_collapsed_and_can_expand() {
        let mut legacy = Harness::builder().build_ui_state(
            |ui, app: &mut ThinodaApp| {
                app.board_toolbar(ui.ctx(), ui.max_rect(), None);
            },
            ThinodaApp::headless(),
        );
        legacy.run_steps(3);
        assert!(legacy.query_by_label("Expand board toolbar").is_some());
        legacy.get_by_label("Expand board toolbar").click();
        legacy.run_steps(2);
        assert!(legacy.query_by_label("Collapse board toolbar").is_some());

        let mut board = ThinodaApp::headless();
        board
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Board grid", |sheet| {
                sheet.board.grid = thinoda_core::GridKind::Dots;
                Ok(())
            })
            .unwrap();
        let mut board = Harness::builder().build_ui_state(
            |ui, app: &mut ThinodaApp| {
                app.board_toolbar(ui.ctx(), ui.max_rect(), None);
            },
            board,
        );
        board.run_steps(3);
        assert!(board.query_by_label("Expand board toolbar").is_some());
        board.get_by_label("Expand board toolbar").click();
        board.run_steps(2);
        assert!(board.query_by_label("Collapse board toolbar").is_some());
    }

    #[test]
    fn toolbar_selects_tools_and_can_be_collapsed() {
        let mut harness = harness();
        harness.get_by_label("Sticky note").click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Sticky
        );
        click_scrolled_into_view(&mut harness, "Board minimap");
        assert!(harness.state().doc().unwrap().view.show_minimap);
        harness.get_by_label("Collapse board toolbar").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("Sticky note").is_some());
        click_scrolled_into_view(&mut harness, "Select tool");
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Select
        );
        click_scrolled_into_view(&mut harness, "Sticky note");
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Sticky
        );
        harness.get_by_label("Expand board toolbar").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("Sticky note").is_some());
    }

    #[test]
    fn shape_library_filters_and_selects_a_shape() {
        let mut harness = harness();
        let before = harness.state().doc().unwrap().doc.workbook().clone();
        let before_state = harness.state().doc().unwrap().doc.state_id();
        let before_dirty = harness.state().doc().unwrap().is_dirty();
        harness.get_by_label("Shape library").click();
        harness.run_steps(4);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "Search shapes")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "Search shapes")
            .type_text("TRIANGLE");
        harness.run_steps(2);
        assert!(harness.query_by_label("Triangle").is_some());
        assert!(harness.query_by_label("Right triangle").is_some());
        assert!(harness.query_by_label("Pentagon").is_none());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "Search shapes")
            .type_text("Pentagon");
        harness.run_steps(2);
        assert!(harness.query_by_label("Triangle").is_none());
        harness
            .get_by_role_and_label(egui::Role::Button, "Pentagon")
            .click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::Pentagon)
        );
        assert!(harness.query_by_label("Search shapes").is_none());

        harness.get_by_label("Shape library").click();
        harness.run_steps(4);
        assert_eq!(
            harness
                .get_by_role_and_label(egui::Role::Button, "Pentagon")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        harness
            .get_by_role_and_label(egui::Role::TextInput, "Search shapes")
            .click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "Search shapes")
            .type_text("star");
        harness.run_steps(2);
        harness.get_by_label("Star").click();
        harness.run_steps(3);
        let doc = harness.state().doc().unwrap();
        assert_eq!(doc.view.board_tool, BoardTool::Shape(ShapeKind::Star));
        assert_eq!(doc.doc.workbook(), &before);
        assert_eq!(doc.doc.state_id(), before_state);
        assert_eq!(doc.is_dirty(), before_dirty);
    }

    #[test]
    fn armed_shape_hint_explains_placement_and_the_armed_tile_disarms() {
        let mut harness = harness();
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_none());
        let arm = |harness: &mut Harness<'_, ThinodaApp>| {
            harness.get_by_label("Shape library").click();
            harness.run_steps(4);
            harness
                .get_by_role_and_label(egui::Role::Button, "Pentagon")
                .click();
            harness.run_steps(3);
        };
        arm(&mut harness);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::Pentagon)
        );
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_some());

        arm(&mut harness);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Select
        );
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_none());

        arm(&mut harness);
        harness.get_by_label("Dismiss").click();
        harness.run_steps(3);
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_none());
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::Pentagon)
        );
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .set_board_tool(BoardTool::Select);
        harness.run_steps(2);
        arm(&mut harness);
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_none());
    }

    #[test]
    fn armed_shape_hint_yields_to_label_editing_guidance() {
        let mut harness = harness();
        let shape = {
            let doc = harness.state_mut().doc_mut().unwrap();
            let shape = doc
                .doc
                .add_canvas_object(CanvasObject::shape(
                    ShapeKind::RoundedRectangle,
                    BoardRect::from_center_size(Vec2::ZERO, Vec2::new(240.0, 150.0)),
                ))
                .unwrap();
            doc.view
                .set_board_tool(BoardTool::Shape(ShapeKind::Rectangle));
            shape
        };
        harness.run_steps(3);
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_some());

        {
            let doc = harness.state_mut().doc_mut().unwrap();
            assert!(doc.view.begin_board_label(&doc.doc, shape));
        }
        harness.run_steps(3);
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_none());
        assert!(harness.query_by_label("Editing label").is_some());

        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(harness.query_by_label("Editing label").is_none());
        assert!(harness.query_by_label(ARMED_SHAPE_HINT).is_some());
    }

    fn label_focus_harness() -> (
        Harness<'static, ThinodaApp>,
        thinoda_core::CanvasObjectId,
        egui::Pos2,
    ) {
        let mut sheet = thinoda_core::Sheet::new("Board", "");
        sheet.root_mode = thinoda_core::SheetRootMode::Hidden;
        let shape = sheet
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_center_size(Vec2::new(50.0, 40.0), Vec2::new(120.0, 80.0)),
            ))
            .unwrap();
        let mut app = ThinodaApp::headless();
        app.settings.show_format_panel = false;
        app.new_doc(thinoda_core::Workbook::new(sheet));
        app.doc_mut()
            .unwrap()
            .view
            .set_board_tool(BoardTool::Shape(ShapeKind::Rectangle));
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 600.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(6);
        let view = &harness.state().doc().unwrap().view;
        let position = view.canvas_rect().center() + view.offset + vec2(50.0, 40.0) * view.zoom;
        (harness, shape, position)
    }

    fn double_click_without_followup_frame(
        harness: &mut Harness<'_, ThinodaApp>,
        position: egui::Pos2,
    ) {
        click_point(harness, position);
        harness.event(egui::Event::PointerMoved(position));
        harness.run_steps(1);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(1);
        }
    }

    fn lose_opening_focus(harness: &Harness<'_, ThinodaApp>) {
        // Storytold egui retains focus on the opening release. Exercise the retry
        // explicitly, without stealing focus from any other widget.
        harness.ctx.memory_mut(|memory| {
            memory.surrender_focus(thinoda_canvas::MapCanvas::board_label_editor_id());
            assert_eq!(memory.focused(), None);
        });
    }

    #[test]
    fn double_clicked_shape_label_receives_keyboard_focus_in_the_app() {
        let (mut harness, shape, position) = label_focus_harness();
        double_click_without_followup_frame(&mut harness, position);
        harness.run_steps(3);
        assert_eq!(
            harness.state().doc().unwrap().view.editing_board_object(),
            Some(shape)
        );
        let focused = harness.ctx.memory(|memory| memory.focused());
        assert_eq!(
            focused,
            Some(thinoda_canvas::MapCanvas::board_label_editor_id()),
            "double-clicking must focus the label editor; canvas id: {:?}",
            thinoda_canvas::MapCanvas::id()
        );
    }

    #[test]
    fn text_queued_for_the_focus_retry_is_committed() {
        let (mut harness, shape, position) = label_focus_harness();
        double_click_without_followup_frame(&mut harness, position);
        assert_eq!(
            harness.state().doc().unwrap().view.editing_board_object(),
            Some(shape)
        );
        lose_opening_focus(&harness);
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("First".into()));
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(shape)
                .unwrap()
                .label(),
            "First"
        );
    }

    #[test]
    fn focus_retry_does_not_override_a_new_canvas_click() {
        let (mut harness, shape, position) = label_focus_harness();
        double_click_without_followup_frame(&mut harness, position);
        assert_eq!(
            harness.state().doc().unwrap().view.editing_board_object(),
            Some(shape)
        );
        lose_opening_focus(&harness);
        let empty = harness
            .state()
            .doc()
            .unwrap()
            .view
            .canvas_rect()
            .right_bottom()
            - vec2(20.0, 20.0);
        harness.event(egui::Event::PointerMoved(empty));
        harness.event(egui::Event::PointerButton {
            pos: empty,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
        harness.event(egui::Event::PointerButton {
            pos: empty,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(3);
        let doc = harness.state().doc().unwrap();
        assert_eq!(doc.view.editing_board_object(), None);
        assert_eq!(doc.doc.sheet().canvas.objects.len(), 2);
    }

    #[test]
    fn focus_retry_does_not_override_another_control_or_the_minimap() {
        for minimap in [false, true] {
            let (mut harness, shape, position) = label_focus_harness();
            if minimap {
                harness
                    .state_mut()
                    .doc_mut()
                    .unwrap()
                    .view
                    .set_minimap_visible(true);
                harness.run_steps(3);
            }
            double_click_without_followup_frame(&mut harness, position);
            assert_eq!(
                harness.state().doc().unwrap().view.editing_board_object(),
                Some(shape)
            );
            lose_opening_focus(&harness);
            let name = if minimap {
                harness
                    .state()
                    .doc()
                    .unwrap()
                    .view
                    .minimap_labels
                    .accessible_name
                    .clone()
            } else {
                "Shape library".to_owned()
            };
            harness.get_by_label(&name).focus();
            harness.run_steps(3);
            assert!(
                harness.get_by_label(&name).is_focused(),
                "focus was stolen from {name}"
            );
        }
    }

    #[test]
    fn pending_label_text_precedes_a_batched_toolbox_click() {
        let (mut harness, shape, position) = label_focus_harness();
        double_click_without_followup_frame(&mut harness, position);
        harness.run_steps(3);
        assert_eq!(
            harness.ctx.memory(|memory| memory.focused()),
            Some(thinoda_canvas::MapCanvas::board_label_editor_id())
        );
        let target = harness.get_by_label("Select tool").rect().center();
        harness.input_mut().events.extend([
            egui::Event::Text("Pending".into()),
            egui::Event::PointerMoved(target),
            egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        harness.run_steps(4);
        let doc = harness.state().doc().unwrap();
        assert_eq!(
            doc.doc.sheet().canvas.object(shape).unwrap().label(),
            "Pending"
        );
        assert_eq!(doc.view.board_tool, BoardTool::Select);
    }

    #[test]
    fn pending_label_text_precedes_a_batched_topbar_click() {
        for wait_for_focus in [false, true] {
            for queued_text in [false, true] {
                let (mut harness, shape, position) = label_focus_harness();
                double_click_without_followup_frame(&mut harness, position);
                if wait_for_focus {
                    harness.run_steps(3);
                } else {
                    lose_opening_focus(&harness);
                }
                let target = harness.get_by_label("Main Menu").rect().center();
                if wait_for_focus {
                    harness.event(egui::Event::PointerMoved(target));
                    harness.run_steps(1);
                }
                if queued_text {
                    harness
                        .input_mut()
                        .events
                        .push(egui::Event::Text("Pending".into()));
                }
                harness.input_mut().events.extend([
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                harness.run_steps(1);
                harness.event(egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.run_steps(4);
                let doc = harness.state().doc().unwrap();
                assert_eq!(
                    doc.doc.sheet().canvas.object(shape).unwrap().label(),
                    if queued_text { "Pending" } else { "" },
                    "wait for focus: {wait_for_focus}"
                );
                assert_eq!(doc.view.editing_board_object(), None);
                if wait_for_focus {
                    assert!(
                        egui::Popup::is_any_open(&harness.ctx),
                        "wait for focus: {wait_for_focus}, queued text: {queued_text}"
                    );
                }
            }
        }
    }

    #[test]
    fn pending_label_text_is_saved_before_switching_documents() {
        let (mut harness, shape, position) = label_focus_harness();
        let key = harness.state().doc().unwrap().key.clone();
        double_click_without_followup_frame(&mut harness, position);
        harness.run_steps(3);
        let target = harness.get_by_label("Central Topic").rect().center();
        harness.event(egui::Event::PointerMoved(target));
        harness.run_steps(1);
        harness.input_mut().events.extend([
            egui::Event::Text("Pending".into()),
            egui::Event::PointerMoved(target),
            egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        harness.run_steps(1);
        harness.event(egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(4);
        assert_ne!(harness.state().doc().unwrap().key, key);
        let previous = harness
            .state()
            .docs
            .iter()
            .find(|document| document.key == key)
            .unwrap();
        assert_eq!(
            previous.doc.sheet().canvas.object(shape).unwrap().label(),
            "Pending"
        );
        assert_eq!(previous.view.editing_board_object(), None);
    }

    #[test]
    fn topbar_pointer_harness_can_open_the_main_menu() {
        let (mut harness, _, _) = label_focus_harness();
        let target = harness.get_by_label("Main Menu").rect().center();
        click_point(&mut harness, target);
        assert!(egui::Popup::is_any_open(&harness.ctx));
    }

    #[test]
    fn pending_label_text_precedes_a_batched_minimap_click() {
        for overlap_editor in [false, true] {
            for batched_release in [false, true] {
                let (mut harness, shape, position) = label_focus_harness();
                harness
                    .state_mut()
                    .doc_mut()
                    .unwrap()
                    .view
                    .set_minimap_visible(true);
                harness.run_steps(3);
                double_click_without_followup_frame(&mut harness, position);
                harness.run_steps(3);
                let name = harness
                    .state()
                    .doc()
                    .unwrap()
                    .view
                    .minimap_labels
                    .accessible_name
                    .clone();
                let target = harness.get_by_label(&name).rect().left_top() + vec2(12.0, 12.0);
                if overlap_editor {
                    harness.state_mut().doc_mut().unwrap().view.offset += target - position;
                    harness.run_steps(3);
                    let label = &harness
                        .state()
                        .doc()
                        .unwrap()
                        .view
                        .board_labels
                        .label_editor;
                    assert!(harness.get_by_label(label).rect().contains(target));
                }
                let offset_before = harness.state().doc().unwrap().view.offset;
                let button = |pressed| egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                harness.input_mut().events.extend([
                    egui::Event::Text("Pending".into()),
                    egui::Event::PointerMoved(target),
                    button(true),
                ]);
                if !batched_release {
                    harness.run_steps(1);
                    assert!(harness.get_by_label(&name).is_focused());
                }
                harness.event(button(false));
                harness.run_steps(4);
                let doc = harness.state().doc().unwrap();
                assert_eq!(
                    doc.doc.sheet().canvas.object(shape).unwrap().label(),
                    "Pending",
                    "overlap={overlap_editor}, batched release={batched_release}"
                );
                assert_ne!(doc.view.offset, offset_before);
            }
        }
    }

    #[test]
    fn compact_label_edit_status_preserves_the_canvas_and_armed_warning() {
        for zen in [false, true] {
            for armed in [false, true] {
                let mut sheet = thinoda_core::Sheet::new("Board", "");
                sheet.root_mode = thinoda_core::SheetRootMode::Hidden;
                let shape = sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::RoundedRectangle,
                        BoardRect::from_center_size(Vec2::ZERO, Vec2::new(240.0, 150.0)),
                    ))
                    .unwrap();
                let mut app = ThinodaApp::headless();
                app.settings.show_format_panel = false;
                app.zen = zen;
                app.new_doc(thinoda_core::Workbook::new(sheet));
                if armed {
                    app.doc_mut()
                        .unwrap()
                        .view
                        .set_board_tool(BoardTool::Shape(ShapeKind::Rectangle));
                }
                let mut harness = Harness::builder()
                    .with_size(vec2(360.0, 240.0))
                    .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
                harness.run_steps(4);
                let view = &harness.state().doc().unwrap().view;
                let original_center = view.canvas_rect().center() + view.offset;
                {
                    let doc = harness.state_mut().doc_mut().unwrap();
                    assert!(doc.view.begin_board_label(&doc.doc, shape));
                }
                harness.run_steps(4);
                let hint = if armed {
                    "Enter or click/tap outside to finish · Shift+Enter: new line · Esc: cancel\nClicking or tapping empty canvas also adds the armed shape."
                } else {
                    "Enter or click/tap outside to finish · Shift+Enter: new line · Esc: cancel"
                };
                let summary = if armed {
                    "Empty click/tap adds a shape"
                } else {
                    "Enter: finish · Esc: cancel"
                };
                let status = format!("Editing label · {summary}");
                let status_node = harness.get_by_label(&status);
                assert_eq!(
                    status_node.accesskit_node().label(),
                    Some(format!("Editing label: {hint}"))
                );
                let status_rect = status_node.rect();
                let view = &harness.state().doc().unwrap().view;
                assert!(status_rect.top() >= view.canvas_rect().bottom());
                assert_eq!(
                    view.canvas_rect().center() + view.offset,
                    original_center,
                    "entering label edit moved the canvas in zen={zen}, armed={armed}"
                );
                harness
                    .get_by_label("Board object label")
                    .type_text("Label");
                harness.key_press(egui::Key::Enter);
                harness.run_steps(4);
                assert!(harness.query_by_label(&status).is_none());
                let doc = harness.state().doc().unwrap();
                assert_eq!(
                    doc.doc.sheet().canvas.object(shape).unwrap().label(),
                    "Label"
                );
                assert_eq!(
                    doc.view.canvas_rect().center() + doc.view.offset,
                    original_center,
                    "finishing label edit moved the canvas in zen={zen}, armed={armed}"
                );
            }
        }
    }

    #[test]
    fn insert_toolbar_yields_to_the_unified_board_label_menu() {
        for size in [vec2(360.0, 240.0), vec2(1200.0, 700.0)] {
            for connector in [false, true] {
                let mut sheet = thinoda_core::Sheet::new("Board", "");
                sheet.root_mode = thinoda_core::SheetRootMode::Hidden;
                let object = if connector {
                    CanvasObject::connector(CanvasConnector::new(
                        Endpoint::Point(Vec2::new(-100.0, 0.0)),
                        Endpoint::Point(Vec2::new(100.0, 0.0)),
                    ))
                } else {
                    CanvasObject::shape(
                        ShapeKind::RoundedRectangle,
                        BoardRect::from_center_size(Vec2::ZERO, Vec2::new(240.0, 150.0)),
                    )
                };
                let id = sheet.add_canvas_object(object).unwrap();
                let mut app = ThinodaApp::headless();
                app.settings.show_format_panel = false;
                app.new_doc(thinoda_core::Workbook::new(sheet));
                let mut harness = Harness::builder()
                    .with_size(size)
                    .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
                harness.run_steps(4);
                {
                    let view = &mut harness.state_mut().doc_mut().unwrap().view;
                    view.zoom = 1.0;
                    view.offset = egui::Vec2::ZERO;
                }
                harness.run_steps(3);
                let toolbar_id = egui::Id::unique("thinoda_editing_toolbar");
                assert!(
                    harness
                        .ctx
                        .memory(|memory| memory.area_rect(toolbar_id))
                        .is_none()
                );
                {
                    let doc = harness.state_mut().doc_mut().unwrap();
                    assert!(doc.view.begin_board_label(&doc.doc, id));
                }
                harness.run_steps(4);
                let editor = harness.get_by_label("Board object label").rect();
                let visible = harness.ctx.memory(|memory| {
                    memory
                        .areas()
                        .visible_layer_ids()
                        .iter()
                        .any(|layer| layer.id == toolbar_id)
                });
                assert!(
                    !visible,
                    "{size:?}, connector={connector}, editor={editor:?}"
                );
                let menu_id = format_menu::area_id(&harness.ctx);
                assert!(harness.ctx.memory(|memory| {
                    memory
                        .areas()
                        .visible_layer_ids()
                        .iter()
                        .any(|layer| layer.id == menu_id)
                }));
            }
        }
    }

    #[test]
    fn armed_shape_hint_is_hidden_on_narrow_canvases() {
        for (width, visible) in [(ARMED_SHAPE_HINT_MIN_WIDTH - 20.0, false), (700.0, true)] {
            let mut app = ThinodaApp::headless();
            app.doc_mut()
                .unwrap()
                .view
                .set_board_tool(BoardTool::Shape(ShapeKind::Ellipse));
            let mut harness = Harness::builder()
                .with_size(vec2(900.0, 600.0))
                .build_ui_state(
                    move |ui, app: &mut ThinodaApp| {
                        let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 500.0));
                        app.armed_shape_hint(ui.ctx(), canvas);
                    },
                    app,
                );
            harness.run_steps(3);
            assert_eq!(
                harness.query_by_label(ARMED_SHAPE_HINT).is_some(),
                visible,
                "{width}"
            );
        }
    }

    #[test]
    fn smart_object_gallery_inserts_a_chart_with_its_bound_data_table() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 900.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        harness.get_by_label("Smart Objects").click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Line chart")
            .click();
        harness.run_steps(3);

        let sheet = harness.state().doc().unwrap().doc.sheet();
        assert_eq!(sheet.canvas.objects.len(), 1);
        let object = &sheet.canvas.objects[0];
        let smart = object.smart.as_ref().unwrap();
        assert_eq!(smart.view.definition, "chart.line");
        assert!(sheet.data_tables.contains_key(&smart.table));
        assert_eq!(
            harness.state().doc().unwrap().view.board_selection,
            vec![object.id]
        );
    }

    #[test]
    fn smart_object_inspector_toggles_are_persisted_and_undoable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.column")
            .unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_smart_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness.get_by_label("Show title").click();
        harness.run_steps(3);

        let doc = harness.state().doc().unwrap();
        assert_eq!(
            doc.doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .smart
                .as_ref()
                .unwrap()
                .elements
                .get("title"),
            Some(&false)
        );
        assert!(doc.doc.undo_label().is_some());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .smart
                .as_ref()
                .unwrap()
                .elements
                .is_empty()
        );
    }

    #[test]
    fn shape_library_exposes_every_shape_as_a_named_grid_button() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        harness.get_by_label("Shape library").click();
        harness.run_steps(4);

        for shape in ShapeKind::ALL {
            let button = harness.get_by_role_and_label(egui::Role::Button, shape_name(shape));
            assert_eq!(
                button.accesskit_node().toggled(),
                Some(egui::accesskit::Toggled::False),
                "{shape:?}"
            );
        }
        let rectangle = harness.get_by_label("Rectangle").rect();
        let rounded = harness.get_by_label("Rounded rectangle").rect();
        let diamond = harness.get_by_label("Diamond").rect();
        assert_eq!(rectangle.size(), vec2(44.0, 44.0));
        assert_eq!(rectangle.top(), rounded.top());
        assert!(rounded.left() > rectangle.right());
        assert_eq!(rectangle.top(), diamond.top());

        harness.hover_at(harness.get_by_label("Rectangle").rect().center());
        harness.run_steps(90);
        assert!(
            harness.output().shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Rectangle")
            }),
            "shape name should appear as a tooltip"
        );
    }

    #[test]
    fn shape_library_uses_localized_search_accessible_names_and_tooltips() {
        fn german(key: &'static str) -> &'static str {
            i18n::t_in(i18n::Lang::De, key)
        }

        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 500.0))
            .build_ui_state(
                |ui, selected: &mut ShapeKind| {
                    if let Some(shape) = shape_library(ui, ui.max_rect(), Some(*selected), german) {
                        *selected = shape;
                    }
                },
                ShapeKind::Rectangle,
            );
        harness.run_steps(3);
        let search = "Formen suchen";
        harness
            .get_by_role_and_label(egui::Role::TextInput, search)
            .click();
        harness.run_steps(2);
        harness.get_by_label(search).type_text("dReIeCk");
        harness.run_steps(3);
        assert!(harness.query_by_label("Dreieck").is_some());
        assert!(harness.query_by_label("Rechtwinkliges Dreieck").is_some());
        assert!(harness.query_by_label("Triangle").is_none());
        assert!(harness.query_by_label("Fünfeck").is_none());
        harness.hover_at(harness.get_by_label("Dreieck").rect().center());
        harness.run_steps(90);
        assert!(harness.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Dreieck")
        }));

        harness.get_by_label(search).click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label(search).type_text("FÜNF");
        harness.run_steps(3);
        assert!(harness.query_by_label("Dreieck").is_none());
        harness.get_by_label("Fünfeck").click();
        harness.run_steps(3);
        assert_eq!(*harness.state(), ShapeKind::Pentagon);
        assert_eq!(
            harness.get_by_label("Fünfeck").accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );

        harness.get_by_label(search).click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label(search).type_text("no-such-shape");
        harness.run_steps(3);
        assert!(harness.query_by_label("Keine Treffer").is_some());
        assert!(harness.query_by_label("Fünfeck").is_none());
    }

    #[test]
    fn shape_library_supports_keyboard_and_accesskit_activation() {
        let mut app = ThinodaApp::headless();
        app.doc_mut().unwrap().view.board_tool = BoardTool::Shape(ShapeKind::Rectangle);
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, app);
        harness.run_steps(3);
        let before = harness.state().doc().unwrap().doc.state_id();
        let trigger = harness.get_by_label("Shape library");
        assert_eq!(
            trigger.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert_eq!(trigger.accesskit_node().data().is_expanded(), Some(false));
        assert_eq!(
            trigger.accesskit_node().has_popup(),
            Some(egui::accesskit::HasPopup::Menu)
        );
        trigger.focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert!(harness.query_by_label("Search shapes").is_some());
        assert_eq!(
            harness
                .get_by_role_and_label(egui::Role::Button, "Shape library")
                .accesskit_node()
                .data()
                .is_expanded(),
            Some(true)
        );
        assert_eq!(
            harness.get_by_label("Rectangle").accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        assert_eq!(
            harness
                .get_by_label("Rounded rectangle")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::False)
        );

        if !harness.get_by_label("Search shapes").is_focused() {
            harness.key_press(egui::Key::Tab);
            harness.run_steps(2);
        }
        assert!(harness.get_by_label("Search shapes").is_focused());
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        assert!(harness.get_by_label("Rectangle").is_focused());
        harness.key_press(egui::Key::ArrowRight);
        harness.run_steps(3);
        assert!(harness.get_by_label("Rounded rectangle").is_focused());
        let rounded = harness.get_by_label("Rounded rectangle").rect();
        let below_rounded = ShapeKind::ALL
            .into_iter()
            .find(|shape| {
                let rect = harness.get_by_label(shape_name(*shape)).rect();
                rect.top() > rounded.top() && (rect.left() - rounded.left()).abs() < 1.0
            })
            .unwrap();
        harness.key_press(egui::Key::ArrowDown);
        harness.run_steps(3);
        assert!(harness.get_by_label(shape_name(below_rounded)).is_focused());
        harness.key_press(egui::Key::ArrowUp);
        harness.run_steps(3);
        assert!(harness.get_by_label("Rounded rectangle").is_focused());
        harness.key_press(egui::Key::ArrowLeft);
        harness.run_steps(3);
        assert!(harness.get_by_label("Rectangle").is_focused());
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        assert!(harness.get_by_label("Rounded rectangle").is_focused());
        harness.key_press(egui::Key::Space);
        harness.run_steps(3);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::RoundedRectangle)
        );
        assert!(harness.query_by_label("Search shapes").is_none());

        harness.get_by_label("Shape library").click();
        harness.run_steps(4);
        harness.get_by_label("Off-page connector").click_accesskit();
        harness.run_steps(3);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::OffPageConnector)
        );
        assert_eq!(harness.state().doc().unwrap().doc.state_id(), before);
        harness.get_by_label("Shape library").click();
        harness.run_steps(4);
        assert_eq!(
            harness
                .get_by_label("Off-page connector")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        harness.get_by_label("Off-page connector").focus();
        harness.run_steps(12);
        let last = harness.get_by_label("Off-page connector").rect();
        let search = harness.get_by_label("Search shapes").rect();
        assert!(
            harness.ctx.content_rect().contains_rect(last) && last.top() >= search.bottom(),
            "focused tile is not visible: last={last:?}, search={search:?}"
        );
        assert!(harness.get_by_label("Off-page connector").is_focused());
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(harness.query_by_label("Search shapes").is_none());
        assert!(harness.get_by_label("Shape library").is_focused());
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Shape(ShapeKind::OffPageConnector)
        );
    }

    #[test]
    fn shape_library_keyboard_selection_does_not_edit_the_underlying_canvas() {
        let mut harness = harness();
        let before = harness.state().doc().unwrap().doc.workbook().clone();
        let state = harness.state().doc().unwrap().doc.state_id();
        harness.get_by_label("Shape library").focus();
        harness.run_steps(3);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        harness.get_by_label("Triangle").focus();
        harness.run_steps(3);
        harness.key_press(egui::Key::Space);
        harness.run_steps(4);
        let doc = harness.state().doc().unwrap();
        assert_eq!(doc.view.board_tool, BoardTool::Shape(ShapeKind::Triangle));
        assert_eq!(doc.doc.workbook(), &before);
        assert_eq!(doc.doc.state_id(), state);
    }

    #[test]
    fn shape_tiles_draw_every_actual_outline_and_detail_in_both_themes() {
        for dark in [false, true] {
            let mut harness =
                Harness::builder()
                    .with_size(vec2(1400.0, 300.0))
                    .build_ui(move |ui| {
                        shape_test_theme(ui.ctx(), dark);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for shape in ShapeKind::ALL {
                                shape_tile(
                                    ui,
                                    shape,
                                    shape_name(shape),
                                    shape == ShapeKind::Star,
                                    44.0,
                                    false,
                                );
                            }
                        });
                    });
            harness.run_steps(3);
            let palette = thinoda_ui::Palette::of(&harness.ctx);
            assert_eq!(palette.dark, dark);
            for shape in ShapeKind::ALL {
                let rect = harness.get_by_label(shape_name(shape)).rect();
                let icon = Rect::from_center_size(rect.center(), vec2(44.0 * 0.62, 44.0 * 0.52));
                let to_points = |outline: Vec<thinoda_core::Vec2>| {
                    outline
                        .into_iter()
                        .map(|p| icon.min + vec2(p.x * icon.width(), p.y * icon.height()))
                        .collect::<Vec<_>>()
                };
                let outline = to_points(shape.unit_outline());
                let color = if shape == ShapeKind::Star {
                    palette.accent
                } else {
                    palette.text
                };
                let find_path = |points: &[egui::Pos2], closed, fill| {
                    harness.output().shapes.iter().any(|clipped| {
                        matches!(&clipped.shape, egui::Shape::Path(path)
                            if path.closed == closed
                                && path.points == points
                                && path.fill == fill
                                && path.stroke.width == 1.5
                                && path.stroke.color == egui::epaint::ColorMode::Solid(color))
                    })
                };
                assert!(
                    find_path(&outline, true, Color32::TRANSPARENT),
                    "missing {shape:?} in dark={dark}"
                );
                for detail in shape.unit_details() {
                    let is_final_state = shape == ShapeKind::FinalState;
                    assert!(
                        find_path(
                            &to_points(detail),
                            is_final_state,
                            if is_final_state {
                                color
                            } else {
                                Color32::TRANSPARENT
                            },
                        ),
                        "missing {shape:?} detail in dark={dark}"
                    );
                }
                assert!(
                    harness.output().shapes.iter().any(|clipped| {
                        matches!(&clipped.shape, egui::Shape::Rect(tile)
                        if tile.rect == rect.shrink(0.5)
                            && tile.corner_radius.nw > 0
                            && tile.fill == if shape == ShapeKind::Star {
                                palette.accent_soft
                            } else {
                                palette.surface_alt
                            })
                    }),
                    "missing rounded tile for {shape:?} in dark={dark}"
                );
            }
        }
    }

    #[test]
    fn ellipse_shape_tiles_keep_transparent_consistent_outlines_on_hover() {
        for dark in [false, true] {
            for (shape, outlines) in [(ShapeKind::Ellipse, 1), (ShapeKind::DoubleEllipse, 2)] {
                for selected in [false, true] {
                    for hover in [false, true] {
                        let mut harness = Harness::builder()
                            .with_size(vec2(180.0, 180.0))
                            .build_ui(move |ui| {
                                shape_test_theme(ui.ctx(), dark);
                                shape_tile(ui, shape, shape_name(shape), selected, 44.0, false);
                            });
                        harness.run_steps(3);
                        let tile = harness.get_by_label(shape_name(shape)).rect();
                        if hover {
                            harness.event(egui::Event::PointerMoved(tile.center()));
                            harness.run_steps(3);
                        }
                        let palette = thinoda_ui::Palette::of(&harness.ctx);
                        let color = if selected {
                            palette.accent
                        } else {
                            palette.text
                        };
                        let paths: Vec<_> = harness
                            .output()
                            .shapes
                            .iter()
                            .filter_map(|clipped| match &clipped.shape {
                                egui::Shape::Path(path)
                                    if path.points.len() >= 48
                                        && path
                                            .points
                                            .iter()
                                            .all(|point| tile.contains(*point)) =>
                                {
                                    Some(path)
                                }
                                _ => None,
                            })
                            .collect();
                        assert_eq!(
                            paths.len(),
                            outlines,
                            "{shape:?} in dark={dark}, selected={selected}, hover={hover}"
                        );
                        assert_eq!(paths.iter().filter(|path| path.closed).count(), 1);
                        for path in paths {
                            assert_eq!(path.fill, Color32::TRANSPARENT);
                            assert_eq!(path.stroke.width, 1.5);
                            assert_eq!(path.stroke.color, egui::epaint::ColorMode::Solid(color));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shape_library_clamps_and_scrolls_in_short_narrow_windows() {
        fn painted_rectangles(shape: &egui::Shape, rectangles: &mut Vec<(Rect, Color32)>) {
            match shape {
                egui::Shape::Rect(rect) => rectangles.push((rect.rect, rect.fill)),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        painted_rectangles(shape, rectangles);
                    }
                }
                _ => {}
            }
        }

        for dark in [false, true] {
            for size in [
                vec2(320.0, 240.0),
                vec2(180.0, 120.0),
                vec2(106.0, 80.0),
                vec2(520.0, 180.0),
            ] {
                for collapsed in [false, true] {
                    let mut app = ThinodaApp::headless();
                    app.doc_mut().unwrap().view.dark = dark;
                    let mut harness = Harness::builder().with_size(size).build_ui_state(
                        move |ui, app: &mut ThinodaApp| {
                            shape_test_theme(ui.ctx(), dark);
                            expanded_toolbar(ui, app);
                        },
                        app,
                    );
                    harness.run_steps(4);
                    if collapsed {
                        harness.get_by_label("Collapse board toolbar").click();
                        harness.run_steps(3);
                    }
                    click_scrolled_into_view(&mut harness, "Shape library");
                    harness.run_steps(20);
                    let bounds = harness.ctx.content_rect();
                    assert!(
                        harness
                            .query_by_role_and_label(egui::Role::Menu, "Shape library")
                            .is_some()
                    );
                    let search = harness.get_by_label("Search shapes").rect();
                    let first = harness.get_by_label("Rectangle").rect();
                    let trigger = harness
                        .get_by_role_and_label(egui::Role::Button, "Shape library")
                        .rect();
                    let mut rectangles = Vec::new();
                    for clipped in &harness.output().shapes {
                        painted_rectangles(&clipped.shape, &mut rectangles);
                    }
                    let popup = rectangles
                        .iter()
                        .filter(|(rect, fill)| {
                            *fill == thinoda_ui::Palette::of(&harness.ctx).surface
                                && rect.contains_rect(search)
                                && rect.contains_rect(first)
                        })
                        .map(|(rect, _)| *rect)
                        .min_by(|a, b| {
                            (a.width() * a.height()).total_cmp(&(b.width() * b.height()))
                        })
                        .unwrap_or_else(|| {
                            panic!(
                                "popup frame enclosing search and first tile not found: \
                                 dark={dark} size={size:?} collapsed={collapsed} search={search:?} \
                                 first={first:?} surface={:?}, enclosing_search={:?}",
                                thinoda_ui::Palette::of(&harness.ctx).surface,
                                rectangles
                                    .iter()
                                    .filter(|(rect, _)| rect.contains_rect(search))
                                    .collect::<Vec<_>>(),
                            )
                        });
                    assert!(
                        bounds.contains_rect(popup)
                            && bounds.contains_rect(search)
                            && bounds.contains_rect(first),
                        "picker outside viewport: dark={dark} size={size:?} collapsed={collapsed}, \
                         bounds={bounds:?} popup={popup:?} search={search:?} first={first:?} trigger={trigger:?}"
                    );
                    harness.get_by_label("Off-page connector").scroll_to_me();
                    harness.run_steps(12);
                    let last = harness.get_by_label("Off-page connector").rect();
                    assert!(
                        bounds.contains_rect(last),
                        "last tile outside viewport: dark={dark} size={size:?} \
                         collapsed={collapsed}, bounds={bounds:?} last={last:?}"
                    );
                    harness.get_by_label("Off-page connector").click();
                    harness.run_steps(3);
                    assert_eq!(
                        harness.state().doc().unwrap().view.board_tool,
                        BoardTool::Shape(ShapeKind::OffPageConnector),
                        "last tile not clickable: dark={dark} size={size:?} collapsed={collapsed}"
                    );
                }
            }
        }
    }

    #[test]
    fn shape_library_scrollbar_does_not_cover_tile_hit_targets() {
        for size in [vec2(320.0, 240.0), vec2(180.0, 120.0)] {
            let mut harness = Harness::builder()
                .with_size(size)
                .build_ui_state(expanded_toolbar, ThinodaApp::headless());
            harness.run_steps(4);
            click_scrolled_into_view(&mut harness, "Shape library");
            harness.run_steps(8);
            let shape = ShapeKind::ALL
                .into_iter()
                .max_by(|a, b| {
                    harness
                        .get_by_label(shape_name(*a))
                        .rect()
                        .right()
                        .total_cmp(&harness.get_by_label(shape_name(*b)).rect().right())
                })
                .unwrap();
            harness.get_by_label(shape_name(shape)).scroll_to_me();
            harness.run_steps(12);
            let rect = harness.get_by_label(shape_name(shape)).rect();
            assert!(harness.ctx.content_rect().contains_rect(rect), "{rect:?}");
            click_point(
                &mut harness,
                egui::pos2(rect.right() - 1.0, rect.center().y),
            );
            assert_eq!(
                harness.state().doc().unwrap().view.board_tool,
                BoardTool::Shape(shape),
                "right edge of {shape:?} was not clickable at {size:?}"
            );
        }
    }

    #[test]
    fn shape_library_reflows_and_resets_scrolling_when_search_changes() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(4);
        let before = harness.state().doc().unwrap().doc.state_id();
        harness.get_by_label("Shape library").click();
        harness.run_steps(5);
        let wide_first = harness.get_by_label("Rectangle").rect();
        let sixth_shape = shape_name(ShapeKind::ALL[5]);
        let wide_sixth = harness.get_by_label(sixth_shape).rect();
        assert_eq!(wide_first.top(), wide_sixth.top());

        harness.set_size(vec2(180.0, 160.0));
        harness.run_steps(8);
        let bounds = harness.ctx.content_rect();
        let search = harness.get_by_label("Search shapes").rect();
        let first = harness.get_by_label("Rectangle").rect();
        let sixth = harness.get_by_label(sixth_shape).rect();
        assert!(
            bounds.contains_rect(search) && bounds.contains_rect(first),
            "search={search:?} first={first:?} bounds={bounds:?}"
        );
        assert!(
            sixth.top() > first.top(),
            "grid should have fewer columns: first={first:?}, sixth={sixth:?}, bounds={bounds:?}"
        );
        let below_first = ShapeKind::ALL
            .into_iter()
            .find(|shape| {
                let rect = harness.get_by_label(shape_name(*shape)).rect();
                rect.top() > first.top() && (rect.left() - first.left()).abs() < 1.0
            })
            .unwrap();
        harness.get_by_label("Rectangle").focus();
        harness.run_steps(3);
        harness.key_press(egui::Key::ArrowDown);
        harness.run_steps(3);
        assert!(harness.get_by_label(shape_name(below_first)).is_focused());
        let last_before = harness.get_by_label("Off-page connector").rect();
        harness.hover_at(first.center());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -1200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(15);
        let last_after = harness.get_by_label("Off-page connector").rect();
        assert!(
            last_after.top() < last_before.top() - 10.0,
            "wheel did not scroll grid: before={last_before:?}, after={last_after:?}"
        );

        harness.get_by_label("Search shapes").click();
        harness.run_steps(2);
        harness.get_by_label("Search shapes").type_text("rectangle");
        harness.run_steps(5);
        let first = harness.get_by_label("Rectangle").rect();
        assert!(bounds.contains_rect(first), "filtered result={first:?}");
        assert!(harness.query_by_label("Off-page connector").is_none());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Backspace);
        harness.run_steps(5);
        assert!(bounds.contains_rect(harness.get_by_label("Rectangle").rect()));
        assert!(harness.query_by_label("Off-page connector").is_some());

        harness.set_size(vec2(800.0, 800.0));
        harness.run_steps(8);
        assert_eq!(
            harness.get_by_label("Rectangle").rect().top(),
            harness.get_by_label("Ellipse").rect().top()
        );
        assert_eq!(harness.state().doc().unwrap().doc.state_id(), before);
    }

    #[test]
    fn shape_library_accepts_touch_taps_but_not_canceled_taps_or_swipes() {
        fn touch(
            harness: &mut Harness<'_, ThinodaApp>,
            phase: egui::TouchPhase,
            pos: egui::Pos2,
            pointer_pressed: Option<bool>,
        ) {
            harness.event(egui::Event::PointerMoved(pos));
            harness.event(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(1),
                phase,
                pos,
                force: None,
            });
            if let Some(pressed) = pointer_pressed {
                harness.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            harness.run_steps(1);
        }

        let mut harness = Harness::builder()
            .with_size(vec2(320.0, 240.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(4);
        let before = harness.state().doc().unwrap().doc.workbook().clone();
        let before_state = harness.state().doc().unwrap().doc.state_id();
        click_scrolled_into_view(&mut harness, "Shape library");
        harness.run_steps(4);

        let first = harness.get_by_label("Rectangle").rect().center();
        touch(&mut harness, egui::TouchPhase::Start, first, Some(true));
        touch(&mut harness, egui::TouchPhase::Cancel, first, Some(false));
        harness.run_steps(4);
        assert!(harness.query_by_label("Search shapes").is_some());
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Select
        );

        touch(&mut harness, egui::TouchPhase::Start, first, Some(true));
        let second = first + vec2(8.0, 0.0);
        for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
            harness.event(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(2),
                phase,
                pos: second,
                force: None,
            });
            harness.run_steps(1);
        }
        touch(&mut harness, egui::TouchPhase::End, first, Some(false));
        harness.run_steps(4);
        assert!(harness.query_by_label("Search shapes").is_some());
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Select
        );

        let start = harness.get_by_label("Triangle").rect().center();
        let last_before = harness.get_by_label("Off-page connector").rect();
        touch(&mut harness, egui::TouchPhase::Start, start, Some(true));
        for dy in [15.0, 45.0, 75.0] {
            touch(
                &mut harness,
                egui::TouchPhase::Move,
                start - vec2(0.0, dy),
                None,
            );
        }
        touch(
            &mut harness,
            egui::TouchPhase::End,
            start - vec2(0.0, 75.0),
            Some(false),
        );
        harness.run_steps(8);
        let last_after = harness.get_by_label("Off-page connector").rect();
        assert!(
            last_after.top() < last_before.top() - 10.0,
            "touch swipe did not scroll grid: before={last_before:?}, after={last_after:?}"
        );
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Select
        );

        harness.get_by_label("Off-page connector").scroll_to_me();
        harness.run_steps(12);
        let last = harness.get_by_label("Off-page connector").rect();
        assert!(harness.ctx.content_rect().contains_rect(last), "{last:?}");
        touch(
            &mut harness,
            egui::TouchPhase::Start,
            last.center(),
            Some(true),
        );
        touch(
            &mut harness,
            egui::TouchPhase::End,
            last.center(),
            Some(false),
        );
        harness.run_steps(4);
        let doc = harness.state().doc().unwrap();
        assert_eq!(
            doc.view.board_tool,
            BoardTool::Shape(ShapeKind::OffPageConnector)
        );
        assert_eq!(doc.doc.workbook(), &before);
        assert_eq!(doc.doc.state_id(), before_state);
    }

    #[cfg(feature = "gpu-tests")]
    #[test]
    fn shape_library_visual_previews() {
        let Some(directory) = std::env::var_os("THINODA_BOARD_VISUAL_DIR") else {
            return;
        };
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).expect("create shape library preview directory");
        for dark in [false, true] {
            for (size, width) in [
                (vec2(800.0, 600.0), "wide"),
                (vec2(320.0, 240.0), "compact"),
            ] {
                let mut app = ThinodaApp::headless();
                app.doc_mut().unwrap().view.dark = dark;
                app.doc_mut().unwrap().view.board_tool = BoardTool::Shape(ShapeKind::Star);
                let mut harness = Harness::builder().wgpu().with_size(size).build_ui_state(
                    move |ui, app: &mut ThinodaApp| {
                        shape_test_theme(ui.ctx(), dark);
                        expanded_toolbar(ui, app);
                    },
                    app,
                );
                harness.run_steps(4);
                click_scrolled_into_view(&mut harness, "Shape library");
                harness.run_steps(6);
                let theme = if dark { "dark" } else { "light" };
                harness
                    .render()
                    .expect("shape library render")
                    .save(directory.join(format!("shape-library-{theme}-{width}.png")))
                    .unwrap();
            }
        }
    }

    #[cfg(feature = "gpu-tests")]
    #[test]
    fn ink_context_visual_previews() {
        let Some(directory) = std::env::var_os("THINODA_BOARD_VISUAL_DIR") else {
            return;
        };
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).expect("create ink context preview directory");
        for dark in [false, true] {
            for (size, width) in [
                (vec2(800.0, 600.0), "wide"),
                (vec2(320.0, 240.0), "compact"),
            ] {
                let mut app = ThinodaApp::headless();
                app.doc_mut().unwrap().view.dark = dark;
                app.doc_mut().unwrap().view.board_tool = BoardTool::Pen;
                let mut harness = Harness::builder().wgpu().with_size(size).build_ui_state(
                    move |ui, app: &mut ThinodaApp| {
                        shape_test_theme(ui.ctx(), dark);
                        expanded_toolbar(ui, app);
                    },
                    app,
                );
                harness.run_steps(4);
                let theme = if dark { "dark" } else { "light" };
                for (control, name) in [("Ink color", "color"), ("Ink width", "width")] {
                    click_scrolled_into_view(&mut harness, control);
                    harness.run_steps(6);
                    harness
                        .render()
                        .expect("ink context render")
                        .save(directory.join(format!("ink-{name}-{theme}-{width}.png")))
                        .unwrap();
                    harness.key_press(egui::Key::Escape);
                    harness.run_steps(3);
                }
            }
        }
    }

    #[test]
    fn toolbar_exposes_ink_tools_and_selection_free_image_cards() {
        let mut harness = harness();
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .selection
            .clear();
        harness.run_steps(2);
        assert!(harness.state().command_available(&Cmd::BoardImage));
        assert!(harness.query_by_label("Image card").is_some());

        harness.get_by_label("Pen").click();
        harness.run_steps(5);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Pen
        );
        assert!(harness.query_by_label("Ink width").is_some());
        assert!(harness.query_by_label("Ink color").is_some());
        assert!(harness.query_by_label("Stroke type").is_some());

        click_scrolled_into_view(&mut harness, "Pixel eraser");
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::PixelEraser
        );
        assert!(harness.query_by_label("Eraser radius").is_some());
        assert!(harness.query_by_label("Lasso").is_some());
    }

    #[test]
    fn board_action_icons_use_the_same_tone_except_the_minimap() {
        for dark in [false, true] {
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 1000.0))
                .build_ui_state(
                    move |ui, app: &mut ThinodaApp| {
                        shape_test_theme(ui.ctx(), dark);
                        expanded_toolbar(ui, app);
                    },
                    ThinodaApp::headless(),
                );
            harness.run_steps(6);
            let icon_color = |label: &str, symbol: &str| {
                let button = harness.get_by_label(label).rect();
                harness
                    .output()
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.text() == symbol && button.contains(text.pos) =>
                        {
                            Some(text.fallback_color)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing icon for {label}"))
            };
            let action = ribbon::IconTone::Create.color(dark, false);
            assert_eq!(icon_color("Sticky note", icons::NOTE), action);
            assert_eq!(icon_color("Shape library", icons::BOARD_SHAPES), action);
            assert_eq!(icon_color("Insert table", icons::TABLE), action);
            assert_eq!(icon_color("Smart Objects", icons::SMART_OBJECTS), action);
            assert_eq!(icon_color("Image card", icons::IMAGE), action);
            assert_eq!(
                icon_color("Board minimap", icons::BOARD_MINIMAP),
                ribbon::IconTone::Neutral.color(dark, false)
            );
            assert_ne!(icon_color("Board minimap", icons::BOARD_MINIMAP), action);
        }
    }

    #[test]
    fn ink_options_overlay_keeps_the_canvas_and_toolbox_stationary() {
        let mut harness = harness();
        let canvas = harness.state().doc().unwrap().view.canvas_rect();
        let toolbar_id = egui::Id::unique("thinoda_board_toolbar");
        let toolbar = harness
            .ctx
            .memory(|memory| memory.area_rect(toolbar_id))
            .unwrap();
        let strip_id = egui::Id::unique(("thinoda_ink_options", egui::ViewportId::ROOT));
        for (label, tool, controls) in [
            (
                "Pen",
                BoardTool::Pen,
                &["Ink color", "Ink width", "Stroke type", "Opacity"][..],
            ),
            (
                "Highlighter",
                BoardTool::Highlighter,
                &["Ink color", "Ink width", "Stroke type", "Opacity"][..],
            ),
            (
                "Object eraser",
                BoardTool::ObjectEraser,
                &["Eraser radius"][..],
            ),
            (
                "Pixel eraser",
                BoardTool::PixelEraser,
                &["Eraser radius"][..],
            ),
        ] {
            click_scrolled_into_view(&mut harness, label);
            harness.run_steps(5);
            assert_eq!(harness.state().doc().unwrap().view.board_tool, tool);
            assert_eq!(harness.state().doc().unwrap().view.canvas_rect(), canvas);
            assert_eq!(
                harness.ctx.memory(|memory| memory.area_rect(toolbar_id)),
                Some(toolbar)
            );
            let strip = harness
                .ctx
                .memory(|memory| memory.area_rect(strip_id))
                .unwrap();
            assert!(canvas.contains_rect(strip));
            assert!(!toolbar.intersects(strip), "{label}: {toolbar:?} {strip:?}");
            for control in controls {
                assert!(
                    harness.query_by_label(control).is_some(),
                    "{label}: {control}"
                );
            }
            let before = harness.state().doc().unwrap().doc.workbook().clone();
            click_point(
                &mut harness,
                egui::pos2(strip.right() - 8.0, strip.top() + 5.0),
            );
            assert_eq!(harness.state().doc().unwrap().doc.workbook(), &before);
            assert!(
                !harness
                    .state()
                    .doc()
                    .unwrap()
                    .view
                    .has_pending_ink_gesture()
            );
        }
    }

    #[test]
    fn ink_popups_close_when_their_tool_sheet_or_document_changes() {
        for case in ["tool", "sheet", "instance", "document", "hidden"] {
            let mut harness = harness();
            click_scrolled_into_view(&mut harness, "Pen");
            harness.run_steps(5);
            harness.get_by_label("Ink width").click();
            harness.run_steps(4);
            let old = harness
                .ctx
                .data(|data| {
                    data.get_temp::<InkOptionsPopups>(ink_popup_slot(egui::ViewportId::ROOT))
                })
                .unwrap();
            assert!(
                old.ids
                    .iter()
                    .any(|id| egui::Popup::is_id_open(&harness.ctx, *id))
            );
            match case {
                "tool" => harness
                    .state_mut()
                    .doc_mut()
                    .unwrap()
                    .view
                    .set_board_tool(BoardTool::Highlighter),
                "sheet" => {
                    let doc = harness.state_mut().doc_mut().unwrap();
                    doc.doc
                        .add_sheet(thinoda_core::Sheet::new("Other", "Root"))
                        .unwrap();
                }
                "instance" => {
                    let doc = harness.state_mut().doc_mut().unwrap();
                    doc.doc.replace(doc.doc.workbook().clone());
                }
                "document" => {
                    let app = harness.state_mut();
                    app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
                    app.doc_mut().unwrap().view.set_board_tool(BoardTool::Pen);
                }
                "hidden" => harness.state_mut().mode = CenterMode::Outliner,
                _ => unreachable!(),
            }
            harness.run_steps(6);
            assert!(
                old.ids
                    .iter()
                    .all(|id| !egui::Popup::is_id_open(&harness.ctx, *id)),
                "old popup remains open after {case}"
            );
        }
    }

    #[test]
    fn ink_opacity_and_eraser_radius_remain_editable_for_each_tool() {
        for (tool, label, value) in [
            (BoardTool::Pen, "Opacity", 0.35),
            (BoardTool::Highlighter, "Opacity", 0.35),
            (BoardTool::ObjectEraser, "Eraser radius", 24.0),
            (BoardTool::PixelEraser, "Eraser radius", 24.0),
        ] {
            let mut app = ThinodaApp::headless();
            app.doc_mut().unwrap().view.board_tool = tool;
            let original = app.doc().unwrap().doc.workbook().clone();
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 800.0))
                .build_ui_state(expanded_toolbar, app);
            harness.run_steps(5);
            harness
                .get_by_role_and_label(egui::Role::Button, label)
                .click();
            harness.run_steps(4);
            let input = harness.get_by_role_and_label(egui::Role::SpinButton, label);
            input.click();
            harness.run_steps(2);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness
                .get_by_role_and_label(egui::Role::SpinButton, label)
                .type_text(&value.to_string());
            harness.key_press(egui::Key::Enter);
            harness.run_steps(4);
            let doc = harness.state().doc().unwrap();
            let actual = if label == "Opacity" {
                doc.view.ink_settings.opacity
            } else {
                doc.view.ink_settings.eraser_radius
            };
            assert_eq!(actual, value, "{tool:?}");
            assert_eq!(doc.doc.workbook(), &original);
        }
    }

    #[test]
    fn ink_options_label_is_translated_in_every_supported_language() {
        for language in i18n::Lang::ALL {
            let translation = i18n::t_in(language, "Ink options");
            assert!(!translation.is_empty(), "{language:?}");
            if language != i18n::Lang::En {
                assert_ne!(translation, "Ink options", "{language:?}");
            }
        }
    }

    #[test]
    fn tiny_canvas_hides_the_toolbox_only_while_an_overlay_is_open() {
        let mut harness = Harness::builder()
            .with_size(vec2(320.0, 170.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| app.draw(ui),
                ThinodaApp::headless(),
            );
        harness.run_steps(6);
        let toolbar_id = egui::Id::unique("thinoda_board_toolbar");
        let is_visible = |harness: &Harness<'_, ThinodaApp>| {
            harness.ctx.memory(|memory| {
                memory
                    .areas()
                    .visible_layer_ids()
                    .iter()
                    .any(|layer| layer.id == toolbar_id)
            })
        };
        let canvas = harness.state().doc().unwrap().view.canvas_rect();
        assert!(!board_toolbar_fits_below_context(canvas), "{canvas:?}");
        assert!(is_visible(&harness));
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .set_board_tool(BoardTool::Pen);
        harness.run_steps(6);
        assert_eq!(harness.state().doc().unwrap().view.canvas_rect(), canvas);
        assert!(!is_visible(&harness));
        assert!(harness.query_by_label("Ink color").is_some());
        assert!(
            harness
                .state()
                .command_available(&Cmd::BoardTool(BoardTool::Select))
        );
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .set_board_tool(BoardTool::Select);
        harness.run_steps(6);
        assert_eq!(harness.state().doc().unwrap().view.canvas_rect(), canvas);
        assert!(is_visible(&harness));
    }

    #[test]
    fn automatic_ink_color_tracks_canvas_background_without_overwriting_custom_color() {
        let mut app = ThinodaApp::headless();
        app.doc_mut().unwrap().view.board_tool = BoardTool::Pen;
        app.doc_mut().unwrap().view.dark = false;
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, app);
        harness.run_steps(3);
        assert_eq!(
            harness.state().doc().unwrap().view.ink_settings.color,
            Color::BLACK
        );
        harness.state_mut().doc_mut().unwrap().view.dark = true;
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.ink_settings.color,
            Color::WHITE
        );

        harness.get_by_label("Ink color").click();
        harness.run_steps(2);
        harness.get_by_label("Auto").click();
        harness.run_steps(2);
        let custom = Color::rgb(10, 200, 70);
        let view = &mut harness.state_mut().doc_mut().unwrap().view;
        view.ink_settings.color = custom;
        view.dark = false;
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.ink_settings.color,
            custom
        );
    }

    #[test]
    fn collapsed_toolbox_keeps_accessible_icons_without_painting_labels() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        let paints_label = |h: &Harness<'_, ThinodaApp>, label: &str| {
            h.output().shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == label)
            })
        };
        assert!(paints_label(&harness, "Sticky note"));
        harness.get_by_label("Collapse board toolbar").click();
        harness.run_steps(3);
        for label in ["Select tool", "Hand tool", "Sticky note", "Text card"] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
            assert!(!paints_label(&harness, label), "{label}");
        }
        harness.hover_at(harness.get_by_label("Sticky note").rect().center());
        harness.run_steps(90);
        assert!(paints_label(&harness, "Sticky note"), "icon tooltip");
        harness.event(egui::Event::PointerGone);
        harness.run_steps(3);
        harness.get_by_label("Sticky note").click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Sticky
        );
    }

    #[test]
    fn ink_context_controls_and_stroke_type_work_in_both_toolbox_states() {
        for collapsed in [false, true] {
            let mut app = ThinodaApp::headless();
            app.doc_mut().unwrap().view.board_tool = BoardTool::Pen;
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 1000.0))
                .build_ui_state(expanded_toolbar, app);
            harness.run_steps(3);
            if collapsed {
                harness.get_by_label("Collapse board toolbar").click();
                harness.run_steps(2);
            }
            for label in ["Ink color", "Ink width", "Stroke type", "Opacity"] {
                assert!(harness.query_by_label(label).is_some(), "{label}");
            }
            harness.get_by_label("Ink width").click();
            harness.run_steps(2);
            harness
                .get_by_role_and_label(egui::Role::SpinButton, "Ink width")
                .click();
            harness.run_steps(2);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness
                .get_by_role_and_label(egui::Role::SpinButton, "Ink width")
                .type_text("7.5");
            harness.key_press(egui::Key::Enter);
            harness.run_steps(3);
            assert_eq!(harness.state().doc().unwrap().view.ink_settings.width, 7.5);
            harness.key_press(egui::Key::Escape);
            harness.run_steps(2);
            harness.get_by_label("Stroke type").click();
            harness.run_steps(2);
            harness
                .query_all_by_label("Highlighter")
                .min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
                .unwrap()
                .click();
            harness.run_steps(3);
            assert_eq!(
                harness.state().doc().unwrap().view.board_tool,
                BoardTool::Highlighter
            );
            harness.get_by_label("Ink color").click();
            harness.run_steps(2);
            harness.get_by_label("Auto").click();
            harness.run_steps(2);
            assert!(harness.query_all_by_label("Ink color").count() >= 2);
            harness.key_press(egui::Key::Escape);
            harness.run_steps(2);
            assert_eq!(
                harness.state().doc().unwrap().view.board_tool,
                BoardTool::Highlighter
            );
        }
    }

    #[test]
    fn ink_context_palette_and_width_presets_are_keyboard_accessible() {
        for dark in [false, true] {
            for collapsed in [false, true] {
                let mut app = ThinodaApp::headless();
                let doc = app.doc_mut().unwrap();
                doc.view.board_tool = BoardTool::Pen;
                doc.view.dark = dark;
                doc.view.ink_settings.opacity = 0.4;
                let before = doc.doc.workbook().clone();
                let state = doc.doc.state_id();
                let mut harness = Harness::builder()
                    .with_size(vec2(800.0, 800.0))
                    .build_ui_state(
                        move |ui, app: &mut ThinodaApp| {
                            shape_test_theme(ui.ctx(), dark);
                            expanded_toolbar(ui, app);
                        },
                        app,
                    );
                harness.run_steps(3);
                if collapsed {
                    harness.get_by_label("Collapse board toolbar").click();
                    harness.run_steps(3);
                }
                harness
                    .get_by_role_and_label(egui::Role::Button, "Ink color")
                    .click();
                harness.run_steps(3);
                let blue = harness.get_by_role_and_label(egui::Role::ColorWell, "#2E7CF6");
                blue.focus();
                harness.run_steps(2);
                harness.key_press(egui::Key::Space);
                harness.run_steps(3);
                let doc = harness.state().doc().unwrap();
                assert_eq!(doc.view.ink_settings.color, Color::rgb(0x2e, 0x7c, 0xf6));
                assert_eq!(doc.view.ink_settings.opacity, 0.4);
                assert_eq!(doc.doc.workbook(), &before);
                assert_eq!(doc.doc.state_id(), state);
                assert_eq!(
                    harness
                        .get_by_role_and_label(egui::Role::ColorWell, "#2E7CF6")
                        .accesskit_node()
                        .toggled(),
                    Some(egui::accesskit::Toggled::True)
                );
                harness.key_press(egui::Key::Escape);
                harness.run_steps(2);
                harness
                    .get_by_role_and_label(egui::Role::Button, "Ink width")
                    .click();
                harness.run_steps(3);
                let wide = harness.get_by_role_and_label(egui::Role::Button, "Ink width: 8");
                wide.focus();
                harness.run_steps(2);
                harness.key_press(egui::Key::Enter);
                harness.run_steps(3);
                let doc = harness.state().doc().unwrap();
                assert_eq!(doc.view.ink_settings.width, 8.0);
                assert_eq!(doc.doc.workbook(), &before);
                assert_eq!(doc.doc.state_id(), state);
                assert_eq!(
                    harness
                        .get_by_role_and_label(egui::Role::Button, "Ink width: 8")
                        .accesskit_node()
                        .toggled(),
                    Some(egui::accesskit::Toggled::True)
                );
            }
        }
    }

    #[test]
    fn ink_palette_preserves_alpha_and_can_return_to_automatic_color() {
        let mut app = ThinodaApp::headless();
        let view = &mut app.doc_mut().unwrap().view;
        view.board_tool = BoardTool::Pen;
        view.ink_settings.color = Color::rgba(100, 120, 140, 96);
        view.ink_settings.opacity = 0.6;
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, app);
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Ink color")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::ColorWell, "#2E7CF6")
            .click();
        harness.run_steps(3);
        let doc = harness.state().doc().unwrap();
        assert_eq!(
            doc.view.ink_settings.color,
            Color::rgba(0x2e, 0x7c, 0xf6, 96)
        );
        assert_eq!(doc.view.ink_settings.opacity, 0.6);
        assert_eq!(
            harness
                .get_by_role_and_label(egui::Role::ColorWell, "#2E7CF6")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        harness.get_by_label("Auto").click();
        harness.run_steps(3);
        let doc = harness.state().doc().unwrap();
        let sheet = doc.doc.sheet();
        let background =
            thinoda_core::theme::Theme::for_settings(&sheet.theme).background(&sheet.theme, false);
        assert_eq!(
            doc.view.ink_settings.color,
            Color::highest_contrast_on(background)
        );
    }

    #[test]
    fn ink_palette_fits_a_tall_window_without_clipping_swatches() {
        let mut app = ThinodaApp::headless();
        app.doc_mut().unwrap().view.board_tool = BoardTool::Pen;
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 600.0))
            .build_ui_state(expanded_toolbar, app);
        harness.run_steps(4);
        harness.get_by_label("Ink color").click();
        harness.run_steps(12);
        for color in crate::ui::SWATCHES {
            let label = format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b());
            let rect = harness
                .get_by_role_and_label(egui::Role::ColorWell, &label)
                .rect()
                .shrink(2.0);
            assert!(
                harness.output().shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(painted)
                        if painted.rect == rect
                            && painted.fill == color
                            && shape.clip_rect.contains_rect(rect))
                }),
                "swatch {label} is clipped despite the available space"
            );
        }
    }

    #[test]
    fn ink_context_palettes_scroll_in_short_narrow_windows() {
        for dark in [false, true] {
            for collapsed in [false, true] {
                for size in [vec2(320.0, 240.0), vec2(180.0, 120.0)] {
                    let mut app = ThinodaApp::headless();
                    app.doc_mut().unwrap().view.board_tool = BoardTool::Pen;
                    app.doc_mut().unwrap().view.dark = dark;
                    let mut harness = Harness::builder().with_size(size).build_ui_state(
                        move |ui, app: &mut ThinodaApp| {
                            shape_test_theme(ui.ctx(), dark);
                            expanded_toolbar(ui, app);
                        },
                        app,
                    );
                    harness.run_steps(4);
                    if collapsed {
                        harness.get_by_label("Collapse board toolbar").click();
                        harness.run_steps(3);
                    }
                    click_scrolled_into_view(&mut harness, "Ink color");
                    harness
                        .get_by_role_and_label(egui::Role::ColorWell, "#FFFFFF")
                        .scroll_to_me();
                    harness.run_steps(12);
                    let color = harness.get_by_role_and_label(egui::Role::ColorWell, "#FFFFFF");
                    assert!(
                        harness.ctx.content_rect().contains_rect(color.rect()),
                        "palette color outside viewport: dark={dark} collapsed={collapsed} size={size:?}"
                    );
                    color.click();
                    harness.run_steps(3);
                    assert_eq!(
                        harness.state().doc().unwrap().view.ink_settings.color,
                        Color::WHITE,
                        "palette color not activated: dark={dark} collapsed={collapsed} size={size:?}"
                    );
                    let target = crate::ui::SWATCHES
                        .iter()
                        .copied()
                        .max_by(|a, b| {
                            let label =
                                |c: &Color32| format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                            harness
                                .get_by_role_and_label(egui::Role::ColorWell, &label(a))
                                .rect()
                                .right()
                                .total_cmp(
                                    &harness
                                        .get_by_role_and_label(egui::Role::ColorWell, &label(b))
                                        .rect()
                                        .right(),
                                )
                        })
                        .unwrap();
                    let label = format!("#{:02X}{:02X}{:02X}", target.r(), target.g(), target.b());
                    harness
                        .get_by_role_and_label(egui::Role::ColorWell, &label)
                        .scroll_to_me();
                    harness.run_steps(12);
                    let rect = harness
                        .get_by_role_and_label(egui::Role::ColorWell, &label)
                        .rect();
                    assert!(harness.ctx.content_rect().contains_rect(rect), "{rect:?}");
                    let other = crate::ui::SWATCHES
                        .iter()
                        .find(|color| **color != target)
                        .unwrap();
                    harness
                        .state_mut()
                        .doc_mut()
                        .unwrap()
                        .view
                        .ink_settings
                        .color = Color::rgb(other.r(), other.g(), other.b());
                    click_point(
                        &mut harness,
                        egui::pos2(rect.right() - 1.0, rect.center().y),
                    );
                    assert_eq!(
                        harness.state().doc().unwrap().view.ink_settings.color,
                        Color::rgb(target.r(), target.g(), target.b()),
                        "palette color edge not activated: dark={dark} collapsed={collapsed} size={size:?}"
                    );
                    harness.key_press(egui::Key::Escape);
                    harness.run_steps(3);
                    click_scrolled_into_view(&mut harness, "Ink width");
                    harness
                        .get_by_role_and_label(egui::Role::Button, "Ink width: 16")
                        .scroll_to_me();
                    harness.run_steps(12);
                    let width = harness.get_by_role_and_label(egui::Role::Button, "Ink width: 16");
                    assert!(
                        harness.ctx.content_rect().contains_rect(width.rect()),
                        "width preset outside viewport: dark={dark} collapsed={collapsed} size={size:?}"
                    );
                    width.click();
                    harness.run_steps(3);
                    assert_eq!(harness.state().doc().unwrap().view.ink_settings.width, 16.0);
                }
            }
        }
    }

    #[test]
    fn collapsed_tools_support_keyboard_focus_and_activation() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        harness.get_by_label("Collapse board toolbar").focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Space);
        harness.run_steps(3);
        harness.get_by_label("Select tool").focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        assert!(harness.get_by_label("Hand tool").is_focused());
        harness.key_press(egui::Key::Enter);
        harness.run_steps(2);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Hand
        );
    }

    #[test]
    fn toolbox_uses_available_height_before_scrolling() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 800.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(4);
        let last = harness.get_by_label("Layers").rect();
        assert!(
            harness.ctx.content_rect().contains_rect(last),
            "last tool should fit without scrolling: {last:?}"
        );
        harness.get_by_label("Layers").click();
        harness.run_steps(2);
        assert!(harness.state().doc().unwrap().show_layers);
    }

    #[test]
    fn toolbox_reserves_space_for_a_context_strip() {
        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 500.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        let toolbar = harness
            .ctx
            .memory(|memory| memory.area_rect(egui::Id::unique("thinoda_board_toolbar")))
            .unwrap();
        assert!(
            toolbar.top() - harness.ctx.content_rect().top() >= CONTEXT_STRIP_HEIGHT,
            "context strip would overlap the toolbox: {toolbar:?}"
        );
    }

    #[test]
    fn toolbox_avoids_editing_toolbar_in_a_narrow_window() {
        let mut app = ThinodaApp::headless();
        app.new_doc(thinoda_core::templates::instantiate("kanban-board"));
        let mut harness = Harness::builder()
            .with_size(vec2(700.0, 500.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        harness.get_by_label("Expand board toolbar").click();
        harness.run_steps(3);
        let (board, editing) = harness.ctx.memory(|memory| {
            (
                memory.area_rect(egui::Id::unique("thinoda_board_toolbar")),
                memory.area_rect(egui::Id::unique("thinoda_editing_toolbar")),
            )
        });
        assert!(editing.is_none(), "the legacy insert toolbar is removed");
        assert!(
            harness
                .state()
                .doc()
                .unwrap()
                .view
                .canvas_rect()
                .contains_rect(board.unwrap())
        );
        harness.get_by_label("Sticky note").click();
        harness.run_steps(3);
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Sticky,
            "board tools remain clickable in a narrow window"
        );
    }

    #[test]
    fn selected_card_toolbar_does_not_cover_board_tools() {
        for collapsed in [false, true] {
            let mut app = ThinodaApp::headless();
            app.new_doc(thinoda_core::templates::instantiate("kanban-board"));
            let mut harness = Harness::builder()
                .with_size(vec2(1200.0, 900.0))
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            harness.run_steps(5);
            if !collapsed {
                harness.get_by_label("Expand board toolbar").click();
                harness.run_steps(3);
            }
            let (board, topic) = harness.ctx.memory(|memory| {
                (
                    memory.area_rect(egui::Id::unique("thinoda_board_toolbar")),
                    memory.area_rect(format_menu::area_id(&harness.ctx)),
                )
            });
            let (board, topic) = (board.unwrap(), topic.unwrap());
            assert!(
                !board.intersects(topic),
                "toolbars overlap when collapsed={collapsed}: board={board:?}, topic={topic:?}"
            );
            harness.get_by_label("Sticky note").click();
            harness.run_steps(3);
            assert_eq!(
                harness.state().doc().unwrap().view.board_tool,
                BoardTool::Sticky,
                "the selected-card toolbar must not intercept board-tool clicks"
            );
        }
    }

    #[test]
    fn narrow_toolbar_keeps_a_fitting_topic_toolbar_available() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("kanban-board"));
        let mut harness = Harness::builder()
            .with_size(vec2(700.0, 500.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        let topic_id = format_menu::area_id(&harness.ctx);
        let (board, topic, visible) = harness.ctx.memory(|memory| {
            (
                memory.area_rect(egui::Id::unique("thinoda_board_toolbar")),
                memory.area_rect(topic_id),
                memory
                    .areas()
                    .visible_layer_ids()
                    .iter()
                    .any(|layer| layer.id == topic_id),
            )
        });
        assert!(
            visible,
            "a fitting selected-topic toolbar must remain available"
        );
        assert!(!board.unwrap().intersects(topic.unwrap()));
    }

    #[test]
    fn selected_card_toolbar_keeps_board_frame_titles_visible() {
        for collapsed in [false, true] {
            let mut app = ThinodaApp::headless();
            app.new_doc(thinoda_core::templates::instantiate("kanban-board"));
            let mut harness = Harness::builder()
                .with_size(vec2(1200.0, 900.0))
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            harness.run_steps(5);
            if !collapsed {
                harness.get_by_label("Expand board toolbar").click();
                harness.run_steps(3);
            }

            let topic_id = format_menu::area_id(&harness.ctx);
            let (toolbar, visible) = harness.ctx.memory(|memory| {
                (
                    memory.area_rect(topic_id),
                    memory
                        .areas()
                        .visible_layer_ids()
                        .iter()
                        .any(|layer| layer.id == topic_id),
                )
            });
            assert!(visible, "the selected-card toolbar should remain available");
            let toolbar = toolbar.unwrap();
            let doc = harness.state().doc().unwrap();
            let origin = doc.view.canvas_rect().center() + doc.view.offset;
            let zoom = doc.view.zoom;
            for zone in &doc.doc.sheet().zones {
                let min = origin + vec2(zone.frame.min.x, zone.frame.min.y) * zoom;
                let max = origin + vec2(zone.frame.max().x, zone.frame.max().y) * zoom;
                let title = Rect::from_min_max(min, egui::pos2(max.x, (min.y + 24.0).min(max.y)));
                assert!(
                    !toolbar.intersects(title),
                    "selected-card toolbar obscures the {} frame title when collapsed={collapsed}: {toolbar:?}, {title:?}",
                    zone.name
                );
            }
        }
    }

    fn visible_topic_toolbar(harness: &Harness<'_, ThinodaApp>) -> Option<Rect> {
        let id = format_menu::area_id(&harness.ctx);
        harness.ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .iter()
                .any(|layer| layer.id == id)
                .then(|| memory.area_rect(id))
                .flatten()
        })
    }

    #[test]
    fn affinity_toolbar_never_paints_over_cards_during_initial_layout() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("affinity-diagram"));
        let mut harness = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        let mut painted = false;
        for _ in 0..8 {
            harness.step();
            let Some(toolbar) = visible_topic_toolbar(&harness) else {
                continue;
            };
            if !harness.output().shapes.iter().any(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Text(text)
                        if text.galley.job.text == icons::SUBTOPIC
                            && toolbar.expand(2.0).contains(text.pos)
                )
            }) {
                continue;
            }
            painted = true;
            let doc = harness.state_mut().doc_mut().unwrap();
            let layout = doc.view.layout_for(&doc.doc);
            let sheet = doc.doc.sheet();
            let canvas = doc.view.canvas_rect();
            let origin = canvas.center() + doc.view.offset;
            for item in &thinoda_core::scene::build_scene(sheet, &layout).items {
                let thinoda_core::SceneId::Topic(id) = item.id else {
                    continue;
                };
                if sheet.topic(id).is_none_or(|topic| topic.card.is_none()) {
                    continue;
                }
                if let Some(bounds) = item.visible_bounds() {
                    let visible = Rect::from_min_max(
                        origin + vec2(bounds.min.x, bounds.min.y) * doc.view.zoom,
                        origin + vec2(bounds.max().x, bounds.max().y) * doc.view.zoom,
                    )
                    .intersect(canvas);
                    assert!(
                        !visible.is_positive() || !toolbar.intersects(visible),
                        "the first painted toolbar covers a card: {toolbar:?}, {visible:?}"
                    );
                }
            }
        }
        assert!(
            painted,
            "a safely placed toolbar should eventually be painted"
        );
    }

    #[test]
    fn affinity_heading_toolbar_does_not_cover_starter_cards() {
        for (collapsed, ai_enabled, ppp) in [
            (false, true, 1.0),
            (true, true, 2.0),
            (false, false, 2.0),
            (true, false, 1.0),
        ] {
            let mut app = ThinodaApp::headless();
            app.settings.ai.enabled = ai_enabled;
            app.new_doc(thinoda_core::templates::instantiate("affinity-diagram"));
            let mut harness = Harness::builder()
                .with_size(vec2(1200.0, 900.0))
                .with_pixels_per_point(ppp)
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            harness.run_steps(5);
            if !collapsed {
                harness.get_by_label("Expand board toolbar").click();
                harness.run_steps(3);
            }

            // Put the selected heading near the top and the starter notes just
            // below the frame titles, as in the Windows preview.
            {
                let doc = harness.state_mut().doc_mut().unwrap();
                let canvas = doc.view.canvas_rect();
                doc.view.zoom = 0.5;
                doc.view.offset = canvas.left_top() + vec2(120.0, 70.0) - canvas.center();
            }
            harness.run_steps(5);

            let toolbar = visible_topic_toolbar(&harness).expect("topic actions should fit");
            let board = harness
                .ctx
                .memory(|memory| memory.area_rect(egui::Id::unique("thinoda_board_toolbar")))
                .unwrap();
            assert!(!toolbar.intersects(board));
            assert!(
                harness
                    .ctx
                    .memory(|memory| memory.area_rect(egui::Id::unique("thinoda_editing_toolbar")))
                    .is_none(),
                "selected-topic actions replace the legacy insert toolbar"
            );
            let heading = {
                let doc = harness.state_mut().doc_mut().unwrap();
                let heading = doc.view.primary().unwrap();
                assert_eq!(
                    doc.doc.sheet().topic(heading).unwrap().title,
                    "Group related ideas, then name each theme"
                );
                let layout = doc.view.layout_for(&doc.doc);
                let sheet = doc.doc.sheet();
                let scene = thinoda_core::scene::build_scene(sheet, &layout);
                let canvas = doc.view.canvas_rect();
                let origin = canvas.center() + doc.view.offset;
                let zoom = doc.view.zoom;
                assert!(canvas.contains_rect(toolbar));
                let mut visible_stickies = 0;
                for item in &scene.items {
                    let thinoda_core::SceneId::Topic(id) = item.id else {
                        continue;
                    };
                    let Some(card) = sheet.topic(id).and_then(|topic| topic.card) else {
                        continue;
                    };
                    let Some(bounds) = item.visible_bounds() else {
                        continue;
                    };
                    let max = bounds.max();
                    let visible = Rect::from_min_max(
                        origin + vec2(bounds.min.x, bounds.min.y) * zoom,
                        origin + vec2(max.x, max.y) * zoom,
                    )
                    .intersect(canvas);
                    if visible.is_positive() {
                        if card.kind == CardKind::Sticky {
                            visible_stickies += 1;
                        }
                        assert!(
                            !toolbar.intersects(visible.expand(0.5)),
                            "toolbar obscures card {id:?} when collapsed={collapsed}, ai={ai_enabled}, ppp={ppp}: {toolbar:?}, {visible:?}"
                        );
                    }
                }
                assert_eq!(visible_stickies, 4, "the starter notes must be visible");
                for zone in &sheet.zones {
                    let min = origin + vec2(zone.frame.min.x, zone.frame.min.y) * zoom;
                    let max = origin + vec2(zone.frame.max().x, zone.frame.max().y) * zoom;
                    let title =
                        Rect::from_min_max(min, egui::pos2(max.x, (min.y + 24.0).min(max.y)));
                    assert!(
                        !toolbar.intersects(title),
                        "toolbar obscures frame title {}: {toolbar:?}, {title:?}",
                        zone.name
                    );
                }
                heading
            };
            harness.get_by_label("Toggle to-do").click();
            harness.run_steps(3);
            assert_eq!(
                harness
                    .state()
                    .doc()
                    .unwrap()
                    .doc
                    .sheet()
                    .topic(heading)
                    .unwrap()
                    .todo,
                Some(false),
                "the selected topic action remains clickable"
            );
            harness.get_by_label("Sticky note").click();
            harness.run_steps(3);
            assert_eq!(
                harness.state().doc().unwrap().view.board_tool,
                BoardTool::Sticky,
                "the board toolbox remains clickable"
            );
        }
    }

    #[test]
    fn board_toolbar_card_obstacles_respect_rotation_zoom_and_clipping() {
        let mut sheet = thinoda_core::Sheet::new("Board", "");
        sheet.root_mode = thinoda_core::SheetRootMode::Hidden;
        let mut card = Card::new(CardKind::Sticky, Vec2::new(120.0, 40.0));
        card.rotation = 90.0;
        let id = sheet.add_card("Visible", Vec2::ZERO, card).unwrap();
        sheet
            .create_zone(
                "Clipped",
                vec![id],
                BoardRect::from_min_size(Vec2::new(-10.0, -100.0), Vec2::new(110.0, 200.0)),
            )
            .unwrap();
        sheet.zones[0].clip = true;
        sheet
            .add_card("Offscreen", Vec2::new(10_000.0, 10_000.0), card)
            .unwrap();
        let layout = thinoda_core::layout_sheet(&sheet, &thinoda_core::ApproxMeasure, false);
        let canvas = Rect::from_min_max(egui::pos2(190.0, 80.0), egui::pos2(260.0, 180.0));
        let obstacles =
            crate::ui::board_card_obstacles(&sheet, &layout, egui::pos2(200.0, 150.0), 2.0, canvas);
        assert_eq!(obstacles.len(), 1);
        let actual = obstacles[0];
        for (value, expected) in [
            (actual.left(), 190.0),
            (actual.right(), 240.0),
            (actual.top(), 80.0),
            (actual.bottom(), 180.0),
        ] {
            assert!((value - expected).abs() < 0.001, "{actual:?}");
        }
    }

    #[test]
    fn selected_rotated_card_toolbar_stays_outside_its_painted_bounds() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
        let selected = {
            let doc = app.doc_mut().unwrap();
            let selected = doc
                .doc
                .edit_sheet("Rotated card", |sheet| {
                    let mut card = Card::new(CardKind::Sticky, Vec2::new(120.0, 40.0));
                    card.rotation = 90.0;
                    sheet
                        .add_card("Selected", Vec2::ZERO, card)
                        .map_err(thinoda_core::EditError::Invalid)
                })
                .unwrap();
            doc.view.select_only(selected);
            selected
        };
        let mut harness = Harness::builder()
            .with_size(vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        {
            let doc = harness.state_mut().doc_mut().unwrap();
            doc.view.zoom = 1.5;
            doc.view.offset = egui::Vec2::ZERO;
        }
        harness.run_steps(5);
        let toolbar = visible_topic_toolbar(&harness).expect("topic actions should fit");
        let doc = harness.state_mut().doc_mut().unwrap();
        let layout = doc.view.layout_for(&doc.doc);
        let scene = thinoda_core::scene::build_scene(doc.doc.sheet(), &layout);
        let bounds = scene
            .item(thinoda_core::SceneId::Topic(selected))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let origin = doc.view.canvas_rect().center() + doc.view.offset;
        let max = bounds.max();
        let screen = Rect::from_min_max(
            origin + vec2(bounds.min.x, bounds.min.y) * doc.view.zoom,
            origin + vec2(max.x, max.y) * doc.view.zoom,
        );
        assert!(
            !toolbar.intersects(screen),
            "toolbar covers the rotated selected card: {toolbar:?}, {screen:?}"
        );
    }

    #[test]
    fn selected_card_toolbar_keeps_multiline_frame_titles_visible() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
        let name = "FIRST title line\nSECOND title line\nTHIRD title line\nFOURTH title line\nFIFTH title line\nSIXTH title line";
        {
            let doc = app.doc_mut().unwrap();
            let selected = doc
                .doc
                .edit_sheet("Card and multiline frame", |sheet| {
                    let selected = sheet
                        .add_card(
                            "Selected",
                            Vec2::ZERO,
                            Card::new(CardKind::Sticky, Vec2::new(120.0, 60.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    sheet
                        .create_board_frame(
                            name,
                            BoardRect::from_min_size(
                                Vec2::new(-80.0, -120.0),
                                Vec2::new(400.0, 200.0),
                            ),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    Ok(selected)
                })
                .unwrap();
            doc.view.select_only(selected);
        }
        let mut harness = Harness::builder()
            .with_size(vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        {
            let doc = harness.state_mut().doc_mut().unwrap();
            doc.view.zoom = 1.0;
            doc.view.offset = egui::Vec2::ZERO;
        }
        harness.run_steps(5);

        let toolbar = visible_topic_toolbar(&harness).expect("topic actions should fit");
        let doc = harness.state().doc().unwrap();
        let canvas = doc.view.canvas_rect();
        let origin = canvas.center() + doc.view.offset;
        let zone = &doc.doc.sheet().zones[0];
        let frame = Rect::from_min_size(
            origin + vec2(zone.frame.min.x, zone.frame.min.y) * doc.view.zoom,
            vec2(zone.frame.size.x, zone.frame.size.y) * doc.view.zoom,
        );
        let title_size = harness.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    name.to_owned(),
                    egui::FontId::proportional(12.0),
                    Color32::WHITE,
                )
                .size()
        });
        let title = Rect::from_min_size(frame.left_top() + vec2(8.0, 6.0), title_size)
            .intersect(frame.shrink(4.0))
            .intersect(canvas);
        assert!(title.height() > 24.0, "test requires a multiline title");
        let topic = doc.view.selected_topic_rect(&doc.doc).unwrap();
        let legacy = Rect::from_min_size(
            egui::pos2(
                topic.center().x - toolbar.width() * 0.5,
                topic.top() - 12.0 - toolbar.height(),
            ),
            toolbar.size(),
        );
        assert!(legacy.intersects(title), "test must reproduce the overlap");
        assert!(!toolbar.intersects(title), "{toolbar:?}, {title:?}");
    }

    #[test]
    fn dense_board_search_finds_sideways_space_with_many_obstacles() {
        let available = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(500.0, 300.0));
        let desired = Rect::from_min_size(egui::pos2(200.0, 120.0), vec2(100.0, 30.0));
        let obstacles: Vec<_> = (0..10_000)
            .map(|index| {
                let offset = index as f32 * 0.001;
                Rect::from_min_max(
                    egui::pos2(180.0 + offset, 0.0),
                    egui::pos2(320.0 + offset, 300.0),
                )
            })
            .collect();
        let result = crate::ui::nearest_clear_toolbar_rect(desired, available, &obstacles, 1.0)
            .expect("there is room beside the blocked column");
        assert!(available.contains_rect(result));
        assert_ne!(result.left(), desired.left());
        assert!(
            obstacles
                .iter()
                .all(|obstacle| !result.intersects(*obstacle))
        );
        assert!(
            crate::ui::nearest_clear_toolbar_rect(desired, available, &[available], 1.0).is_none()
        );
    }

    #[test]
    fn toolbar_search_matches_exhaustive_geometry_on_small_boards() {
        fn next(seed: &mut u64, limit: u32) -> u32 {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((*seed >> 32) as u32) % limit
        }
        fn overlaps(a: Rect, b: Rect) -> bool {
            a.left() < b.right()
                && a.right() > b.left()
                && a.top() < b.bottom()
                && a.bottom() > b.top()
        }

        let mut seed = 0x7468696e6f6461;
        for case in 0..2_000 {
            let width = next(&mut seed, 16) + 5;
            let height = next(&mut seed, 16) + 5;
            let available =
                Rect::from_min_size(egui::Pos2::ZERO, vec2(width as f32, height as f32));
            let size = vec2(
                (next(&mut seed, width) + 1) as f32,
                (next(&mut seed, height) + 1) as f32,
            );
            let desired = Rect::from_min_size(
                egui::pos2(
                    next(&mut seed, width + 20) as f32 - 10.0,
                    next(&mut seed, height + 20) as f32 - 10.0,
                ),
                size,
            );
            let clearance = next(&mut seed, 5) as f32 * 0.5;
            let count = next(&mut seed, 8);
            let obstacles: Vec<_> = (0..count)
                .map(|_| {
                    Rect::from_min_size(
                        egui::pos2(
                            next(&mut seed, width + 10) as f32 - 5.0,
                            next(&mut seed, height + 10) as f32 - 5.0,
                        ),
                        vec2(
                            (next(&mut seed, 12) + 1) as f32,
                            (next(&mut seed, 12) + 1) as f32,
                        ),
                    )
                })
                .collect();
            let max = available.max - size;
            let target = egui::pos2(
                desired.left().clamp(available.left(), max.x),
                desired.top().clamp(available.top(), max.y),
            );
            let mut xs = vec![available.left(), max.x, target.x];
            let mut ys = vec![available.top(), max.y, target.y];
            for obstacle in &obstacles {
                let blocked = Rect::from_min_max(
                    obstacle.min - size - vec2(clearance, clearance),
                    obstacle.max + vec2(clearance, clearance),
                );
                xs.extend(
                    [blocked.left(), blocked.right()]
                        .into_iter()
                        .filter(|x| available.left() <= *x && *x <= max.x),
                );
                ys.extend(
                    [blocked.top(), blocked.bottom()]
                        .into_iter()
                        .filter(|y| available.top() <= *y && *y <= max.y),
                );
            }
            let expected = xs
                .iter()
                .flat_map(|x| ys.iter().map(move |y| egui::pos2(*x, *y)))
                .map(|position| Rect::from_min_size(position, size))
                .filter(|rect| {
                    obstacles
                        .iter()
                        .all(|obstacle| !overlaps(*rect, obstacle.expand(clearance)))
                })
                .map(|rect| (rect.min - target).length_sq())
                .min_by(f32::total_cmp);
            let actual =
                crate::ui::nearest_clear_toolbar_rect(desired, available, &obstacles, clearance);
            assert_eq!(
                actual.is_some(),
                expected.is_some(),
                "case {case}: {desired:?}, {available:?}, {obstacles:?}, {clearance}"
            );
            if let (Some(rect), Some(distance)) = (actual, expected) {
                assert!(available.contains_rect(rect), "case {case}: {rect:?}");
                assert!(
                    obstacles
                        .iter()
                        .all(|obstacle| !overlaps(rect, obstacle.expand(clearance))),
                    "case {case}: {rect:?}, {obstacles:?}, {clearance}"
                );
                assert!(
                    ((rect.min - target).length_sq() - distance).abs() < 0.001,
                    "case {case}: {rect:?}, expected distance {distance}"
                );
            }
        }
    }

    #[test]
    fn dense_board_hides_only_the_toolbar_until_space_returns() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
        let (selected, blocker) = {
            let doc = app.doc_mut().unwrap();
            let ids = doc
                .doc
                .edit_sheet("Dense board", |sheet| {
                    let selected = sheet
                        .add_card(
                            "Selected",
                            Vec2::ZERO,
                            Card::new(CardKind::Sticky, Vec2::new(120.0, 60.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    let blocker = sheet
                        .add_card(
                            "Cover",
                            Vec2::ZERO,
                            Card::new(CardKind::Sticky, Vec2::new(4_000.0, 4_000.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    Ok((selected, blocker))
                })
                .unwrap();
            doc.view.select_only(ids.0);
            ids
        };
        let mut harness = Harness::builder()
            .with_size(vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        {
            let doc = harness.state_mut().doc_mut().unwrap();
            doc.view.zoom = 1.0;
            doc.view.offset = egui::Vec2::ZERO;
        }
        harness.run_steps(5);
        assert!(visible_topic_toolbar(&harness).is_none());
        assert_eq!(
            harness.state().doc().unwrap().view.primary(),
            Some(selected)
        );
        assert!(
            harness
                .state()
                .command_available(&Cmd::Canvas(thinoda_canvas::Action::ToggleTodo))
        );
        harness.get_by_label(t("Main Menu")).click();
        harness.run_steps(2);
        harness.get_by_label("Insert").click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "To-Do")
            .click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .topic(selected)
                .unwrap()
                .todo,
            Some(false),
            "menu actions stay usable while the floating toolbar is hidden"
        );

        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Remove blocker", |sheet| {
                assert!(sheet.detach_subtree(blocker).is_some());
                Ok(())
            })
            .unwrap();
        harness.run_steps(5);
        assert!(visible_topic_toolbar(&harness).is_some());
        assert_eq!(
            harness.state().doc().unwrap().view.primary(),
            Some(selected)
        );
        harness.get_by_label("Toggle to-do").click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .topic(selected)
                .unwrap()
                .todo,
            Some(true)
        );
    }

    #[test]
    fn selection_menu_remeasures_when_section_height_changes() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = true;
        app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
        let selected = {
            let doc = app.doc_mut().unwrap();
            let selected = doc
                .doc
                .edit_sheet("Selected card", |sheet| {
                    sheet
                        .add_card(
                            "Selected",
                            Vec2::ZERO,
                            Card::new(CardKind::Sticky, Vec2::new(120.0, 60.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)
                })
                .unwrap();
            doc.view.select_only(selected);
            selected
        };
        let mut harness = Harness::builder()
            .with_size(vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        {
            let doc = harness.state_mut().doc_mut().unwrap();
            doc.view.zoom = 1.0;
            doc.view.offset = egui::Vec2::ZERO;
        }
        harness.run_steps(5);
        let canvas = harness.state().doc().unwrap().view.canvas_rect();
        harness
            .get_by_role_and_label(egui::Role::Button, "Text")
            .click();
        harness.run_steps(5);
        let text = visible_topic_toolbar(&harness).unwrap();
        harness
            .get_by_role_and_label(egui::Role::Button, "Style")
            .click();
        harness.run_steps(5);
        let style = visible_topic_toolbar(&harness).unwrap();
        assert!(style.height() < text.height(), "{style:?}, {text:?}");
        assert!(canvas.contains_rect(text) && canvas.contains_rect(style));
        let doc = harness.state().doc().unwrap();
        assert!(!style.intersects(doc.view.selected_topic_rect(&doc.doc).unwrap()));
        assert_eq!(
            harness.state().doc().unwrap().view.primary(),
            Some(selected)
        );
    }

    #[test]
    fn selection_menu_ignores_stale_area_size_and_keeps_safe_placement() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        app.new_doc(thinoda_core::templates::instantiate("blank-canvas"));
        {
            let doc = app.doc_mut().unwrap();
            let selected = doc
                .doc
                .edit_sheet("Selected card", |sheet| {
                    sheet
                        .add_card(
                            "Selected",
                            Vec2::ZERO,
                            Card::new(CardKind::Sticky, Vec2::new(120.0, 60.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)
                })
                .unwrap();
            doc.view.select_only(selected);
        }
        let mut harness = Harness::builder()
            .with_size(vec2(1000.0, 700.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);

        let id = format_menu::area_id(&harness.ctx);
        let layer = egui::LayerId::new(format_menu::ORDER, id);
        let mut state = egui::containers::AreaState::load(&harness.ctx, id).unwrap();
        let size = state.size.unwrap();
        state.size = Some(vec2(size.x * 0.5, size.y));
        harness
            .ctx
            .memory_mut(|memory| memory.areas_mut().set_state(layer, state));
        // A discard is not guaranteed to be granted by egui.
        harness
            .ctx
            .options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(1).unwrap());
        harness.step();
        assert_eq!(
            egui::containers::AreaState::load(&harness.ctx, id)
                .unwrap()
                .size,
            Some(size)
        );

        harness.run_steps(3);
        assert!(
            egui::containers::AreaState::load(&harness.ctx, id)
                .unwrap()
                .interactable
        );
        let toolbar = visible_topic_toolbar(&harness).expect("the toolbar should reflow");
        let doc = harness.state().doc().unwrap();
        let card = doc.view.selected_topic_rect(&doc.doc).unwrap();
        assert!(!toolbar.intersects(card));
    }

    #[test]
    fn plain_map_topic_toolbar_keeps_its_legacy_anchor() {
        let mut app = ThinodaApp::headless();
        app.settings.ai.enabled = false;
        let mut harness = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        let doc = harness.state().doc().unwrap();
        assert!(!doc.doc.sheet().uses_board_semantics());
        let topic = doc.view.selected_topic_rect(&doc.doc).unwrap();
        let toolbar = visible_topic_toolbar(&harness).unwrap();
        let below = topic.top() - 52.0 < doc.view.canvas_rect().top();
        let expected = if below {
            topic.bottom() + 12.0
        } else {
            topic.top() - 12.0
        };
        let actual = if below {
            toolbar.top()
        } else {
            toolbar.bottom()
        };
        assert!((actual - expected).abs() <= 1.0, "{toolbar:?}, {topic:?}");
    }

    #[test]
    fn choosing_ink_reveals_its_context_after_scrolling() {
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 300.0))
            .build_ui_state(expanded_toolbar, ThinodaApp::headless());
        harness.run_steps(3);
        click_scrolled_into_view(&mut harness, "Pen");
        assert_eq!(
            harness.state().doc().unwrap().view.board_tool,
            BoardTool::Pen
        );
        let color = harness.get_by_label("Ink color").rect();
        assert!(harness.ctx.content_rect().contains_rect(color), "{color:?}");
        harness.get_by_label("Ink color").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("Auto").is_some());
    }

    #[cfg(feature = "gpu-tests")]
    #[test]
    fn toolbox_visual_previews() {
        let Some(directory) = std::env::var_os("THINODA_BOARD_VISUAL_DIR") else {
            return;
        };
        let directory = std::path::PathBuf::from(directory);
        for dark in [false, true] {
            let mut app = ThinodaApp::headless();
            app.settings.theme = if dark {
                thinoda_platform::settings::ThemeMode::Dark
            } else {
                thinoda_platform::settings::ThemeMode::Light
            };
            let mut harness = Harness::builder()
                .wgpu()
                .with_size(vec2(1200.0, 900.0))
                .build_ui_state(
                    |ui, app: &mut ThinodaApp| {
                        start_expanded(ui.ctx(), app);
                        app.draw(ui);
                    },
                    app,
                );
            harness.run_steps(5);
            let theme = if dark { "dark" } else { "light" };
            harness
                .render()
                .expect("board toolbox render")
                .save(directory.join(format!("board-toolbox-{theme}-expanded.png")))
                .unwrap();
            harness.get_by_label("Collapse board toolbar").click();
            harness.run_steps(3);
            click_scrolled_into_view(&mut harness, "Pen");
            harness
                .render()
                .expect("collapsed ink toolbox render")
                .save(directory.join(format!("board-toolbox-{theme}-ink.png")))
                .unwrap();

            let mut board = ThinodaApp::headless();
            board.settings.theme = if dark {
                thinoda_platform::settings::ThemeMode::Dark
            } else {
                thinoda_platform::settings::ThemeMode::Light
            };
            board.new_doc(thinoda_core::templates::instantiate("kanban-board"));
            let mut board = Harness::builder()
                .wgpu()
                .with_size(vec2(1200.0, 900.0))
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), board);
            board.run_steps(5);
            assert!(board.query_by_label("Expand board toolbar").is_some());
            board
                .render()
                .expect("collapsed freeform board toolbox render")
                .save(directory.join(format!("board-toolbox-{theme}-board-collapsed.png")))
                .unwrap();
            board.get_by_label("Expand board toolbar").click();
            board.run_steps(3);
            board
                .render()
                .expect("freeform board toolbox render")
                .save(directory.join(format!("board-toolbox-{theme}-board.png")))
                .unwrap();
        }
    }

    #[test]
    fn short_toolbox_scrolls_within_the_canvas_in_both_themes_and_scales() {
        for dark in [false, true] {
            for scale in [1.0, 2.0, 3.0] {
                for collapsed in [false, true] {
                    let mut app = ThinodaApp::headless();
                    app.doc_mut().unwrap().view.dark = dark;
                    let mut harness = Harness::builder()
                        .with_size(vec2(320.0, 240.0) / scale)
                        .build_ui_state(
                            move |ui, app: &mut ThinodaApp| {
                                ui.ctx().set_visuals(if dark {
                                    egui::Visuals::dark()
                                } else {
                                    egui::Visuals::light()
                                });
                                expanded_toolbar(ui, app);
                            },
                            app,
                        );
                    harness.run_steps(3);
                    if collapsed {
                        harness.get_by_label("Collapse board toolbar").click();
                        harness.run_steps(2);
                    }
                    let toggle = if collapsed {
                        "Expand board toolbar"
                    } else {
                        "Collapse board toolbar"
                    };
                    assert!(
                        harness.ctx.content_rect().contains_rect(
                            harness
                                .get_by_role_and_label(egui::Role::Button, toggle)
                                .rect()
                        ),
                        "toggle outside canvas: dark={dark} scale={scale} collapsed={collapsed}"
                    );
                    let scroll_point =
                        harness.get_by_label("Select tool").rect().min + vec2(5.0, 5.0);
                    harness.event(egui::Event::PointerMoved(scroll_point));
                    harness.event(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -1800.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.run_steps(4);
                    let minimap = harness.get_by_label("Layers").rect();
                    assert!(
                        harness.ctx.content_rect().contains_rect(minimap),
                        "last action unreachable: dark={dark} scale={scale} collapsed={collapsed}, \
                         button={minimap:?}, canvas={:?}",
                        harness.ctx.content_rect()
                    );
                    harness.get_by_label("Layers").click();
                    harness.run_steps(2);
                    assert!(
                        harness.state().doc().unwrap().show_layers,
                        "last action not clickable: dark={dark} scale={scale} collapsed={collapsed}, \
                         button={minimap:?}, scroll start={scroll_point:?}, toggle={:?}",
                        harness.get_by_label(toggle).rect()
                    );
                }
            }
        }
    }

    #[test]
    fn zoom_to_selection_fits_expanded_mixed_group_without_document_edits() {
        let mut harness = harness();
        let (card, object) = {
            let doc = harness.state_mut().doc_mut().unwrap();
            doc.doc
                .edit_sheet("Group", |sheet| {
                    let card = sheet
                        .add_card(
                            "Card",
                            Vec2::new(500.0, 300.0),
                            Card::new(CardKind::Sticky, Vec2::new(140.0, 100.0)),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    let object = sheet
                        .add_canvas_object(CanvasObject::shape(
                            ShapeKind::Rectangle,
                            BoardRect::from_center_size(
                                Vec2::new(760.0, 300.0),
                                Vec2::new(120.0, 80.0),
                            ),
                        ))
                        .map_err(thinoda_core::EditError::Invalid)?;
                    sheet
                        .add_canvas_object(CanvasObject::shape(
                            ShapeKind::Rectangle,
                            BoardRect::from_center_size(
                                Vec2::new(-2000.0, -2000.0),
                                Vec2::new(100.0, 100.0),
                            ),
                        ))
                        .map_err(thinoda_core::EditError::Invalid)?;
                    sheet
                        .group_board_members(&[
                            thinoda_core::board::BoardMember::Card(card),
                            thinoda_core::board::BoardMember::Object(object),
                        ])
                        .map_err(thinoda_core::EditError::Invalid)?;
                    Ok((card, object))
                })
                .unwrap()
        };
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .select_board_object(object);
        harness.run_steps(2);
        let before = harness.state().doc().unwrap().doc.workbook().clone();
        let bounds = {
            let doc = harness.state_mut().doc_mut().unwrap();
            let layout = doc.view.layout_for(&doc.doc);
            let scene = thinoda_core::scene::build_scene(doc.doc.sheet(), &layout);
            scene
                .item(thinoda_core::SceneId::Topic(card))
                .unwrap()
                .visible_bounds()
                .unwrap()
                .union(
                    &scene
                        .item(thinoda_core::SceneId::Object(object))
                        .unwrap()
                        .visible_bounds()
                        .unwrap(),
                )
        };
        let ctx = harness.ctx.clone();
        harness.state_mut().exec(&ctx, Cmd::BoardZoomSelection);
        let doc = harness.state().doc().unwrap();
        let area = doc.view.canvas_rect().shrink(40.0);
        let center = bounds.center();
        let screen_center = doc.view.canvas_rect().center()
            + doc.view.offset
            + vec2(center.x, center.y) * doc.view.zoom;
        assert!(screen_center.distance(area.center()) < 0.1);
        assert!(bounds.size.x * doc.view.zoom <= area.width() + 0.1);
        assert!(bounds.size.y * doc.view.zoom <= area.height() + 0.1);
        assert_eq!(doc.doc.workbook(), &before);
    }

    #[test]
    fn zoom_to_selection_handles_topics_and_frames_without_board_members() {
        let mut harness = harness();
        let root = harness.state().doc().unwrap().doc.sheet().root;
        harness.state_mut().doc_mut().unwrap().view.selection = vec![root];
        let ctx = harness.ctx.clone();
        harness.state_mut().exec(&ctx, Cmd::BoardZoomSelection);
        assert!(harness.state().doc().unwrap().view.zoom > 1.0);

        let frame = BoardRect::from_center_size(Vec2::new(900.0, 400.0), Vec2::new(300.0, 200.0));
        let id = harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .create_board_frame("Frame", frame)
            .unwrap();
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .view
            .select_object(thinoda_canvas::ObjectSelection::Zone(id));
        harness.run_steps(2);
        harness.state_mut().exec(&ctx, Cmd::BoardZoomSelection);
        let view = &harness.state().doc().unwrap().view;
        let center = frame.center();
        let screen_center =
            view.canvas_rect().center() + view.offset + vec2(center.x, center.y) * view.zoom;
        assert!(screen_center.distance(view.canvas_rect().center()) < 0.1);
    }

    fn container_app() -> (ThinodaApp, CanvasObjectId, CanvasObjectId) {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let (container, child) = doc
            .doc
            .edit_sheet("Containers", |sheet| {
                let mut add = |size| {
                    sheet
                        .add_canvas_object(CanvasObject::shape(
                            ShapeKind::Rectangle,
                            BoardRect::from_min_size(Vec2::new(25.0, 40.0), size),
                        ))
                        .map_err(thinoda_core::EditError::Invalid)
                };
                let container = add(Vec2::new(800.0, 400.0))?;
                let child = add(Vec2::new(120.0, 80.0))?;
                sheet
                    .set_canvas_container(container, true)
                    .and_then(|_| sheet.set_canvas_container(child, true))
                    .and_then(|_| sheet.reparent_canvas_objects(&[child], Some(container)))
                    .and_then(|_| sheet.set_canvas_objects_locked(&[child], true))
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok((container, child))
            })
            .unwrap();
        doc.view.select_board_object(container);
        (app, container, child)
    }

    fn container_app_with_header_frame() -> (ThinodaApp, CanvasObjectId, CanvasObjectId) {
        let (mut app, container, child) = container_app();
        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Add header stencil", |sheet| {
                sheet.canvas.object_mut(container).unwrap().stencil =
                    Some(thinoda_core::stencil_object::StencilRef::new(
                        "thinoda.general",
                        "header-frame-v2",
                    ));
                Ok(())
            })
            .unwrap();
        (app, container, child)
    }

    fn container_properties_harness(app: ThinodaApp) -> Harness<'static, ThinodaApp> {
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 1600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness
    }

    #[test]
    fn semantic_properties_are_hidden_when_software_features_are_disabled() {
        let app = ThinodaApp::headless();
        let mut displayed = true;
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    displayed = app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(2);
        drop(harness);
        assert!(!displayed);
    }

    #[test]
    fn semantic_properties_bind_a_selected_shape_as_a_participant() {
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        let object = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Add participant shape", |sheet| {
                let mut shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 60.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut shape.kind {
                    *label = "Requester".into();
                }
                sheet
                    .add_canvas_object(shape)
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        {
            let view = &mut app.doc_mut().unwrap().view;
            view.selection.clear();
            view.board_selection = vec![object];
        }
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(3);

        harness
            .get_by_role_and_label(egui::Role::Button, "Participant")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::ComboBox, "Participant kind")
            .click();
        harness.run_steps(2);
        harness.get_by_label("Human").click();
        harness.run_steps(2);

        let doc = harness.state().doc().unwrap();
        let semantic = doc.doc.sheet().semantic.as_ref().unwrap();
        let entity_id = match semantic.bindings.get(&object).unwrap() {
            thinoda_core::semantic::SemanticBinding::Entity(id) => *id,
            _ => panic!("shape must bind to an entity"),
        };
        assert!(matches!(
            semantic.entities.get(&entity_id),
            Some(thinoda_core::semantic::SemanticEntity::Participant(value))
                if value.name == "Requester"
                    && value.kind == thinoda_core::semantic::ParticipantKind::Human
        ));
        harness
            .get_by_role_and_label(egui::Role::Button, "Unbind occurrence")
            .click();
        harness.run_steps(2);
        let semantic = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .semantic
            .as_ref()
            .unwrap();
        assert!(!semantic.bindings.contains_key(&object));
        assert!(semantic.entities.contains_key(&entity_id));
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Rebind participant", |sheet| {
                sheet
                    .bind_semantic_occurrence(
                        object,
                        thinoda_core::semantic::SemanticBinding::Entity(entity_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Delete semantic entity")
            .click();
        harness.run_steps(2);
        let semantic = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .semantic
            .as_ref()
            .unwrap();
        assert!(!semantic.bindings.contains_key(&object));
        assert!(!semantic.entities.contains_key(&entity_id));
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .remove_canvas_objects(&[object])
            .unwrap();
        assert!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(object)
                .is_none()
        );
    }

    #[test]
    fn semantic_properties_add_and_remove_entity_relationships() {
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        let (participant_object, role_object, approver_id) = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Build relationship fixture", |sheet| {
                let mut participant_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 60.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut participant_shape.kind {
                    *label = "Requester".into();
                }
                let participant_object = sheet
                    .add_canvas_object(participant_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let participant_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Participant(
                        thinoda_core::semantic::Participant {
                            kind: thinoda_core::semantic::ParticipantKind::Human,
                            name: "Requester".into(),
                            description: String::new(),
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        participant_object,
                        thinoda_core::semantic::SemanticBinding::Entity(participant_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;

                let mut role_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::new(160.0, 0.0), Vec2::new(120.0, 60.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut role_shape.kind {
                    *label = "Reviewer".into();
                }
                let role_object = sheet
                    .add_canvas_object(role_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let role_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Role(
                        thinoda_core::semantic::Role {
                            name: "Reviewer".into(),
                            description: String::new(),
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        role_object,
                        thinoda_core::semantic::SemanticBinding::Entity(role_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;
                let approver_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Role(
                        thinoda_core::semantic::Role {
                            name: "Approver".into(),
                            description: String::new(),
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok((participant_object, role_object, approver_id))
            })
            .unwrap();
        {
            let view = &mut app.doc_mut().unwrap().view;
            view.selection.clear();
            view.board_selection = vec![participant_object];
        }
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(3);

        harness
            .get_by_role_and_label(egui::Role::Button, "Add relationship")
            .click();
        harness.run_steps(2);
        {
            let doc = harness.state().doc().unwrap();
            let semantic = doc.doc.sheet().semantic.as_ref().unwrap();
            assert!(semantic.relations.values().any(|relation| matches!(
                relation,
                thinoda_core::semantic::SemanticRelation::RoleFulfillment { .. }
            )));
        }

        harness
            .get_by_role_and_label(egui::Role::ComboBox, "Relationship target")
            .click();
        harness.run_steps(2);
        harness.get_by_label("Approver").click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::Button, "Change target")
            .click();
        harness.run_steps(2);
        {
            let doc = harness.state().doc().unwrap();
            let semantic = doc.doc.sheet().semantic.as_ref().unwrap();
            assert!(
                semantic.relations.values().any(|relation| matches!(
                    relation,
                    thinoda_core::semantic::SemanticRelation::RoleFulfillment { role, .. }
                        if *role == approver_id
                )),
                "expected the relationship target to change; got {:?}",
                semantic.relations
            );
        }

        harness
            .get_by_role_and_label(egui::Role::Button, "Remove")
            .click();
        harness.run_steps(2);
        let doc = harness.state().doc().unwrap();
        assert!(
            doc.doc
                .sheet()
                .semantic
                .as_ref()
                .unwrap()
                .relations
                .is_empty()
        );
        assert!(doc.doc.sheet().canvas.object(role_object).is_some());
    }

    #[test]
    fn semantic_properties_add_accountability_relationships() {
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        let process_object = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Build accountability fixture", |sheet| {
                let mut process_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::ZERO, Vec2::new(240.0, 140.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut process_shape.kind {
                    *label = "Review".into();
                }
                let process_object = sheet
                    .add_canvas_object(process_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .set_canvas_container(process_object, true)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let process_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Process(
                        thinoda_core::semantic::ProcessScope {
                            name: "Review".into(),
                            description: String::new(),
                            black_box: false,
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        process_object,
                        thinoda_core::semantic::SemanticBinding::Entity(process_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;
                let mut participant_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::new(280.0, 0.0), Vec2::new(140.0, 60.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut participant_shape.kind {
                    *label = "Reviewer".into();
                }
                let participant_object = sheet
                    .add_canvas_object(participant_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let participant_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Participant(
                        thinoda_core::semantic::Participant {
                            kind: thinoda_core::semantic::ParticipantKind::Human,
                            name: "Reviewer".into(),
                            description: String::new(),
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        participant_object,
                        thinoda_core::semantic::SemanticBinding::Entity(participant_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok(process_object)
            })
            .unwrap();
        {
            let view = &mut app.doc_mut().unwrap().view;
            view.selection.clear();
            view.board_selection = vec![process_object];
        }
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(3);

        harness
            .get_by_role_and_label(egui::Role::Button, "Add accountability")
            .click();
        harness.run_steps(2);
        let doc = harness.state().doc().unwrap();
        assert!(
            doc.doc
                .sheet()
                .semantic
                .as_ref()
                .unwrap()
                .relations
                .values()
                .any(|relation| matches!(
                    relation,
                    thinoda_core::semantic::SemanticRelation::Accountability { .. }
                ))
        );
    }

    #[test]
    fn semantic_properties_show_diagnostics_for_the_selected_entity() {
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        let step_object = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Build diagnostic fixture", |sheet| {
                let mut process_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::ZERO, Vec2::new(240.0, 140.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut process_shape.kind {
                    *label = "Automation".into();
                }
                let process_object = sheet
                    .add_canvas_object(process_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .set_canvas_container(process_object, true)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let process_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Process(
                        thinoda_core::semantic::ProcessScope {
                            name: "Automation".into(),
                            description: String::new(),
                            black_box: false,
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        process_object,
                        thinoda_core::semantic::SemanticBinding::Entity(process_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;

                let mut step_shape = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    BoardRect::from_min_size(Vec2::new(30.0, 30.0), Vec2::new(140.0, 55.0)),
                );
                if let CanvasObjectKind::Shape { label, .. } = &mut step_shape.kind {
                    *label = "Automated task".into();
                }
                let step_object = sheet
                    .add_canvas_object(step_shape)
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .reparent_canvas_objects(&[step_object], Some(process_object))
                    .map_err(thinoda_core::EditError::Invalid)?;
                let step_id = sheet
                    .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Step(
                        thinoda_core::semantic::Step {
                            kind: thinoda_core::semantic::StepKind::Task,
                            automation: thinoda_core::semantic::AutomationMode::Automated,
                            name: "Automated task".into(),
                            description: String::new(),
                            rationale: None,
                        },
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .bind_semantic_occurrence(
                        step_object,
                        thinoda_core::semantic::SemanticBinding::Entity(step_id),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok(step_object)
            })
            .unwrap();
        {
            let view = &mut app.doc_mut().unwrap().view;
            view.selection.clear();
            view.board_selection = vec![step_object];
        }
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(3);

        assert!(harness.get_by_label("Modeling diagnostics").rect().width() > 0.0);
        assert!(
            harness
                .get_by_label("Automated step has no accountable human, team, or fulfilled role.")
                .rect()
                .width()
                > 0.0
        );
    }

    #[test]
    fn semantic_properties_bind_a_selected_connector_as_sequence() {
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        let (process, first_step, second_step, connector) = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Build sequence fixture", |sheet| {
                let process = sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_min_size(Vec2::ZERO, Vec2::new(300.0, 180.0)),
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .set_canvas_container(process, true)
                    .map_err(thinoda_core::EditError::Invalid)?;
                let mut step_ids = Vec::new();
                for (x, label) in [(30.0, "Start"), (190.0, "Finish")] {
                    let mut shape = CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_min_size(Vec2::new(x, 60.0), Vec2::new(80.0, 40.0)),
                    );
                    if let CanvasObjectKind::Shape {
                        label: object_label,
                        ..
                    } = &mut shape.kind
                    {
                        *object_label = label.into();
                    }
                    let step_object = sheet
                        .add_canvas_object(shape)
                        .map_err(thinoda_core::EditError::Invalid)?;
                    sheet
                        .reparent_canvas_objects(&[step_object], Some(process))
                        .map_err(thinoda_core::EditError::Invalid)?;
                    let entity = sheet
                        .add_semantic_entity(thinoda_core::semantic::SemanticEntity::Step(
                            thinoda_core::semantic::Step {
                                kind: thinoda_core::semantic::StepKind::Task,
                                automation: thinoda_core::semantic::AutomationMode::Manual,
                                name: label.into(),
                                description: String::new(),
                                rationale: None,
                            },
                        ))
                        .map_err(thinoda_core::EditError::Invalid)?;
                    sheet
                        .bind_semantic_occurrence(
                            step_object,
                            thinoda_core::semantic::SemanticBinding::Entity(entity),
                        )
                        .map_err(thinoda_core::EditError::Invalid)?;
                    step_ids.push(step_object);
                }
                let connector = sheet
                    .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
                        Endpoint::Object(step_ids[0]),
                        Endpoint::Object(step_ids[1]),
                    )))
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok((process, step_ids[0], step_ids[1], connector))
            })
            .unwrap();
        {
            let view = &mut app.doc_mut().unwrap().view;
            view.selection.clear();
            view.board_selection = vec![connector];
        }
        let mut harness = Harness::builder()
            .with_size(vec2(500.0, 600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_semantic_properties(ui);
                },
                app,
            );
        harness.run_steps(3);

        harness
            .get_by_role_and_label(egui::Role::Button, "Sequence")
            .click();
        harness.run_steps(2);

        let doc = harness.state().doc().unwrap();
        let semantic = doc.doc.sheet().semantic.as_ref().unwrap();
        let relation_id = match semantic.bindings.get(&connector).unwrap() {
            thinoda_core::semantic::SemanticBinding::Relation(id) => *id,
            _ => panic!("connector must bind to a relation"),
        };
        let entity_for = |object| match semantic.bindings.get(&object).unwrap() {
            thinoda_core::semantic::SemanticBinding::Entity(id) => *id,
            _ => panic!("step must bind to an entity"),
        };
        assert!(matches!(
            semantic.relations.get(&relation_id),
            Some(thinoda_core::semantic::SemanticRelation::Sequence { from, to, .. })
                if *from == entity_for(first_step) && *to == entity_for(second_step)
        ));
        assert!(doc.doc.sheet().canvas.scene.containers.contains(&process));
        harness
            .get_by_role_and_label(egui::Role::Button, "Remove semantic relation")
            .click();
        harness.run_steps(2);
        let semantic = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .semantic
            .as_ref()
            .unwrap();
        assert!(!semantic.bindings.contains_key(&connector));
        assert!(!semantic.relations.contains_key(&relation_id));
    }

    #[test]
    fn container_layout_properties_save_and_apply_with_separate_undo_steps() {
        let (mut app, container, child) = container_app_with_header_frame();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_container_layout_policy(
                container,
                Some(ContainerLayoutPolicy {
                    header: HeaderPolicy {
                        side: HeaderSide::Right,
                        extent: 12.0,
                    },
                    layout: ContainerLayout::Free,
                }),
            )
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[child], false)
            .unwrap();
        let original = app.doc().unwrap().doc.workbook().clone();
        let original_child = original.active().canvas.object(child).unwrap().rect;
        let mut h = container_properties_harness(app);

        h.get_all_by_role_and_label(egui::Role::ComboBox, "Header side")
            .find(|side| side.value().as_deref() == Some("Right"))
            .unwrap()
            .click();
        h.run_steps(2);
        h.get_by_label("Bottom").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::ComboBox, "Layout mode")
            .click();
        h.run_steps(2);
        h.get_by_label("Vertical stack").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::ComboBox, "Cross-axis sizing")
            .click();
        h.run_steps(2);
        h.get_by_label("Fill container cross-axis").click();
        h.run_steps(2);
        assert_eq!(
            h.state().doc().unwrap().doc.workbook(),
            &original,
            "editing the layout draft must not mutate document state"
        );
        h.get_by_role_and_label(egui::Role::Button, "Save layout policy")
            .click();
        h.run_steps(3);
        let saved = h.state().doc().unwrap().doc.workbook().clone();
        assert!(matches!(
            saved.active().canvas.scene.layout_policies[&container].layout,
            ContainerLayout::Stack {
                axis: StackAxis::Vertical,
                spacing: 5.0,
                padding: 10.0,
                cross_axis: StackCrossAxisPolicy::Fill,
                resize: StackResizePolicy::Preserve,
            }
        ));
        assert_eq!(
            saved.active().canvas.scene.layout_policies[&container]
                .header
                .side,
            HeaderSide::Bottom
        );
        assert_eq!(
            saved.active().canvas.scene.layout_policies[&container]
                .header
                .extent,
            12.0
        );
        assert_eq!(
            saved.active().canvas.object(child).unwrap().rect,
            original_child
        );

        h.get_by_role_and_label(egui::Role::Button, "Arrange contents")
            .click();
        h.run_steps(3);
        let arranged = h.state().doc().unwrap().doc.workbook().clone();
        assert_eq!(
            arranged.active().canvas.object(child).unwrap().rect,
            BoardRect::from_min_size(
                Vec2::new(35.0, 50.0),
                Vec2::new(780.0, original_child.size.y)
            )
        );
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &saved);
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &original);
    }

    #[test]
    fn fill_last_stack_policy_resizes_final_child_in_one_undoable_arrange() {
        let (mut app, _, child) = container_app();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[child], false)
            .unwrap();
        let original = app.doc().unwrap().doc.workbook().clone();
        let original_child = original.active().canvas.object(child).unwrap().rect;
        let mut h = container_properties_harness(app);

        h.get_by_role_and_label(egui::Role::ComboBox, "Layout mode")
            .click();
        h.run_steps(2);
        h.get_by_label("Vertical stack").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::ComboBox, "Stack resizing")
            .click();
        h.run_steps(2);
        h.get_by_label("Fill last child").click();
        h.run_steps(2);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &original);

        h.get_by_role_and_label(egui::Role::Button, "Save layout policy")
            .click();
        h.run_steps(3);
        let saved = h.state().doc().unwrap().doc.workbook().clone();
        assert!(matches!(
            saved
                .active()
                .canvas
                .scene
                .layout_policies
                .values()
                .next()
                .unwrap()
                .layout,
            ContainerLayout::Stack {
                axis: StackAxis::Vertical,
                resize: StackResizePolicy::FillLast,
                ..
            }
        ));

        h.get_by_role_and_label(egui::Role::Button, "Arrange contents")
            .click();
        h.run_steps(3);
        let arranged = h.state().doc().unwrap().doc.workbook().clone();
        assert_eq!(
            arranged.active().canvas.object(child).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(35.0, 50.0), Vec2::new(120.0, 380.0))
        );
        assert_ne!(
            arranged.active().canvas.object(child).unwrap().rect,
            original_child
        );
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &saved);
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &original);
    }

    #[test]
    fn grow_parent_stack_policy_expands_the_container_to_fit_children() {
        let (mut app, container, child) = container_app();
        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Make container undersized", |sheet| {
                sheet.canvas.object_mut(container).unwrap().rect.size = Vec2::new(60.0, 40.0);
                Ok(())
            })
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[child], false)
            .unwrap();
        let mut h = container_properties_harness(app);

        h.get_by_role_and_label(egui::Role::ComboBox, "Layout mode")
            .click();
        h.run_steps(2);
        h.get_by_label("Vertical stack").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::ComboBox, "Stack resizing")
            .click();
        h.run_steps(2);
        h.get_by_label("Grow parent to fit").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::Button, "Save layout policy")
            .click();
        h.run_steps(3);

        h.get_by_role_and_label(egui::Role::Button, "Arrange contents")
            .click();
        h.run_steps(3);
        let arranged = h.state().doc().unwrap().doc.workbook().clone();
        assert_eq!(
            arranged.active().canvas.object(container).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(25.0, 40.0), Vec2::new(140.0, 100.0))
        );
        assert_eq!(
            arranged.active().canvas.object(child).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(35.0, 50.0), Vec2::new(120.0, 80.0))
        );
    }

    #[test]
    fn fit_parent_stack_policy_shrinks_the_container_to_contents() {
        let (mut app, container, child) = container_app();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[child], false)
            .unwrap();
        let mut h = container_properties_harness(app);

        h.get_by_role_and_label(egui::Role::ComboBox, "Layout mode")
            .click();
        h.run_steps(2);
        h.get_by_label("Vertical stack").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::ComboBox, "Stack resizing")
            .click();
        h.run_steps(2);
        h.get_by_label("Fit parent to contents").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::Button, "Save layout policy")
            .click();
        h.run_steps(3);

        h.get_by_role_and_label(egui::Role::Button, "Arrange contents")
            .click();
        h.run_steps(3);
        let arranged = h.state().doc().unwrap().doc.workbook().clone();
        assert_eq!(
            arranged.active().canvas.object(container).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(25.0, 40.0), Vec2::new(140.0, 100.0))
        );
        assert_eq!(
            arranged.active().canvas.object(child).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(35.0, 50.0), Vec2::new(120.0, 80.0))
        );
    }

    #[test]
    fn distribute_stack_policy_shares_available_space_between_children() {
        let (mut app, container, child) = container_app();
        let second = app
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Add second stack child", |sheet| {
                let second = sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_min_size(Vec2::new(25.0, 40.0), Vec2::new(120.0, 80.0)),
                    ))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .reparent_canvas_objects(&[second], Some(container))
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok(second)
            })
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[child, second], false)
            .unwrap();
        let mut h = container_properties_harness(app);

        h.get_by_role_and_label(egui::Role::ComboBox, "Layout mode")
            .click();
        h.run_steps(2);
        h.get_by_label("Vertical stack").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::ComboBox, "Stack resizing")
            .click();
        h.run_steps(2);
        h.get_by_label("Distribute gaps").click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::Button, "Save layout policy")
            .click();
        h.run_steps(3);

        h.get_by_role_and_label(egui::Role::Button, "Arrange contents")
            .click();
        h.run_steps(3);
        let arranged = h.state().doc().unwrap().doc.workbook().clone();
        assert_eq!(
            arranged.active().canvas.object(child).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(35.0, 50.0), Vec2::new(120.0, 80.0))
        );
        assert_eq!(
            arranged.active().canvas.object(second).unwrap().rect,
            BoardRect::from_min_size(Vec2::new(35.0, 350.0), Vec2::new(120.0, 80.0))
        );
    }

    #[test]
    fn container_header_side_editor_is_limited_to_bound_stencils() {
        let (app, _, _) = container_app();
        let unsupported = container_properties_harness(app);
        assert_eq!(
            unsupported
                .query_all_by_role_and_label(egui::Role::ComboBox, "Header side")
                .count(),
            0
        );
        drop(unsupported);

        let (app, _, _) = container_app_with_header_frame();
        let supported = container_properties_harness(app);
        assert!(
            supported
                .query_all_by_role_and_label(egui::Role::ComboBox, "Header side")
                .count()
                > 0
        );
    }

    #[test]
    fn container_collapse_properties_use_explicit_dimensions_and_restore_with_undo() {
        let (app, container, child) = container_app();
        let before = app.doc().unwrap().doc.workbook().clone();
        let revision = app.doc().unwrap().doc.state_id();
        let mut h = container_properties_harness(app);
        for (label, value) in [("Compact width", "240"), ("Compact height", "45")] {
            h.get_by_role_and_label(egui::Role::SpinButton, label)
                .click();
            h.run_steps(2);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.get_by_role_and_label(egui::Role::SpinButton, label)
                .type_text(value);
            h.key_press(egui::Key::Enter);
            h.run_steps(3);
        }
        assert_eq!(h.state().doc().unwrap().doc.state_id(), revision);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        h.get_by_role_and_label(egui::Role::Button, "Collapse container")
            .click();
        h.run_steps(3);
        let doc = h.state().doc().unwrap();
        let original = before.active().canvas.object(container).unwrap().rect;
        assert_eq!(
            doc.doc.sheet().canvas.object(container).unwrap().rect,
            BoardRect::from_min_size(original.min, Vec2::new(240.0, 45.0))
        );
        assert_eq!(doc.doc.sheet().canvas.scene.collapsed[&container], original);
        assert_eq!(
            doc.doc.sheet().canvas.object(child),
            before.active().canvas.object(child)
        );
        assert_eq!(doc.view.board_selection, vec![container]);
        assert!(h.query_by_label("Collapsed").is_some());
        assert!(
            h.query_by_role_and_label(egui::Role::SpinButton, "Compact width")
                .is_none()
        );
        let collapsed = h.state().doc().unwrap().doc.workbook().clone();
        h.get_by_role_and_label(egui::Role::Button, "Expand container")
            .click();
        h.run_steps(3);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &collapsed);
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn container_collapse_refuses_stale_owners_and_blocked_contexts() {
        for case in ["revision", "selection", "instance", "lock", "modal", "tool"] {
            let (mut app, container, child) = container_app();
            let target = app.container_context().unwrap().target;
            match case {
                "revision" => {
                    app.doc_mut()
                        .unwrap()
                        .doc
                        .update_canvas_object("Description", container, |object| {
                            object.alt_text = "Changed".into();
                        })
                        .unwrap();
                }
                "selection" => app.doc_mut().unwrap().view.select_board_object(child),
                "instance" => {
                    let book = app.doc().unwrap().doc.workbook().clone();
                    app.doc_mut().unwrap().doc = thinoda_core::Document::new(book);
                }
                "lock" => {
                    let doc = app.doc_mut().unwrap();
                    doc.doc
                        .edit_sheet("Ancestor lock", |sheet| {
                            sheet.canvas.object_mut(child).unwrap().locked = false;
                            sheet.canvas.object_mut(container).unwrap().locked = true;
                            Ok(())
                        })
                        .unwrap();
                    doc.view.select_board_object(child);
                    assert!(!app.container_context().unwrap().enabled);
                }
                "modal" => app.dialogs.settings = true,
                "tool" => app.doc_mut().unwrap().view.set_board_tool(BoardTool::Pen),
                _ => unreachable!(),
            }
            let before = app.doc().unwrap().doc.workbook().clone();
            let revision = app.doc().unwrap().doc.state_id();
            assert!(
                app.apply_container_collapse(
                    &target,
                    Some(BoardRect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 40.0),))
                )
                .is_err(),
                "{case}"
            );
            assert_eq!(app.doc().unwrap().doc.workbook(), &before, "{case}");
            assert_eq!(app.doc().unwrap().doc.state_id(), revision, "{case}");
            assert!(
                app.apply_scene_structure(&target, SceneStructureChange::Parent(None))
                    .is_err(),
                "{case}"
            );
            assert_eq!(app.doc().unwrap().doc.workbook(), &before, "{case}");
            assert_eq!(app.doc().unwrap().doc.state_id(), revision, "{case}");
        }
    }

    #[test]
    fn container_collapse_draft_expires_after_document_changes_and_policy_refusal_is_atomic() {
        use thinoda_core::document::{DocumentEditContext, DocumentEditValidator};
        #[derive(Debug)]
        struct Refuse;
        impl DocumentEditValidator for Refuse {
            fn validate(&self, _: DocumentEditContext<'_>) -> thinoda_core::EditResult<()> {
                Err(thinoda_core::EditError::Invalid(
                    "Container policy refused".into(),
                ))
            }
        }
        let (app, container, _) = container_app();
        let mut h = container_properties_harness(app);
        let slot = egui::Id::unique(("container_collapse_draft", h.state().current_viewport));
        h.get_by_role_and_label(egui::Role::SpinButton, "Compact width")
            .click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(egui::Role::SpinButton, "Compact width")
            .type_text("250");
        h.run_steps(2);
        h.state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Description", container, |object| {
                object.alt_text = "New revision".into();
            })
            .unwrap();
        h.run_steps(3);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(
            h.ctx
                .data(|data| data.get_temp::<ContainerCollapseDraft>(slot).unwrap().size),
            Vec2::new(800.0, 400.0)
        );
        let before = h.state().doc().unwrap().doc.workbook().clone();
        let revision = h.state().doc().unwrap().doc.state_id();
        h.state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .set_edit_validator(Some(std::sync::Arc::new(Refuse)));
        let target = h.state().container_context().unwrap().target;
        assert_eq!(
            h.state_mut().apply_container_collapse(
                &target,
                Some(BoardRect::from_min_size(Vec2::ZERO, Vec2::new(250.0, 40.0),))
            ),
            Err("Container policy refused".into())
        );
        h.get_by_role_and_label(egui::Role::Button, "Collapse container")
            .click();
        h.run_steps(3);
        assert!(
            h.query_by_role_and_label(egui::Role::Button, "Expand container")
                .is_none()
        );
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        assert_eq!(h.state().doc().unwrap().doc.state_id(), revision);
    }

    #[test]
    fn container_collapse_labels_are_localized() {
        for key in [
            "Use as container",
            "No parent container",
            "Change container state",
            "Change parent container",
            "Containers must be unrotated and ungrouped. Empty and expand a container before clearing it.",
            "Free containers preserve child positions; they do not arrange contents.",
            "Collapsed",
            "Expanded",
            "Collapse container",
            "Expand container",
            "Compact width",
            "Compact height",
            "Collapse hides contents without moving them. Set compact dimensions before collapsing.",
        ] {
            assert!(i18n::has_translations(key), "{key}");
            for language in i18n::Lang::ALL {
                if language != i18n::Lang::En {
                    assert_ne!(i18n::t_in(language, key), key, "{language:?}: {key}");
                }
            }
        }
    }

    #[test]
    fn scene_structure_properties_create_and_reparent_containers_without_geometry_changes() {
        let (mut app, container, _) = container_app();
        let orphan = app
            .doc_mut()
            .unwrap()
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_min_size(Vec2::new(500.0, 100.0), Vec2::new(100.0, 60.0)),
            ))
            .unwrap();
        app.doc_mut().unwrap().view.select_board_object(orphan);
        let before = app.doc().unwrap().doc.workbook().clone();
        let mut h = container_properties_harness(app);
        h.get_by_role_and_label(egui::Role::CheckBox, "Use as container")
            .click();
        h.run_steps(3);
        assert!(
            h.state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .scene
                .containers
                .contains(&orphan)
        );
        h.get_by_role_and_label(egui::Role::ComboBox, "Parent container")
            .click();
        h.run_steps(2);
        h.get_by_label(&format!("Container ({container})")).click();
        h.run_steps(3);
        let doc = h.state().doc().unwrap();
        assert_eq!(
            doc.doc.sheet().canvas.scene.parents.get(&orphan),
            Some(&container)
        );
        assert_eq!(
            doc.doc.sheet().canvas.object(orphan),
            before.active().canvas.object(orphan)
        );
        assert_eq!(doc.view.board_selection, vec![orphan]);
        h.get_by_role_and_label(egui::Role::ComboBox, "Parent container")
            .click();
        h.run_steps(2);
        h.get_by_label("No parent container").click();
        h.run_steps(3);
        assert!(
            !h.state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .scene
                .parents
                .contains_key(&orphan)
        );
        for _ in 0..3 {
            assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        }
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn scene_structure_properties_exclude_cycles_hidden_and_locked_targets() {
        let (mut app, container, child) = container_app();
        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Unlock child", |sheet| {
                sheet.canvas.object_mut(child).unwrap().locked = false;
                Ok(())
            })
            .unwrap();
        let mut h = container_properties_harness(app);
        assert!(
            h.get_by_role_and_label(egui::Role::CheckBox, "Use as container")
                .accesskit_node()
                .is_disabled()
        );
        h.get_by_role_and_label(egui::Role::ComboBox, "Parent container")
            .click();
        h.run_steps(2);
        assert!(
            h.query_by_label(&format!("Container ({container})"))
                .is_none()
        );
        assert!(h.query_by_label(&format!("Container ({child})")).is_none());
        h.key_press(egui::Key::Escape);
        let app = h.state_mut();
        let target = app.single_board_object().unwrap().0;
        let before = app.doc().unwrap().doc.workbook().clone();
        assert!(
            app.apply_scene_structure(&target, SceneStructureChange::Parent(Some(child)))
                .is_err()
        );
        assert!(
            app.apply_scene_structure(&target, SceneStructureChange::Container(false))
                .is_err()
        );
        assert_eq!(app.doc().unwrap().doc.workbook(), &before);
        app.doc_mut()
            .unwrap()
            .doc
            .set_canvas_container_collapsed(
                container,
                Some(BoardRect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 40.0))),
            )
            .unwrap();
        let orphan = app
            .doc_mut()
            .unwrap()
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_min_size(Vec2::new(600.0, 100.0), Vec2::new(100.0, 60.0)),
            ))
            .unwrap();
        app.doc_mut().unwrap().view.select_board_object(orphan);
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::ComboBox, "Parent container")
            .click();
        h.run_steps(2);
        assert!(
            h.query_by_label(&format!("Container ({container})"))
                .is_none()
        );
        assert!(h.query_by_label(&format!("Container ({child})")).is_none());
        h.key_press(egui::Key::Escape);
        h.state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .set_canvas_container_collapsed(container, None)
            .unwrap();
        h.state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Lock target", |sheet| {
                sheet
                    .set_canvas_objects_locked(&[container], true)
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::ComboBox, "Parent container")
            .click();
        h.run_steps(2);
        assert!(
            h.query_by_label(&format!("Container ({container})"))
                .is_none()
        );
        assert!(h.query_by_label(&format!("Container ({child})")).is_none());
    }

    #[test]
    fn object_description_is_editable_and_undoable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .edit_sheet("Shape", |sheet| {
                sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
                    ))
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::MultilineTextInput, "Description")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::MultilineTextInput, "Description")
            .type_text("Accessible description");
        harness.run_steps(2);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .alt_text,
            "Accessible description"
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .alt_text,
            ""
        );
    }

    #[test]
    fn object_data_inspector_edits_link_tags_and_properties() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .edit_sheet("Shape", |sheet| {
                sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
                    ))
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 1400.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness.get_by_label("Data").click();
        harness.run_steps(3);
        for (label, text) in [
            ("Link", "https://example.com"),
            ("Tags", "alpha beta alpha"),
        ] {
            harness
                .get_by_role_and_label(egui::Role::TextInput, label)
                .click();
            harness.run_steps(2);
            harness
                .get_by_role_and_label(egui::Role::TextInput, label)
                .type_text(text);
            harness.run_steps(2);
        }
        assert!(
            !harness
                .get_by_label("Open Link")
                .accesskit_node()
                .is_disabled(),
            "an https link can be opened"
        );
        harness
            .get_by_role_and_label(egui::Role::TextInput, "New property")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "New property")
            .type_text("owner");
        harness.run_steps(2);
        harness.get_by_label("Add property").click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "owner")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "owner")
            .type_text("ops");
        harness.run_steps(2);
        let data = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .data
            .clone()
            .expect("object data");
        assert_eq!(data.link.as_deref(), Some("https://example.com"));
        assert_eq!(data.tags, ["alpha", "beta"]);
        assert_eq!(data.property("owner"), Some("ops"));
        // A reserved or duplicate name cannot be added.
        harness
            .get_by_role_and_label(egui::Role::TextInput, "New property")
            .click();
        harness.run_steps(2);
        harness
            .get_by_role_and_label(egui::Role::TextInput, "New property")
            .type_text("owner");
        harness.run_steps(2);
        assert!(
            harness
                .get_by_label("Add property")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Remove").click();
        harness.run_steps(3);
        let data = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .data
            .clone()
            .expect("object data");
        assert!(data.properties.is_empty());
    }

    #[test]
    fn custom_shape_fill_can_be_enabled_and_undone() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .edit_sheet("Shape", |sheet| {
                sheet
                    .add_canvas_object(CanvasObject::shape(
                        ShapeKind::Rectangle,
                        BoardRect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
                    ))
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Fill")
            .click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .style
                .fill,
            Some(Color::WHITE)
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .style
                .fill,
            None
        );
    }

    #[test]
    #[cfg(feature = "gpu-tests")]
    fn adjustable_rectangle_corners_paint_the_actual_fill_geometry() {
        use thinoda_core::{DrawioRectangleStencil, ShapeRounding, Sheet, SheetRootMode, Workbook};
        use thinoda_platform::settings::ThemeMode;

        let mut sheet = Sheet::new("Board", "");
        sheet.root_mode = SheetRootMode::Hidden;
        for (x, radius) in [(-120.0, 0.0), (120.0, 40.0)] {
            let mut shape = CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_center_size(Vec2::new(x, 0.0), Vec2::new(100.0, 100.0)),
            );
            shape.style.fill = Some(Color::rgb(200, 30, 40));
            shape.style.stroke = Some(Color::TRANSPARENT);
            shape.rounding = Some(ShapeRounding {
                radius,
                stencil: DrawioRectangleStencil::Mockup,
                ..Default::default()
            });
            sheet.add_canvas_object(shape).unwrap();
        }
        let mut app = ThinodaApp::headless();
        app.settings.theme = ThemeMode::Light;
        app.settings.show_format_panel = false;
        app.new_doc(Workbook::new(sheet));
        let mut h = Harness::builder()
            .wgpu()
            .with_size(vec2(1200.0, 700.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        h.run_steps(6);
        let image = h.render().expect("rounded rectangle render");
        let view = &h.state().doc().unwrap().view;
        let center = view.canvas_rect().center() + view.offset;
        let sample = |x: f32, y: f32| {
            let point = center + vec2(x, y) * view.zoom;
            image
                .get_pixel(point.x.round() as u32, point.y.round() as u32)
                .0
        };
        assert_eq!(&sample(-120.0, 0.0)[..3], &[200, 30, 40]);
        assert_eq!(&sample(120.0, 0.0)[..3], &[200, 30, 40]);
        assert_eq!(&sample(-165.0, -45.0)[..3], &[200, 30, 40]);
        assert_ne!(&sample(75.0, -45.0)[..3], &[200, 30, 40]);
    }

    #[test]
    fn shape_rounding_inspector_is_localized() {
        for key in [
            "Corner radius",
            "Relative corner radius",
            "Connect at rounded corners",
        ] {
            assert!(i18n::has_translations(key), "{key}");
            for language in i18n::Lang::ALL {
                let translated = i18n::t_in(language, key);
                assert!(!translated.is_empty(), "{language:?}: {key}");
                if language != i18n::Lang::En {
                    assert_ne!(translated, key, "{language:?}");
                }
            }
        }
    }

    #[test]
    fn double_ellipse_inspector_is_localized_accessible_and_undoable() {
        for key in [
            "Double ellipse",
            "Automatic inner inset",
            "Inner outline inset",
        ] {
            assert!(i18n::has_translations(key), "{key}");
            for language in i18n::Lang::ALL {
                assert!(!i18n::t_in(language, key).is_empty(), "{language:?}: {key}");
            }
        }
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut shape = CanvasObject::shape(
            ShapeKind::DoubleEllipse,
            BoardRect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 60.0)),
        );
        shape.style.stroke_width = 17.0;
        let id = doc.doc.add_canvas_object(shape).unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .clone()
        };
        assert_eq!(current(harness.state()).double_ellipse_margin, None);
        let automatic =
            harness.get_by_role_and_label(egui::Role::CheckBox, "Automatic inner inset");
        assert!(!automatic.accesskit_node().is_disabled());
        automatic.click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, Some(5.0));

        harness.get_by_label("Inner outline inset").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Inner outline inset").type_text("8.5");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, Some(8.5));
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, Some(5.0));
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.redo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, Some(5.0));

        harness.get_by_label("Shape").click();
        harness.run_steps(3);
        harness.get_by_label("Ellipse").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, None);
        assert!(harness.query_by_label("Automatic inner inset").is_none());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).double_ellipse_margin, Some(5.0));

        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[id], true)
            .unwrap();
        harness.run_steps(3);
        assert!(
            harness
                .get_by_role_and_label(egui::Role::CheckBox, "Automatic inner inset")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_by_label("Inner outline inset")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn rectangle_sides_inspector_is_localized_keyboard_accessible_and_undoable() {
        use thinoda_core::RectangleSides;

        for key in [
            "Outline sides",
            "Top outline",
            "Right outline",
            "Bottom outline",
            "Left outline",
            "Sides rotate with the shape.",
        ] {
            assert!(i18n::has_translations(key), "{key}");
            for language in i18n::Lang::ALL {
                let translated = i18n::t_in(language, key);
                assert!(!translated.is_empty(), "{language:?}: {key}");
                if language != i18n::Lang::En {
                    assert_ne!(translated, key, "{language:?}: {key}");
                }
            }
        }
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 60.0)),
            ))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .clone()
        };
        assert_eq!(current(harness.state()).rectangle_sides, None);
        for label in [
            "Top outline",
            "Right outline",
            "Bottom outline",
            "Left outline",
        ] {
            assert!(
                !harness
                    .get_by_role_and_label(egui::Role::CheckBox, label)
                    .accesskit_node()
                    .is_disabled(),
                "{label}"
            );
        }
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Top outline")
            .click();
        harness.run_steps(3);
        let partial = RectangleSides {
            top: false,
            ..RectangleSides::default()
        };
        assert_eq!(current(harness.state()).rectangle_sides, Some(partial));
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Top outline")
            .focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Space);
        harness.run_steps(3);
        assert_eq!(
            current(harness.state()).rectangle_sides,
            Some(RectangleSides::default())
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert_eq!(current(harness.state()).rectangle_sides, Some(partial));
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert_eq!(current(harness.state()).rectangle_sides, None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.redo());
        harness.run_steps(2);
        assert_eq!(current(harness.state()).rectangle_sides, Some(partial));

        harness.get_by_label("Shape").click();
        harness.run_steps(3);
        harness.get_by_label("Ellipse").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).rectangle_sides, None);
        assert!(harness.query_by_label("Top outline").is_none());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert_eq!(current(harness.state()).rectangle_sides, Some(partial));
        harness
            .state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .set_canvas_objects_locked(&[id], true)
            .unwrap();
        harness.run_steps(3);
        for label in [
            "Top outline",
            "Right outline",
            "Bottom outline",
            "Left outline",
        ] {
            assert!(
                harness
                    .get_by_role_and_label(egui::Role::CheckBox, label)
                    .accesskit_node()
                    .is_disabled(),
                "{label}"
            );
        }
        assert_eq!(current(harness.state()).rectangle_sides, Some(partial));
    }

    #[test]
    fn stencil_inspector_hides_outline_options_and_converts_to_built_in_shapes() {
        let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
        let definition = package.definition("folder").unwrap();
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .add_canvas_object(thinoda_core::stencil_object::new_object(
                package,
                definition,
                Vec2::new(100.0, 100.0),
            ))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .clone()
        };
        assert_eq!(
            harness.get_by_label("Shape").value().as_deref(),
            Some("Folder")
        );
        assert!(harness.query_by_label("Top outline").is_none());

        // Picking the fallback kind itself still converts the stencil.
        harness.get_by_label("Shape").click();
        harness.run_steps(3);
        harness
            .get_all_by_label("Rectangle")
            .last()
            .unwrap()
            .click();
        harness.run_steps(3);
        let converted = current(harness.state());
        assert!(converted.stencil.is_none());
        assert!(matches!(
            converted.kind,
            CanvasObjectKind::Shape {
                shape: ShapeKind::Rectangle,
                ..
            }
        ));
        assert!(harness.query_by_label("Top outline").is_some());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert!(current(harness.state()).stencil.is_some());
    }

    #[test]
    fn software_header_properties_localize_the_installed_definition() {
        let mut app = ThinodaApp::headless();
        app.new_doc(thinoda_core::templates::instantiate("software-handoff"));
        let root = *app
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .scene
            .containers
            .first()
            .unwrap();
        app.doc_mut().unwrap().view.select_board_object(root);
        let previous = i18n::lang();
        i18n::set_lang(i18n::Lang::De);
        let mut h = container_properties_harness(app);
        let found = h
            .query_by_role_and_label(
                egui::Role::SpinButton,
                i18n::t_in(i18n::Lang::De, "Header height"),
            )
            .is_some();
        i18n::set_lang(previous);
        assert!(found);
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::SpinButton, "Header height")
            .click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(egui::Role::SpinButton, "Header height")
            .type_text("55");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(
            h.state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(root)
                .unwrap()
                .stencil
                .as_ref()
                .unwrap()
                .parameters
                .get("headerHeight"),
            Some(&55.0)
        );
        assert!(h.state_mut().doc_mut().unwrap().doc.undo());
        assert!(
            h.state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(root)
                .unwrap()
                .stencil
                .as_ref()
                .unwrap()
                .parameters
                .is_empty()
        );
    }

    #[test]
    fn stencil_parameter_inspector_edits_defaults_and_is_undoable() {
        let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
        let definition = package.definition("folder").unwrap();
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .doc
            .add_canvas_object(thinoda_core::stencil_object::new_object(
                package,
                definition,
                Vec2::new(100.0, 100.0),
            ))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .stencil
                .as_ref()
                .unwrap()
                .parameters
                .clone()
        };
        assert!(harness.query_by_label("Stencil parameters").is_some());
        assert_eq!(
            harness
                .get_by_role_and_label(egui::Role::SpinButton, "Tab width")
                .value()
                .as_deref(),
            Some("40.0")
        );
        let width = harness.get_by_role_and_label(egui::Role::SpinButton, "Tab width");
        width.click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get_by_role_and_label(egui::Role::SpinButton, "Tab width")
            .type_text("55");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(current(harness.state()).get("tabWidth"), Some(&55.0));

        harness
            .get_by_role_and_label(egui::Role::ComboBox, "Tab position")
            .click();
        harness.run_steps(2);
        harness.get_by_label("Right").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).get("tabPosition"), Some(&1.0));

        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert_eq!(current(harness.state()).get("tabPosition"), None);
        assert_eq!(current(harness.state()).get("tabWidth"), Some(&55.0));
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        assert!(current(harness.state()).is_empty());
    }

    #[test]
    fn shape_rounding_inspector_is_accessible_and_undoable() {
        use thinoda_core::{DrawioRectangleStencil, ShapeRounding};

        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut shape = CanvasObject::shape(
            ShapeKind::RoundedRectangle,
            BoardRect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 60.0)),
        );
        let rounding = ShapeRounding {
            radius: 15.0,
            stencil: DrawioRectangleStencil::Forms,
            ..Default::default()
        };
        shape.rounding = Some(rounding);
        let id = doc.doc.add_canvas_object(shape).unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        assert!(
            !harness
                .get_by_label("Corner radius")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("Corner radius").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Corner radius").type_text("28");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .clone()
        };
        assert_eq!(current(harness.state()).rounding.unwrap().radius, 28.0);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).rounding, Some(rounding));
        for (text, expected) in [
            ("15.6", 16.0),
            ("-10", 0.0),
            ("1000001", MAX_BOARD_COORDINATE),
        ] {
            harness.get_by_label("Corner radius").click();
            harness.run_steps(2);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.get_by_label("Corner radius").type_text(text);
            harness.key_press(egui::Key::Enter);
            harness.run_steps(3);
            assert_eq!(current(harness.state()).rounding.unwrap().radius, expected);
            assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
            harness.run_steps(3);
            assert_eq!(current(harness.state()).rounding, Some(rounding));
        }
        harness.get_by_label("Shape").click();
        harness.run_steps(3);
        harness.get_by_label("Ellipse").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).rounding, None);
        assert!(harness.query_by_label("Corner radius").is_none());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).rounding, Some(rounding));
    }

    #[test]
    fn drawio_rounding_inspector_edits_modes_and_perimeter_with_undo() {
        use thinoda_core::{DrawioRectangleStencil, ShapeRounding};

        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut shape = CanvasObject::shape(
            ShapeKind::RoundedRectangle,
            BoardRect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 60.0)),
        );
        shape.rounding = Some(ShapeRounding {
            radius: 30.0,
            stencil: DrawioRectangleStencil::Standard,
            mode: ShapeRoundingMode::Relative,
            rounded_perimeter: true,
        });
        let id = doc.doc.add_canvas_object(shape).unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let rounding = |app: &ThinodaApp| {
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .rounding
                .unwrap()
        };
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Relative corner radius")
            .click();
        harness.run_steps(3);
        assert_eq!(
            rounding(harness.state()).mode,
            ShapeRoundingMode::AbsoluteArc
        );
        assert!((rounding(harness.state()).radius - 36.0).abs() < 0.001);
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Relative corner radius")
            .click();
        harness.run_steps(3);
        assert_eq!(rounding(harness.state()).mode, ShapeRoundingMode::Relative);
        assert!((rounding(harness.state()).radius - 30.0).abs() < 0.001);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(
            rounding(harness.state()).mode,
            ShapeRoundingMode::AbsoluteArc
        );
        assert!((rounding(harness.state()).radius - 36.0).abs() < 0.001);
        harness.get_by_label("Corner radius").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Corner radius").type_text("12.5");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert!((rounding(harness.state()).radius - 25.0).abs() < 0.001);
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Connect at rounded corners")
            .click();
        harness.run_steps(3);
        assert!(!rounding(harness.state()).rounded_perimeter);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert!(rounding(harness.state()).rounded_perimeter);
    }

    #[test]
    fn connector_marker_inspector_is_accessible_and_undoable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        connector.end_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Open,
        });
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        assert!(
            harness
                .get_by_label("Start arrow style")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Block arrow").click();
        harness.run_steps(3);
        let current = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind;
        let CanvasObjectKind::Connector(current) = current else {
            panic!("expected connector");
        };
        assert_eq!(current.end_marker.unwrap().kind, ConnectorMarkerKind::Block);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(2);
        let current = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind;
        let CanvasObjectKind::Connector(current) = current else {
            panic!("expected connector");
        };
        assert_eq!(current.end_marker.unwrap().kind, ConnectorMarkerKind::Open);
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Arrow at end")
            .click();
        harness.run_steps(3);
        let current = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind;
        let CanvasObjectKind::Connector(current) = current else {
            panic!("expected connector");
        };
        assert!(!current.arrow_end);
        assert_eq!(current.end_marker, None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        let current = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind;
        let CanvasObjectKind::Connector(current) = current else {
            panic!("expected connector");
        };
        assert_eq!(current.end_marker.unwrap().kind, ConnectorMarkerKind::Open);
    }

    #[test]
    fn connector_inspector_selects_classic_thin_and_legacy_arrows() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        for (label, kind) in [
            ("Classic arrow", Some(ConnectorMarkerKind::Classic)),
            ("Thin classic arrow", Some(ConnectorMarkerKind::ClassicThin)),
            ("Thin open arrow", Some(ConnectorMarkerKind::OpenThin)),
            ("Thin block arrow", Some(ConnectorMarkerKind::BlockThin)),
            ("Diamond", Some(ConnectorMarkerKind::Diamond)),
            ("Thin diamond", Some(ConnectorMarkerKind::DiamondThin)),
            ("Oval", Some(ConnectorMarkerKind::Oval)),
            ("Half circle", Some(ConnectorMarkerKind::HalfCircle)),
            ("Bar", Some(ConnectorMarkerKind::BaseDash)),
            ("Diagonal bar", Some(ConnectorMarkerKind::Dash)),
            ("ER one to many", Some(ConnectorMarkerKind::ErOneToMany)),
            ("Async arrow", Some(ConnectorMarkerKind::Async)),
            (
                "SysML package containment",
                Some(ConnectorMarkerKind::SysmlPackCont),
            ),
            ("Legacy triangle", None),
        ] {
            harness.get_by_label("End arrow style").click();
            harness.run_steps(3);
            harness.get_by_label(label).scroll_to_me();
            harness.run_steps(3);
            harness.get_by_label(label).click();
            harness.run_steps(3);
            let CanvasObjectKind::Connector(current) = &harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            assert_eq!(current.end_marker.map(|marker| marker.kind), kind);
        }
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        let CanvasObjectKind::Connector(current) = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind
        else {
            panic!("expected connector");
        };
        assert_eq!(
            current.end_marker.unwrap().kind,
            ConnectorMarkerKind::SysmlPackCont
        );
    }

    #[test]
    fn connector_inspector_adds_positions_and_removes_labels() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 1600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let connector = |harness: &Harness<'_, ThinodaApp>| {
            let CanvasObjectKind::Connector(current) = &harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            current.clone()
        };
        harness.get_by_label("Position main label").click();
        harness.run_steps(3);
        assert_eq!(
            connector(&harness).label_placement,
            Some(ConnectorLabelPlacement::default())
        );
        harness.get_by_label("Add label").click();
        harness.run_steps(3);
        let current = connector(&harness);
        assert_eq!(current.extra_labels.len(), 1);
        assert_eq!(current.extra_labels[0].text, "Label");
        assert!(current.extra_labels[0].placement.is_valid());
        harness.get_by_label("Edit label formatting 1").click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .view
                .editing_board_label_target(),
            Some(thinoda_canvas::BoardLabelTarget {
                object: id,
                extra_label: Some(0)
            })
        );
        harness.state_mut().doc_mut().unwrap().view.cancel_edit();
        harness.get_by_label("Remove label").click();
        harness.run_steps(3);
        assert!(connector(&harness).extra_labels.is_empty());
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(connector(&harness).extra_labels.len(), 1);
    }

    #[test]
    fn connector_inspector_preserves_pending_extra_label_edits() {
        struct State {
            app: ThinodaApp,
            inspector: bool,
        }

        for action in [
            "Position main label",
            "Add label",
            "Remove label",
            "Edit active label",
            "Remove active label",
        ] {
            let mut app = ThinodaApp::headless();
            let doc = app.doc_mut().unwrap();
            let mut connector = CanvasConnector::new(
                Endpoint::Point(Vec2::new(-100.0, -180.0)),
                Endpoint::Point(Vec2::new(100.0, -180.0)),
            );
            connector.extra_labels = vec![
                ConnectorLabel {
                    text: "First".into(),
                    ..Default::default()
                },
                ConnectorLabel {
                    text: "Second".into(),
                    ..Default::default()
                },
            ];
            let id = doc
                .doc
                .add_canvas_object(CanvasObject::connector(connector))
                .unwrap();
            doc.view.select_board_object(id);
            assert!(doc.view.begin_board_extra_label(&doc.doc, id, 1));
            let mut harness = Harness::builder()
                .with_size(vec2(800.0, 1600.0))
                .build_ui_state(
                    |ui, state: &mut State| {
                        if state.inspector {
                            state.app.board_object_properties(ui);
                        } else {
                            let doc = state.app.doc_mut().unwrap();
                            thinoda_canvas::MapCanvas::show(ui, &mut doc.doc, &mut doc.view);
                        }
                    },
                    State {
                        app,
                        inspector: false,
                    },
                );
            harness.run_steps(3);
            harness
                .get_by_label("Board object label")
                .type_text("Edited");
            harness.run_steps(2);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
            harness.run_steps(2);
            assert!(
                harness
                    .state()
                    .app
                    .doc()
                    .unwrap()
                    .view
                    .has_board_label_changes()
            );
            harness.state_mut().inspector = true;
            harness.run_steps(2);
            match action {
                "Edit active label" => harness
                    .get_all_by_label("Label text")
                    .nth(1)
                    .unwrap()
                    .type_text("Inspector edit"),
                "Remove active label" => harness
                    .get_all_by_label("Remove label")
                    .nth(1)
                    .unwrap()
                    .click(),
                _ => harness.get_all_by_label(action).next().unwrap().click(),
            }
            harness.run_steps(3);

            if action == "Edit active label" {
                let doc = harness.state().app.doc().unwrap();
                assert!(doc.view.has_board_label_changes());
                let CanvasObjectKind::Connector(connector) =
                    &doc.doc.sheet().canvas.object(id).unwrap().kind
                else {
                    panic!("expected connector");
                };
                assert_eq!(connector.extra_labels[1].text, "Second");
                continue;
            }
            if action == "Remove active label" {
                assert!(harness.state_mut().app.doc_mut().unwrap().doc.undo());
            }
            let doc = harness.state().app.doc().unwrap();
            let CanvasObjectKind::Connector(connector) =
                &doc.doc.sheet().canvas.object(id).unwrap().kind
            else {
                panic!("expected connector");
            };
            let index = usize::from(action != "Remove label");
            assert_eq!(connector.extra_labels[index].text, "Edited", "{action}");
            assert_eq!(
                connector.extra_labels[index]
                    .rich_text
                    .as_ref()
                    .unwrap()
                    .runs[0]
                    .style
                    .bold,
                Some(true),
                "{action}"
            );
        }
    }

    #[test]
    fn sankey_inspector_can_add_and_edit_positioned_labels() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let book = thinoda_core::templates::instantiate("sankey-budget");
        let id = book.active().canvas.objects[0].id;
        doc.doc = thinoda_core::Document::new(book);
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 1600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness.get_by_label("Add label").click();
        harness.run_steps(3);
        harness.get_by_label("Edit label formatting 1").click();
        harness.run_steps(3);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .view
                .editing_board_label_target(),
            Some(thinoda_canvas::BoardLabelTarget {
                object: id,
                extra_label: Some(0)
            })
        );
    }

    #[test]
    fn connector_marker_menu_scrolls_to_last_marker_with_the_mouse() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        let before = harness.get_by_label("SysML package containment").rect();
        harness.hover_at(harness.get_by_label("Legacy triangle").rect().center());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -4000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(15);
        let after = harness.get_by_label("SysML package containment").rect();
        assert!(
            after.top() < before.top(),
            "before={before:?}, after={after:?}"
        );
        assert!(harness.ctx.content_rect().contains(after.center()));
        harness.get_by_label("SysML package containment").click();
        harness.run_steps(3);
        let CanvasObjectKind::Connector(current) = &harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .kind
        else {
            panic!("expected connector");
        };
        assert_eq!(
            current.end_marker.unwrap().kind,
            ConnectorMarkerKind::SysmlPackCont
        );
    }

    #[test]
    fn connector_line_jump_inspector_is_accessible_undoable_and_copyable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector.clone()))
            .unwrap();
        let other = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let jumps = |app: &ThinodaApp, id| {
            let CanvasObjectKind::Connector(connector) = &app
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            connector.line_jumps
        };
        assert!(harness.query_by_label("Line jump size").is_none());
        harness.get_by_label("Line jumps").click();
        harness.run_steps(3);
        harness.get_by_label("Sharp jumps").click();
        harness.run_steps(3);
        assert_eq!(
            jumps(harness.state(), id),
            Some(LineJumps::new(LineJumpStyle::Sharp))
        );
        harness.get_by_label("Line jump size").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Line jump size").type_text("12.6");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        let expected = Some(LineJumps {
            style: LineJumpStyle::Sharp,
            size: 13.0,
        });
        assert_eq!(jumps(harness.state(), id), expected);
        let style = {
            let doc = harness.state().doc().unwrap();
            BoardStyleClipboard::from_object(doc.doc.sheet().canvas.object(id).unwrap())
        };
        let mut pasted = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(other)
            .unwrap()
            .clone();
        style.apply(&mut pasted);
        let CanvasObjectKind::Connector(pasted) = pasted.kind else {
            panic!("expected connector");
        };
        assert_eq!(pasted.line_jumps, expected);
        harness.get_by_label("Line jumps").click();
        harness.run_steps(3);
        harness.get_by_label("No line jumps").click();
        harness.run_steps(3);
        assert_eq!(jumps(harness.state(), id), None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(jumps(harness.state(), id), expected);
    }

    #[test]
    fn connector_edge_shape_inspector_switches_parameters_and_is_copyable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector.clone()))
            .unwrap();
        let other = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let shape = |app: &ThinodaApp, id| {
            let CanvasObjectKind::Connector(connector) = &app
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            connector.edge_shape
        };
        assert!(harness.query_by_label("Start width").is_none());
        harness.get_by_label("Line shape").click();
        harness.run_steps(3);
        harness.get_by_label("Flexible arrow").click();
        harness.run_steps(3);
        assert_eq!(
            shape(harness.state(), id),
            Some(EdgeShape::new(EdgeShapeKind::FlexArrow))
        );
        harness.get_by_label("Start width").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Start width").type_text("30");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        assert_eq!(shape(harness.state(), id).unwrap().start_width, Some(30.0));
        // Switching to a kind without end widths drops them.
        harness.get_by_label("Line shape").click();
        harness.run_steps(3);
        harness.get_by_label("Pipe").click();
        harness.run_steps(3);
        assert_eq!(
            shape(harness.state(), id),
            Some(EdgeShape::new(EdgeShapeKind::Pipe))
        );
        assert!(harness.query_by_label("Start width").is_none());
        assert!(harness.query_by_label("Line shape width").is_some());
        let style = {
            let doc = harness.state().doc().unwrap();
            BoardStyleClipboard::from_object(doc.doc.sheet().canvas.object(id).unwrap())
        };
        let mut pasted = harness
            .state()
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(other)
            .unwrap()
            .clone();
        style.apply(&mut pasted);
        let CanvasObjectKind::Connector(pasted) = pasted.kind else {
            panic!("expected connector");
        };
        assert_eq!(pasted.edge_shape, Some(EdgeShape::new(EdgeShapeKind::Pipe)));
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(
            shape(harness.state(), id).unwrap().kind,
            EdgeShapeKind::FlexArrow
        );
    }

    #[test]
    fn connector_marker_size_inspector_is_accessible_and_undoable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        connector.end_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Open,
        });
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        assert!(
            harness
                .get_by_label("Start arrow size")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label("End arrow size").click();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("End arrow size").type_text("12.5");
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            let CanvasObjectKind::Connector(connector) = &app
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            connector.clone()
        };
        assert_eq!(current(harness.state()).end_marker_size, Some(12.5));
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Classic arrow").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).end_marker_size, Some(12.5));
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Legacy triangle").click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).end_marker_size, None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(current(harness.state()).end_marker_size, Some(12.5));
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Arrow at end")
            .click();
        harness.run_steps(3);
        assert_eq!(current(harness.state()).end_marker_size, None);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert_eq!(current(harness.state()).end_marker_size, Some(12.5));
        harness.run_steps(3);
        for (text, expected) in [
            ("6", None),
            ("-10", Some(0.0)),
            ("1000", Some(MAX_CONNECTOR_MARKER_SIZE)),
        ] {
            harness.get_by_label("End arrow size").click();
            harness.run_steps(2);
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            harness.get_by_label("End arrow size").type_text(text);
            harness.key_press(egui::Key::Enter);
            harness.run_steps(3);
            assert_eq!(current(harness.state()).end_marker_size, expected, "{text}");
        }
    }

    #[test]
    fn connector_marker_fill_inspector_is_independent_and_undoable() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        connector.arrow_start = true;
        connector.start_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Block,
        });
        connector.end_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Classic,
        });
        let id = doc
            .doc
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        doc.view.select_board_object(id);
        let mut harness = Harness::builder()
            .with_size(vec2(450.0, 700.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.board_object_properties(ui);
                },
                app,
            );
        harness.run_steps(3);
        let current = |app: &ThinodaApp| {
            let CanvasObjectKind::Connector(connector) = &app
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .kind
            else {
                panic!("expected connector");
            };
            connector.clone()
        };
        for label in ["Fill start arrow", "Fill end arrow"] {
            assert!(!harness.get_by_label(label).accesskit_node().is_disabled());
        }
        harness.get_by_label("Fill start arrow").click();
        harness.run_steps(3);
        assert!(current(harness.state()).start_marker_unfilled);
        assert!(!current(harness.state()).end_marker_unfilled);
        harness.get_by_label("Fill end arrow").click();
        harness.run_steps(3);
        assert!(current(harness.state()).end_marker_unfilled);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert!(current(harness.state()).start_marker_unfilled);
        assert!(!current(harness.state()).end_marker_unfilled);
        harness.get_by_label("Fill end arrow").click();
        harness.run_steps(3);

        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Open arrow").click();
        harness.run_steps(3);
        assert!(
            harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(current(harness.state()).end_marker_unfilled);
        for (label, kind) in [
            ("Bar", ConnectorMarkerKind::BaseDash),
            ("Diagonal bar", ConnectorMarkerKind::Dash),
            ("Cross", ConnectorMarkerKind::Cross),
            ("ER many", ConnectorMarkerKind::ErMany),
        ] {
            harness.get_by_label("End arrow style").click();
            harness.run_steps(3);
            harness.get_by_label(label).scroll_to_me();
            harness.run_steps(3);
            harness.get_by_label(label).click();
            harness.run_steps(3);
            assert!(
                harness
                    .get_by_label("Fill end arrow")
                    .accesskit_node()
                    .is_disabled(),
                "{label}"
            );
            assert!(current(harness.state()).end_marker_unfilled);
            assert_eq!(current(harness.state()).end_marker.unwrap().kind, kind);
        }
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Oval").scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label("Oval").click();
        harness.run_steps(3);
        assert!(
            !harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(current(harness.state()).end_marker_unfilled);
        assert_eq!(
            current(harness.state()).end_marker.unwrap().kind,
            ConnectorMarkerKind::Oval
        );

        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Half circle").scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label("Half circle").click();
        harness.run_steps(3);
        assert!(
            harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(current(harness.state()).end_marker_unfilled);
        assert_eq!(
            current(harness.state()).end_marker.unwrap().kind,
            ConnectorMarkerKind::HalfCircle
        );
        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Oval").scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label("Oval").click();
        harness.run_steps(3);
        assert_eq!(
            current(harness.state()).end_marker.unwrap().kind,
            ConnectorMarkerKind::Oval
        );
        assert!(current(harness.state()).end_marker_unfilled);
        assert!(
            !harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(
            current(harness.state()).end_marker.unwrap().kind,
            ConnectorMarkerKind::HalfCircle
        );
        assert!(current(harness.state()).end_marker_unfilled);
        assert!(
            harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );

        harness.get_by_label("End arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Legacy triangle").scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label("Legacy triangle").click();
        harness.run_steps(3);
        assert!(
            harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(!current(harness.state()).end_marker_unfilled);
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert!(current(harness.state()).end_marker_unfilled);
        harness
            .get_by_role_and_label(egui::Role::CheckBox, "Arrow at end")
            .click();
        harness.run_steps(3);
        assert!(!current(harness.state()).end_marker_unfilled);
        assert!(
            harness
                .get_by_label("Fill end arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        assert!(current(harness.state()).end_marker_unfilled);

        harness.run_steps(3);
        harness.get_by_label("Start arrow style").click();
        harness.run_steps(3);
        harness.get_by_label("Bar").scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label("Bar").click();
        harness.run_steps(3);
        assert_eq!(
            current(harness.state()).start_marker.unwrap().kind,
            ConnectorMarkerKind::BaseDash
        );
        assert!(current(harness.state()).start_marker_unfilled);
        assert!(
            harness
                .get_by_label("Fill start arrow")
                .accesskit_node()
                .is_disabled()
        );
        assert!(harness.state_mut().doc_mut().unwrap().doc.undo());
        harness.run_steps(3);
        assert_eq!(
            current(harness.state()).start_marker.unwrap().kind,
            ConnectorMarkerKind::Block
        );
        assert!(current(harness.state()).start_marker_unfilled);
        assert!(
            !harness
                .get_by_label("Fill start arrow")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn object_styles_copy_atomically_without_copying_content_or_geometry() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let doc = app.doc_mut().unwrap();
        let mut shape = CanvasObject::shape(
            ShapeKind::Rectangle,
            BoardRect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        shape.style.fill = Some(Color::rgba(20, 40, 60, 255));
        shape.style.opacity = 0.6;
        if let CanvasObjectKind::Shape { label, .. } = &mut shape.kind {
            *label = "Source".into();
        }
        let source = doc.doc.add_canvas_object(shape).unwrap();
        let targets = [150.0, 300.0].map(|x| {
            let mut shape = CanvasObject::shape(
                ShapeKind::Ellipse,
                BoardRect::from_center_size(Vec2::new(x, 0.0), Vec2::new(60.0, 40.0)),
            );
            shape.alt_text = "Keep this description".into();
            doc.doc.add_canvas_object(shape).unwrap()
        });
        doc.view.select_board_object(source);
        app.exec(&ctx, Cmd::CopyStyle);
        let doc = app.doc_mut().unwrap();
        doc.view.board_selection = targets.to_vec();
        let before = doc.doc.sheet().clone();
        assert!(app.command_available(&Cmd::PasteStyle));
        app.exec(&ctx, Cmd::PasteStyle);
        let doc = app.doc().unwrap();
        for id in targets {
            let object = doc.doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.style.fill, Some(Color::rgba(20, 40, 60, 255)));
            assert_eq!(object.style.opacity, 0.6);
            assert_eq!(object.rect, before.canvas.object(id).unwrap().rect);
            assert_eq!(object.alt_text, "Keep this description");
            assert!(matches!(
                object.kind,
                CanvasObjectKind::Shape {
                    shape: ShapeKind::Ellipse,
                    ..
                }
            ));
        }
        assert!(app.doc_mut().unwrap().doc.undo());
        assert_eq!(app.doc().unwrap().doc.sheet(), &before);
    }

    #[test]
    fn object_style_paste_rejects_incompatible_and_locked_targets() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let doc = app.doc_mut().unwrap();
        let source = doc
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Rectangle,
                BoardRect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
            ))
            .unwrap();
        let target = doc
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Ellipse,
                BoardRect::from_center_size(Vec2::new(200.0, 0.0), Vec2::new(120.0, 80.0)),
            ))
            .unwrap();
        let connector = doc
            .doc
            .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
                Endpoint::Point(Vec2::ZERO),
                Endpoint::Point(Vec2::new(200.0, 0.0)),
            )))
            .unwrap();
        doc.view.select_board_object(source);
        app.exec(&ctx, Cmd::CopyStyle);
        app.doc_mut().unwrap().view.select_board_object(connector);
        assert!(!app.command_available(&Cmd::PasteStyle));
        let doc = app.doc_mut().unwrap();
        doc.doc.set_canvas_objects_locked(&[target], true).unwrap();
        doc.view.select_board_object(target);
        assert!(!app.command_available(&Cmd::PasteStyle));
    }

    #[test]
    fn connector_and_ink_style_copy_keeps_endpoints_labels_and_samples() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let doc = app.doc_mut().unwrap();
        let mut source = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        source.route = ConnectorRoute::Curve;
        source.arrow_start = true;
        source.start_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Block,
        });
        source.end_marker = Some(ConnectorMarker {
            kind: ConnectorMarkerKind::Open,
        });
        source.start_marker_size = Some(12.5);
        source.end_marker_size = Some(0.0);
        source.start_marker_unfilled = true;
        source.end_marker_unfilled = true;
        source.color = Some(Color::rgba(30, 60, 90, 255));
        source.width = 4.0;
        let source = doc
            .doc
            .add_canvas_object(CanvasObject::connector(source))
            .unwrap();
        let mut target = CanvasConnector::new(
            Endpoint::Point(Vec2::new(0.0, 100.0)),
            Endpoint::Point(Vec2::new(100.0, 100.0)),
        );
        target.label = "Keep connector".into();
        let target = doc
            .doc
            .add_canvas_object(CanvasObject::connector(target))
            .unwrap();
        let ink_source = doc
            .doc
            .add_canvas_object(CanvasObject::ink(InkStroke::new(
                InkTool::Highlighter,
                Color::rgba(200, 80, 20, 255),
                7.0,
                vec![Vec2::ZERO, Vec2::new(50.0, 50.0)],
            )))
            .unwrap();
        let ink_target = doc
            .doc
            .add_canvas_object(CanvasObject::ink(InkStroke::new(
                InkTool::Pen,
                Color::BLACK,
                2.0,
                vec![Vec2::new(300.0, 0.0), Vec2::new(350.0, 50.0)],
            )))
            .unwrap();
        let before_target = doc.doc.sheet().canvas.object(target).unwrap().clone();
        let before_ink = doc.doc.sheet().canvas.object(ink_target).unwrap().clone();
        doc.view.select_board_object(source);
        app.exec(&ctx, Cmd::CopyStyle);
        app.doc_mut().unwrap().view.select_board_object(target);
        app.exec(&ctx, Cmd::PasteStyle);
        let CanvasObjectKind::Connector(connector) = &app
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(target)
            .unwrap()
            .kind
        else {
            panic!("expected connector");
        };
        let CanvasObjectKind::Connector(before) = &before_target.kind else {
            panic!("expected connector");
        };
        assert_eq!(
            (connector.from, connector.to, &connector.label),
            (before.from, before.to, &before.label)
        );
        assert_eq!(connector.route, ConnectorRoute::Curve);
        assert!(connector.arrow_start);
        assert_eq!(
            connector.start_marker.unwrap().kind,
            ConnectorMarkerKind::Block
        );
        assert_eq!(
            connector.end_marker.unwrap().kind,
            ConnectorMarkerKind::Open
        );
        assert_eq!(connector.start_marker_size, Some(12.5));
        assert_eq!(connector.end_marker_size, Some(0.0));
        assert!(connector.start_marker_unfilled);
        assert!(connector.end_marker_unfilled);
        assert_eq!(connector.width, 4.0);
        assert!(app.doc_mut().unwrap().doc.undo());
        assert_eq!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .object(target)
                .unwrap(),
            &before_target
        );
        assert!(app.doc_mut().unwrap().doc.redo());
        app.doc_mut().unwrap().view.select_board_object(ink_source);
        app.exec(&ctx, Cmd::CopyStyle);
        app.doc_mut().unwrap().view.select_board_object(ink_target);
        app.exec(&ctx, Cmd::PasteStyle);
        let CanvasObjectKind::Ink(ink) = &app
            .doc()
            .unwrap()
            .doc
            .sheet()
            .canvas
            .object(ink_target)
            .unwrap()
            .kind
        else {
            panic!("expected ink");
        };
        let CanvasObjectKind::Ink(before) = &before_ink.kind else {
            panic!("expected ink");
        };
        assert_eq!(ink.points, before.points);
        assert_eq!(ink.tool, InkTool::Highlighter);
        assert_eq!(ink.width, 7.0);
        assert_eq!(ink.color, Color::rgba(200, 80, 20, 255));
    }

    #[test]
    fn card_style_copy_preserves_dimensions_and_is_undoable() {
        let mut app = ThinodaApp::headless();
        let ctx = Context::default();
        let doc = app.doc_mut().unwrap();
        let (source, target) = doc
            .doc
            .edit_sheet("Cards", |sheet| {
                let source = sheet.add_floating("Source", Vec2::ZERO);
                let target = sheet.add_floating("Target", Vec2::new(200.0, 0.0));
                let mut first = Card::new(CardKind::Sticky, Vec2::new(100.0, 100.0));
                first.color = Some(Color::rgba(20, 40, 60, 255));
                sheet
                    .set_topic_card(source, Some(first))
                    .map_err(thinoda_core::EditError::Invalid)?;
                sheet
                    .set_topic_card(
                        target,
                        Some(Card::new(CardKind::Sticky, Vec2::new(150.0, 90.0))),
                    )
                    .map_err(thinoda_core::EditError::Invalid)?;
                Ok((source, target))
            })
            .unwrap();
        doc.view.select_only(source);
        app.exec(&ctx, Cmd::CopyStyle);
        let doc = app.doc_mut().unwrap();
        doc.view.select_only(target);
        let before = doc.doc.sheet().clone();
        app.exec(&ctx, Cmd::PasteStyle);
        let card = app
            .doc()
            .unwrap()
            .doc
            .sheet()
            .topic(target)
            .unwrap()
            .card
            .unwrap();
        assert_eq!(card.color, Some(Color::rgba(20, 40, 60, 255)));
        assert_eq!(card.size, Vec2::new(150.0, 90.0));
        assert!(app.doc_mut().unwrap().doc.undo());
        assert_eq!(app.doc().unwrap().doc.sheet(), &before);
    }
}
