//! # thinoda-core
//!
//! UI-independent heart of Thinoda:
//!
//! * [`model`] – workbook / sheet / topic data model (XMind compatible concepts)
//! * [`document`] – snapshot based undo/redo history (operations live in [`edit`])
//! * [`layout`] – structure layouts (mind map, logic chart, org chart, tree, timeline)
//! * [`navigation`], [`search`], [`outline`], [`clipboard`] – editing helpers
//! * [`markers`], [`theme`], [`templates`] – built-in catalogs
//!
//! The crate has no GUI dependency so it can be reused by companion apps,
//! command line tools and servers.

pub mod board;
pub mod board_layers;
mod board_semantics;
pub mod clipboard;
pub mod custom_theme;
pub mod data_table;
pub mod document;
pub mod drawio_passthrough;
pub mod edit;
pub mod equations;
pub mod fim;
pub mod geometry;
pub mod graph_layout;
pub mod images;
pub mod label_style;
pub mod layout;
pub mod link_policy;
pub mod markers;
pub mod markup;
pub mod mathml;
pub mod matrix_layout;
pub mod model;
pub mod navigation;
pub mod notes;
pub mod numbering;
pub mod object_data;
pub mod outline;
pub mod presentation;
pub mod quick_styles;
pub mod resources;
pub mod rich_text;
pub mod rich_text_draft;
pub mod sankey;
pub mod scene;
pub mod scene_hierarchy;
pub mod scene_layout;
pub mod scene_table;
pub mod schedule;
pub mod search;
pub mod semantic;
pub mod shape_style;
pub mod smart_diagram;
mod smart_diagram_layout;
pub mod smart_object;
pub mod smart_view;
pub mod stencil;
pub mod stencil_object;
pub mod templates;
pub mod theme;
pub mod timeline;
pub mod todo;

pub use board::{
    Band, BoardSettings, CanvasConnector, CanvasGroup, CanvasGroupId, CanvasLayer, CanvasObject,
    CanvasObjectId, CanvasObjectKind, Card, CardKind, ConnectorLabel, ConnectorLabelPlacement,
    ConnectorMarker, ConnectorMarkerKind, ConnectorPort, ConnectorRoute, DrawioRectangleStencil,
    EdgeShape, EdgeShapeKind, Endpoint, GridKind, InkStroke, InkTool, LineJumpStyle, LineJumps,
    ObjectStyle, RectangleSides, RootProjection, ShapeKind, ShapeRounding, ShapeRoundingMode,
    SheetRootMode, ZOrder,
};
pub use board_layers::{BoardLayer, BoardLayerId};
pub use document::Document;
pub use edit::{EditError, EditResult};
pub use geometry::{Color, Rect, Vec2};
pub use layout::{
    ApproxMeasure, Layout, LinkHitRect, MarkupLayout, MarkupLine, MarkupShapeRun,
    PositionedMarkupRun, TextMeasure, TopicLayout, layout_sheet, shape_markup_runs,
};
pub use markup::{
    DiagnosticKind as MarkupDiagnosticKind, MarkupDiagnostic, MarkupDoc, MarkupProfile, MarkupRun,
    MarkupSyntax, MarkupTextStyle,
};
pub use model::{
    AttachChildError, Boundary, BoundaryId, BranchSide, ChildRange, LineShape,
    MAX_PRESENTATION_COORDINATE, MAX_PRESENTATION_NAME_BYTES, MAX_PRESENTATION_SLIDES,
    MAX_ZONE_MEMBERSHIPS, MAX_ZONES, MIN_ZONE_SIZE, Presentation, PresentationScope,
    PresentationSlide, PresentationSource, Relationship, RelationshipId, Sheet, SlideFrame,
    SlideId, Structure, Subtree, Summary, SummaryId, TextAlign, Topic, TopicId, TopicShape,
    TopicStyle, Workbook, Zone, ZoneId, automatic_zone_color,
};
pub use outline::OutlineNode;
pub use presentation::{ResolvedPresentationSlide, resolve_presentation_slide};
pub use rich_text::{
    InlineBaseline, InlineParagraph, InlineText, InlineTextRun, InlineTextStyle, ListKind,
    MAX_INLINE_FONT_FAMILY_BYTES, MAX_INLINE_FONT_SIZE, MAX_INLINE_TEXT_CHARS,
    MAX_INLINE_TEXT_PARAGRAPHS, MAX_INLINE_TEXT_RUNS, MIN_INLINE_FONT_SIZE,
};
pub use scene::{
    Scene, SceneBand, SceneHit, SceneId, SceneItem, build_scene, connector_path, topic_clip_zone,
};
pub use scene_layout::{
    ContainerLayout, ContainerLayoutPolicy, HeaderPolicy, HeaderSide, SceneLayoutError, StackAxis,
    StackResizePolicy, preview_child_layout,
};
pub use schedule::{
    ComputedTask, LocalDate, MAX_CALENDAR_EXCEPTIONS, MAX_SCHEDULED_TASKS, MAX_TASK_DEPENDENCIES,
    MAX_TASK_DURATION_DAYS, SCHEDULING_VERSION, ScheduleError, SchedulingData, Task,
    TaskDependency, Weekday, WorkCalendar,
};
pub mod attachments;
