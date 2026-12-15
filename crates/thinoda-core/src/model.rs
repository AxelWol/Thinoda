//! Workbook / sheet / topic data model.
//!
//! Topics are stored in an arena (`BTreeMap<TopicId, Topic>`) per sheet. Each topic knows
//! its parent and the ordered list of its children. Concepts and identifiers mirror XMind so
//! that `.xmind` files can be imported and exported with high fidelity.

use crate::board::CanvasObjectId;
use crate::geometry::{Color, Rect, Vec2};
use crate::scene_layout::{ContainerLayout, StackResizePolicy};
use crate::schedule::{SchedulingData, Task, TaskDependency};
use crate::theme::ThemeSettings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}
pub(crate) use id_type;

id_type!(TopicId);
id_type!(RelationshipId);
id_type!(BoundaryId);
id_type!(SummaryId);
id_type!(ZoneId);
id_type!(SlideId);

pub const MAX_ZONES: usize = 256;
pub const MAX_ZONE_MEMBERSHIPS: usize = 4096;
pub const MAX_PRESENTATION_SLIDES: usize = 512;
pub const MIN_ZONE_SIZE: f32 = 100.0;
pub const MAX_PRESENTATION_COORDINATE: f32 = 1_000_000.0;
pub const MAX_PRESENTATION_NAME_BYTES: usize = 256;

/// Layout structure of a map or of a subtree (mixed structures are supported).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Structure {
    #[default]
    MapClockwise,
    MapAnticlockwise,
    MapUnbalanced,
    LogicRight,
    LogicLeft,
    BraceRight,
    BraceLeft,
    OrgDown,
    OrgUp,
    TreeRight,
    TreeLeft,
    TimelineHorizontal,
    TimelineVertical,
    FishboneRight,
    FishboneLeft,
    Matrix,
    TreeTable,
}

impl Structure {
    pub const ALL: [Structure; 17] = [
        Structure::MapClockwise,
        Structure::MapAnticlockwise,
        Structure::MapUnbalanced,
        Structure::LogicRight,
        Structure::LogicLeft,
        Structure::BraceRight,
        Structure::BraceLeft,
        Structure::OrgDown,
        Structure::OrgUp,
        Structure::TreeRight,
        Structure::TreeLeft,
        Structure::TimelineHorizontal,
        Structure::TimelineVertical,
        Structure::FishboneRight,
        Structure::FishboneLeft,
        Structure::Matrix,
        Structure::TreeTable,
    ];

    /// XMind `structureClass` identifier.
    pub fn xmind_class(self) -> &'static str {
        match self {
            Structure::MapClockwise => "org.xmind.ui.map.clockwise",
            Structure::MapAnticlockwise => "org.xmind.ui.map.anticlockwise",
            Structure::MapUnbalanced => "org.xmind.ui.map.unbalanced",
            Structure::LogicRight => "org.xmind.ui.logic.right",
            Structure::LogicLeft => "org.xmind.ui.logic.left",
            Structure::BraceRight => "org.xmind.ui.brace.right",
            Structure::BraceLeft => "org.xmind.ui.brace.left",
            Structure::OrgDown => "org.xmind.ui.org-chart.down",
            Structure::OrgUp => "org.xmind.ui.org-chart.up",
            Structure::TreeRight => "org.xmind.ui.tree.right",
            Structure::TreeLeft => "org.xmind.ui.tree.left",
            Structure::TimelineHorizontal => "org.xmind.ui.timeline.horizontal",
            Structure::TimelineVertical => "org.xmind.ui.timeline.vertical",
            Structure::FishboneRight => "org.xmind.ui.fishbone.rightHeaded",
            Structure::FishboneLeft => "org.xmind.ui.fishbone.leftHeaded",
            Structure::Matrix => "org.xmind.ui.spreadsheet",
            Structure::TreeTable => "org.xmind.ui.treetable",
        }
    }

    /// Parses an XMind `structureClass` (lenient: variants map to the closest structure).
    pub fn from_xmind_class(class: &str) -> Option<Structure> {
        let c = class.trim();
        let s = match c {
            _ if c.starts_with("org.xmind.ui.map.anticlockwise")
                || c == "org.xmind.ui.map.floating.anticlockwise" =>
            {
                Structure::MapAnticlockwise
            }
            _ if c.starts_with("org.xmind.ui.map.unbalanced") => Structure::MapUnbalanced,
            _ if c.starts_with("org.xmind.ui.map") => Structure::MapClockwise,
            _ if c.starts_with("org.xmind.ui.logic.left")
                || c.starts_with("org.xmind.ui.logic-chart.left") =>
            {
                Structure::LogicLeft
            }
            _ if c.starts_with("org.xmind.ui.logic") => Structure::LogicRight,
            _ if c.starts_with("org.xmind.ui.brace.left") => Structure::BraceLeft,
            _ if c.starts_with("org.xmind.ui.brace") => Structure::BraceRight,
            _ if c.starts_with("org.xmind.ui.org-chart.up") => Structure::OrgUp,
            _ if c.starts_with("org.xmind.ui.org-chart") => Structure::OrgDown,
            _ if c.starts_with("org.xmind.ui.treetable") => Structure::TreeTable,
            _ if c.starts_with("org.xmind.ui.tree.left")
                || c.starts_with("org.xmind.ui.tree.branch-aligned.left") =>
            {
                Structure::TreeLeft
            }
            _ if c.starts_with("org.xmind.ui.tree") => Structure::TreeRight,
            _ if c.starts_with("org.xmind.ui.timeline.horizontal")
                || c.starts_with("org.xmind.ui.timeline.sided.horizontal") =>
            {
                Structure::TimelineHorizontal
            }
            _ if c.starts_with("org.xmind.ui.timeline") => Structure::TimelineVertical,
            _ if c.starts_with("org.xmind.ui.fishbone.left") => Structure::FishboneLeft,
            _ if c.starts_with("org.xmind.ui.fishbone") => Structure::FishboneRight,
            _ if c.starts_with("org.xmind.ui.spreadsheet")
                || c.starts_with("org.xmind.ui.structure.column.spreadsheet")
                || c.starts_with("org.xmind.ui.structure.spreadsheet") =>
            {
                Structure::Matrix
            }
            _ => return None,
        };
        Some(s)
    }

    /// English display name (UI translates via its own string table).
    pub fn label(self) -> &'static str {
        match self {
            Structure::MapClockwise => "Mind Map (clockwise)",
            Structure::MapAnticlockwise => "Mind Map (anticlockwise)",
            Structure::MapUnbalanced => "Mind Map (unbalanced)",
            Structure::LogicRight => "Logic Chart (right)",
            Structure::LogicLeft => "Logic Chart (left)",
            Structure::BraceRight => "Brace Map (right)",
            Structure::BraceLeft => "Brace Map (left)",
            Structure::OrgDown => "Org Chart (down)",
            Structure::OrgUp => "Org Chart (up)",
            Structure::TreeRight => "Tree Chart (right)",
            Structure::TreeLeft => "Tree Chart (left)",
            Structure::TimelineHorizontal => "Timeline (horizontal)",
            Structure::TimelineVertical => "Timeline (vertical)",
            Structure::FishboneRight => "Fishbone (right headed)",
            Structure::FishboneLeft => "Fishbone (left headed)",
            Structure::Matrix => "Matrix",
            Structure::TreeTable => "Tree Table",
        }
    }

    pub fn is_map(self) -> bool {
        matches!(
            self,
            Structure::MapClockwise | Structure::MapAnticlockwise | Structure::MapUnbalanced
        )
    }
}

/// Shape of a topic box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TopicShape {
    #[default]
    RoundedRect,
    Rect,
    Ellipse,
    Capsule,
    Diamond,
    Underline,
    None,
}

impl TopicShape {
    pub const ALL: [TopicShape; 7] = [
        TopicShape::RoundedRect,
        TopicShape::Rect,
        TopicShape::Ellipse,
        TopicShape::Capsule,
        TopicShape::Diamond,
        TopicShape::Underline,
        TopicShape::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TopicShape::RoundedRect => "Rounded rectangle",
            TopicShape::Rect => "Rectangle",
            TopicShape::Ellipse => "Ellipse",
            TopicShape::Capsule => "Capsule",
            TopicShape::Diamond => "Diamond",
            TopicShape::Underline => "Underline",
            TopicShape::None => "None",
        }
    }
}

/// Shape of branch connector lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineShape {
    #[default]
    Curve,
    Straight,
    Elbow,
    RoundedElbow,
}

impl LineShape {
    pub const ALL: [LineShape; 4] = [
        LineShape::Curve,
        LineShape::Straight,
        LineShape::Elbow,
        LineShape::RoundedElbow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LineShape::Curve => "Curve",
            LineShape::Straight => "Straight",
            LineShape::Elbow => "Elbow",
            LineShape::RoundedElbow => "Rounded elbow",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Per-topic style overrides. `None` means "use the theme".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TopicStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<TopicShape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_shape: Option<LineShape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_width: Option<f32>,
    /// Fixed topic width ("Length" in XMind's Style panel).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Explicit horizontal and vertical padding, used to preserve topic size across hierarchy moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<Vec2>,
}

impl TopicStyle {
    pub fn is_default(&self) -> bool {
        *self == TopicStyle::default()
    }
}

/// Explicit side of a branch attached to a split-map parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BranchSide {
    Left,
    Right,
}

/// A topic (node) of the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub id: TopicId,
    pub title: String,
    /// Optional syntax metadata; `title` remains the single persisted source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_syntax: Option<crate::markup::MarkupSyntax>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<TopicId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TopicId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<crate::notes::NoteContent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// XMind compatible marker ids, e.g. `priority-1`, `task-half`, `flag-red`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<String>,
    /// Explicit colors indexed by marker position; absent entries retain legacy rendering.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub marker_colors: std::collections::BTreeMap<usize, Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<String>,
    /// Imported draw.io cell identity; cleared when the topic is copied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio_source_id: Option<String>,
    #[serde(default, skip_serializing_if = "TopicStyle::is_default")]
    pub style: TopicStyle,
    /// Inline style runs and list semantics for supported board-card titles.
    #[serde(
        default,
        skip_serializing_if = "crate::rich_text::InlineText::is_empty"
    )]
    pub inline_text: crate::rich_text::InlineText,
    /// Center position for floating topics (sheet coordinates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Vec2>,
    /// Structure override for this subtree (mixed structures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<Structure>,
    /// Explicit attachment side when the parent uses a split-map structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_side: Option<BranchSide>,
    /// To-Do checkbox state (`None` = no checkbox). Nested progress is derived;
    /// this flag applies directly only when no descendant To-Dos remain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub todo: Option<bool>,
    /// Embedded resource URI; legacy paths/URLs remain inert and are never fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Opaque embedded file; never opened or decoded as a document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<crate::attachments::Attachment>,
    /// Display size in map units; absent in legacy documents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_size: Option<Vec2>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub image_below: bool,
    /// Structural numbering applied to this topic's children as one sibling group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_numbering: Option<crate::numbering::Numbering>,
    /// Card presentation; only valid on floating roots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<crate::board::Card>,
}

impl Topic {
    /// Visible title text: the markup projection when `title_syntax` is valid,
    /// the stored title otherwise. Used for accessible names.
    pub fn display_title(&self) -> std::borrow::Cow<'_, str> {
        label_display_text(&self.title, self.title_syntax.as_ref())
    }

    pub fn new(id: TopicId, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            title_syntax: None,
            parent: None,
            children: Vec::new(),
            collapsed: false,
            notes: None,
            labels: Vec::new(),
            markers: Vec::new(),
            marker_colors: Default::default(),
            hyperlink: None,
            drawio_source_id: None,
            style: TopicStyle::default(),
            inline_text: crate::rich_text::InlineText::default(),
            position: None,
            structure: None,
            branch_side: None,
            todo: None,
            image: None,
            attachment: None,
            image_size: None,
            image_below: false,
            child_numbering: None,
            card: None,
        }
    }

    pub fn has_notes(&self) -> bool {
        self.notes.as_deref().is_some_and(|n| !n.trim().is_empty())
    }

    pub(crate) fn ensure_can_be_child(&self) -> Result<(), String> {
        if !self.inline_text.is_empty() {
            return Err(crate::rich_text::FORMATTED_CARD_REQUIRED.into());
        }
        Ok(())
    }
}

/// Free connection line between two topics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub id: RelationshipId,
    pub from: TopicId,
    pub to: TopicId,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Cubic controls relative to the from/to topic centers; None uses automatic routing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_points: Option<[Vec2; 2]>,
    /// Markup syntax of `title` (inline profile); requires native format 58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_syntax: Option<crate::markup::MarkupSyntax>,
}

/// Visible text of a relationship or boundary label: the parsed projection for
/// markup labels, the stored text otherwise.
pub fn label_display_text<'a>(
    title: &'a str,
    syntax: Option<&crate::markup::MarkupSyntax>,
) -> std::borrow::Cow<'a, str> {
    match syntax.filter(|syntax| syntax.validate().is_ok()) {
        Some(syntax) => {
            std::borrow::Cow::Owned(crate::markup::parse(title, syntax.profile).visible_text())
        }
        None => std::borrow::Cow::Borrowed(title),
    }
}

impl Relationship {
    /// Visible label text (markup projection when syntax is set).
    pub fn display_title(&self) -> std::borrow::Cow<'_, str> {
        label_display_text(&self.title, self.title_syntax.as_ref())
    }

    /// Bounds each finite offset to one million map units to keep curve arithmetic usable.
    pub fn valid_control_points(points: Option<[Vec2; 2]>) -> bool {
        points.is_none_or(|points| {
            points.iter().all(|p| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.x.abs() <= 1_000_000.0
                    && p.y.abs() <= 1_000_000.0
            })
        })
    }
}

/// Inclusive range of child indices of a parent topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChildRange {
    pub start: usize,
    pub end: usize,
}

impl ChildRange {
    pub fn contains(&self, i: usize) -> bool {
        i >= self.start && i <= self.end
    }
}

/// Outline around a range of sibling topics, or around a whole topic (`range == None`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Boundary {
    pub id: BoundaryId,
    pub parent: TopicId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<ChildRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Markup syntax of `title` (inline profile); requires native format 58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_syntax: Option<crate::markup::MarkupSyntax>,
}

impl Boundary {
    /// Visible label text (markup projection when syntax is set).
    pub fn display_title(&self) -> Option<std::borrow::Cow<'_, str>> {
        self.title
            .as_deref()
            .map(|title| label_display_text(title, self.title_syntax.as_ref()))
    }
}

/// A named frame containing independent floating topic trees and explicit canvas objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub id: ZoneId,
    pub name: String,
    pub frame: Rect,
    /// Source draw.io cell ID; copied zones must receive a fresh identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio_source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roots: Vec<TopicId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<crate::board::CanvasObjectId>,
    /// Keep a freeform frame even when it contains no floating topics.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_empty: bool,
    /// Frame outline colour; `None` uses the theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Explicit frame fill colour; absent values preserve the legacy fill from `color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<Color>,
    /// Clip content to the frame when rendering.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clip: bool,
}

const ZONE_PALETTE: [Color; 8] = [
    Color::rgb(0x2E, 0x7C, 0xF6),
    Color::rgb(0x00, 0xA8, 0x9D),
    Color::rgb(0x2B, 0xB6, 0x73),
    Color::rgb(0xF5, 0xA6, 0x23),
    Color::rgb(0xE8, 0x45, 0x5C),
    Color::rgb(0xA3, 0x5B, 0xE0),
    Color::rgb(0x5B, 0x6B, 0xE0),
    Color::rgb(0x6A, 0x7A, 0x89),
];

/// Deterministic accent used for a newly created Zone at the given board position.
pub fn automatic_zone_color(position: usize) -> Color {
    ZONE_PALETTE[position % ZONE_PALETTE.len()]
}

/// Origin and size in sheet coordinates for a presentation slide.
pub type SlideFrame = Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresentationSource {
    Branch(TopicId),
    Zone(ZoneId),
    /// The slide's own frame is the viewport; shows everything inside it.
    Viewport,
}

/// Whether a slide shows the legacy spatial context or only its source's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresentationScope {
    #[default]
    Context,
    Source,
}

/// Saved frame and ordering for one generated or user-curated slide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresentationSlide {
    pub id: SlideId,
    pub title: String,
    pub source: PresentationSource,
    pub frame: SlideFrame,
    #[serde(default)]
    pub scope: PresentationScope,
    #[serde(default)]
    pub auto_frame: bool,
    /// Hide these topics and their owned descendants. Deleted IDs are ignored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_topics: Vec<TopicId>,
    /// Maximum source-relative depth; zero shows only the source roots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    pub slides: Vec<PresentationSlide>,
}

/// Bracket summarising a range of sibling topics into a summary topic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: SummaryId,
    pub parent: TopicId,
    pub range: ChildRange,
    /// Detached topic holding the summary text (may have its own children).
    pub topic: TopicId,
}

/// A detached piece of a tree (used for clipboard, undo-free moves and import).
/// `topics[0]` is the subtree root; the remaining entries are its descendants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subtree {
    pub root: TopicId,
    pub topics: Vec<Topic>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<TopicId, Task>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<TaskDependency>,
    #[serde(
        default,
        skip_serializing_if = "crate::resources::ResourceStore::is_empty"
    )]
    pub resources: crate::resources::ResourceStore,
}

/// A rejected child attachment returns the unchanged subtree to its caller.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct AttachChildError {
    pub message: String,
    pub subtree: Box<Subtree>,
}

impl Subtree {
    pub(crate) fn ensure_can_be_child(&self) -> Result<(), String> {
        if !self.topics.iter().any(|topic| topic.id == self.root) {
            return Err("subtree root missing".to_owned());
        }
        for topic in &self.topics {
            topic.ensure_can_be_child()?;
        }
        Ok(())
    }

    /// Gives every topic in the subtree a fresh id from `sheet`.
    pub fn reassign_ids(&mut self, sheet: &mut Sheet) {
        let map: BTreeMap<TopicId, TopicId> = self
            .topics
            .iter()
            .map(|t| (t.id, sheet.alloc_topic_id()))
            .collect();
        let m = |id: TopicId| *map.get(&id).unwrap_or(&id);
        for t in &mut self.topics {
            t.id = m(t.id);
            t.drawio_source_id = None;
            t.parent = t.parent.map(m);
            for c in &mut t.children {
                *c = m(*c);
            }
        }
        self.tasks = std::mem::take(&mut self.tasks)
            .into_iter()
            .map(|(topic, task)| (m(topic), task))
            .collect();
        self.dependencies.retain_mut(|dependency| {
            let Some(predecessor) = map.get(&dependency.predecessor).copied() else {
                return false;
            };
            let Some(successor) = map.get(&dependency.successor).copied() else {
                return false;
            };
            dependency.predecessor = predecessor;
            dependency.successor = successor;
            true
        });
        self.root = m(self.root);
    }

    pub fn root_topic(&self) -> &Topic {
        self.topics
            .iter()
            .find(|t| t.id == self.root)
            .expect("subtree root present")
    }

    pub fn len(&self) -> usize {
        self.topics.len()
    }

    pub fn is_empty(&self) -> bool {
        self.topics.is_empty()
    }
}

/// One canvas ("tab") of a workbook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sankey: Option<crate::sankey::SankeySettings>,
    /// Imported draw.io page data without a Thinoda field, kept for round trips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio: Option<std::sync::Arc<crate::drawio_passthrough::DrawioPagePassthrough>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fim: Option<crate::fim::FimDocument>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic: Option<crate::semantic::SemanticModel>,
    pub title: String,
    pub root: TopicId,
    pub topics: BTreeMap<TopicId, Topic>,
    #[serde(default)]
    pub floating: Vec<TopicId>,
    #[serde(default)]
    pub relationships: Vec<Relationship>,
    #[serde(default)]
    pub boundaries: Vec<Boundary>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub presentation: Presentation,
    #[serde(default)]
    pub summaries: Vec<Summary>,
    #[serde(default)]
    pub structure: Structure,
    #[serde(default)]
    pub theme: ThemeSettings,
    #[serde(default)]
    pub scheduling: SchedulingData,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub data_tables: BTreeMap<crate::data_table::DataTableId, crate::data_table::DataTableRecord>,
    #[serde(
        default,
        skip_serializing_if = "crate::resources::ResourceStore::is_empty"
    )]
    pub resources: crate::resources::ResourceStore,
    #[serde(
        default,
        skip_serializing_if = "crate::board::SheetRootMode::is_central"
    )]
    pub root_mode: crate::board::SheetRootMode,
    #[serde(default, skip_serializing_if = "crate::board::CanvasLayer::is_empty")]
    pub canvas: crate::board::CanvasLayer,
    #[serde(
        default,
        skip_serializing_if = "crate::board::BoardSettings::is_default"
    )]
    pub board: crate::board::BoardSettings,
    #[serde(default)]
    next_id: u64,
}

impl Sheet {
    pub fn has_sankey(&self) -> bool {
        crate::sankey::has_sankey(self)
    }

    pub fn has_semantic_model(&self) -> bool {
        self.semantic.is_some()
    }

    /// Creates a sheet containing only a central topic.
    pub fn new(title: impl Into<String>, root_title: impl Into<String>) -> Self {
        let root = TopicId(1);
        let mut topics = BTreeMap::new();
        topics.insert(root, Topic::new(root, root_title));
        Self {
            sankey: None,
            drawio: None,
            fim: None,
            semantic: None,
            title: title.into(),
            root,
            topics,
            floating: Vec::new(),
            relationships: Vec::new(),
            boundaries: Vec::new(),
            zones: Vec::new(),
            presentation: Presentation::default(),
            summaries: Vec::new(),
            structure: Structure::default(),
            theme: ThemeSettings::default(),
            scheduling: SchedulingData::default(),
            data_tables: BTreeMap::new(),
            resources: Default::default(),
            root_mode: Default::default(),
            canvas: Default::default(),
            board: Default::default(),
            next_id: 2,
        }
    }

    /// Whether this sheet needs inline-card-text-aware persistence.
    pub fn has_inline_text(&self) -> bool {
        self.topics
            .values()
            .any(|topic| !topic.inline_text.is_empty())
    }

    /// Whether card text uses baseline overrides introduced after inline formatting.
    pub fn has_card_baseline_overrides(&self) -> bool {
        self.topics
            .values()
            .any(|topic| topic.inline_text.has_baseline_overrides())
    }

    /// Whether the sheet needs waypoint-aware persistence.
    pub fn has_connector_waypoints(&self) -> bool {
        self.canvas.has_connector_waypoints()
    }

    /// Whether the sheet needs fixed-connector-port-aware persistence.
    pub fn has_fixed_connector_ports(&self) -> bool {
        self.canvas.has_fixed_connector_ports()
    }

    /// Whether the sheet needs marker-aware persistence.
    pub fn has_connector_markers(&self) -> bool {
        self.canvas.has_connector_markers()
    }

    /// Whether the sheet needs the extended connector-marker format.
    pub fn has_extended_connector_markers(&self) -> bool {
        self.canvas.has_extended_connector_markers()
    }

    /// Whether the sheet needs marker-size-aware persistence.
    pub fn has_connector_marker_sizes(&self) -> bool {
        self.canvas.has_connector_marker_sizes()
    }

    /// Whether the sheet needs marker-fill-aware persistence.
    pub fn has_connector_marker_fills(&self) -> bool {
        self.canvas.has_connector_marker_fills()
    }

    /// Whether the sheet needs diamond-marker-aware persistence.
    pub fn has_diamond_connector_markers(&self) -> bool {
        self.canvas.has_diamond_connector_markers()
    }

    /// Whether the sheet needs oval-marker-aware persistence.
    pub fn has_oval_connector_markers(&self) -> bool {
        self.canvas.has_oval_connector_markers()
    }

    /// Whether the sheet needs half-circle-marker-aware persistence.
    pub fn has_half_circle_connector_markers(&self) -> bool {
        self.canvas.has_half_circle_connector_markers()
    }

    /// Whether the sheet needs bar-marker-aware persistence.
    pub fn has_bar_connector_markers(&self) -> bool {
        self.canvas.has_bar_connector_markers()
    }

    /// Whether the sheet needs draw.io marker-library-aware persistence.
    pub fn has_library_connector_markers(&self) -> bool {
        self.canvas.has_library_connector_markers()
    }

    /// Whether the sheet needs line-jump-aware persistence.
    pub fn has_connector_line_jumps(&self) -> bool {
        self.canvas.has_connector_line_jumps()
    }

    /// Whether the sheet needs draw.io edge-route-aware persistence.
    pub fn has_drawio_edge_routes(&self) -> bool {
        self.canvas.has_drawio_edge_routes()
    }

    /// Whether the sheet needs connector edge-shape-aware persistence.
    pub fn has_connector_edge_shapes(&self) -> bool {
        self.canvas.has_connector_edge_shapes()
    }

    /// Whether the sheet needs connector-label-aware persistence.
    pub fn has_connector_labels(&self) -> bool {
        self.canvas.has_connector_labels()
    }

    /// Whether the sheet needs object-data-aware persistence.
    pub fn has_object_data(&self) -> bool {
        self.canvas.has_object_data()
    }

    /// Whether the sheet needs shape-style-aware persistence.
    pub fn has_shape_styles(&self) -> bool {
        self.canvas.has_shape_styles()
    }

    /// Whether any shape label has a text style.
    pub fn has_label_styles(&self) -> bool {
        self.canvas.has_label_styles()
    }

    /// Whether any object needs inline-label-aware persistence.
    pub fn has_rich_labels(&self) -> bool {
        self.canvas.has_rich_labels()
    }

    /// Whether a topic title or canvas label carries syntax metadata.
    pub fn has_text_markup(&self) -> bool {
        self.topics
            .values()
            .any(|topic| topic.title_syntax.is_some())
            || self
                .canvas
                .objects
                .iter()
                .any(|object| object.label_syntax.is_some())
            || crate::notes::sheet_has_markdown_v2_notes(self)
            || self
                .relationships
                .iter()
                .any(|relationship| relationship.title_syntax.is_some())
            || self
                .boundaries
                .iter()
                .any(|boundary| boundary.title_syntax.is_some())
    }

    /// Whether any connector needs rich-connector-label-aware persistence.
    pub fn has_rich_connector_labels(&self) -> bool {
        self.canvas.has_rich_connector_labels()
    }

    /// Whether any additional connector label has inline formatting.
    pub fn has_rich_extra_connector_labels(&self) -> bool {
        self.canvas.has_rich_extra_connector_labels()
    }

    /// Whether the sheet needs layer-aware persistence.
    pub fn has_layers(&self) -> bool {
        self.canvas.has_layers()
    }

    /// Whether the sheet needs table-aware persistence.
    pub fn has_tables(&self) -> bool {
        !self.canvas.scene.tables.is_empty()
    }

    /// Whether this sheet owns any Smart Object data tables.
    pub fn has_data_tables(&self) -> bool {
        !self.data_tables.is_empty()
    }

    /// Applies a bounded table edit atomically while retaining unresolved stable-ID bindings.
    pub fn edit_data_table(
        &mut self,
        id: crate::data_table::DataTableId,
        edit: impl FnOnce(&mut crate::data_table::DataTable) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut candidate = self.clone();
        let record = candidate
            .data_tables
            .get_mut(&id)
            .ok_or_else(|| format!("data table {id} not found"))?;
        let crate::data_table::DataTableRecord::Typed(table) = record else {
            return Err(format!(
                "data table {id} uses an unsupported schema and is read-only"
            ));
        };
        let before = table.clone();
        edit(table)?;
        if *table != before && table.revision == before.revision {
            table.revision = before
                .revision
                .checked_add(1)
                .ok_or("data table revision is exhausted")?;
        }
        if table.revision < before.revision {
            return Err("data table revision cannot decrease".into());
        }
        candidate.validate_data_tables()?;
        *self = candidate;
        Ok(())
    }

    pub fn smart_object_revision(
        &self,
        object_id: crate::board::CanvasObjectId,
    ) -> Result<crate::smart_object::SmartObjectRevision, String> {
        use sha2::Digest;
        let object = self
            .canvas
            .object(object_id)
            .ok_or_else(|| format!("canvas object {object_id} not found"))?;
        let smart = object
            .smart
            .as_ref()
            .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
        let (data_table_revision, data_table_hash) = match self.data_tables.get(&smart.table) {
            Some(record @ crate::data_table::DataTableRecord::Typed(table)) => {
                let bytes = serde_json::to_vec(record)
                    .map_err(|error| format!("invalid data table: {error}"))?;
                let hash = format!("{:x}", sha2::Sha256::digest(&bytes));
                (Some(table.revision), hash)
            }
            Some(record @ crate::data_table::DataTableRecord::Opaque(_)) => {
                let bytes = serde_json::to_vec(record)
                    .map_err(|error| format!("invalid data table: {error}"))?;
                let hash = format!("{:x}", sha2::Sha256::digest(&bytes));
                (None, hash)
            }
            None => (None, String::new()),
        };
        Ok(crate::smart_object::SmartObjectRevision {
            object_edit_revision: smart.edit_revision,
            data_table_revision,
            data_table_hash,
            definition_hash: smart.view.definition_hash.clone(),
            options_hash: smart.options_hash()?,
        })
    }

    /// Atomically edits a SmartArt diagram's `SmartObjectRef` and its backing `DataTable`
    /// with combined `canvas + data_tables` validation and full rollback on failure.
    pub fn edit_smart_diagram<T>(
        &mut self,
        object_id: crate::board::CanvasObjectId,
        edit: impl FnOnce(
            &mut crate::smart_object::SmartObjectRef,
            &mut crate::data_table::DataTable,
            &mut dyn FnMut() -> crate::data_table::ColumnId,
            &mut dyn FnMut() -> crate::data_table::RowId,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut candidate = self.clone();
        let mut next_col = candidate.next_data_column_id();
        let mut next_row = candidate.next_data_row_id();
        let mut alloc_col = || {
            let id = crate::data_table::ColumnId(next_col);
            next_col = next_col.saturating_add(1);
            id
        };
        let mut alloc_row = || {
            let id = crate::data_table::RowId(next_row);
            next_row = next_row.saturating_add(1);
            id
        };
        let table_id = candidate
            .canvas
            .object(object_id)
            .and_then(|obj| obj.smart.as_ref())
            .map(|smart| smart.table)
            .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
        let mut smart_copy = candidate
            .canvas
            .object(object_id)
            .and_then(|obj| obj.smart.clone())
            .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
        let before_smart = smart_copy.clone();
        let (result, changed_table) = {
            let record = candidate
                .data_tables
                .get_mut(&table_id)
                .ok_or_else(|| format!("data table {table_id} not found"))?;
            let crate::data_table::DataTableRecord::Typed(table) = record else {
                return Err(format!(
                    "data table {table_id} uses an unsupported schema and is read-only"
                ));
            };
            let before_table = table.clone();
            let result = edit(&mut smart_copy, table, &mut alloc_col, &mut alloc_row)?;
            let changed_table = *table != before_table;
            if changed_table && table.revision == before_table.revision {
                table.revision = before_table
                    .revision
                    .checked_add(1)
                    .ok_or("data table revision is exhausted")?;
            }
            if table.revision < before_table.revision {
                return Err("data table revision cannot decrease".into());
            }
            (result, changed_table)
        };
        if smart_copy != before_smart {
            smart_copy.edit_revision = before_smart
                .edit_revision
                .checked_add(1)
                .ok_or("smart object edit revision is exhausted")?;
        }
        smart_copy.validate()?;
        if let Some(obj) = candidate.canvas.object_mut(object_id) {
            obj.smart = Some(smart_copy);
        }
        if changed_table || candidate.canvas.object(object_id).is_some() {
            candidate.validate_data_tables()?;
        }
        candidate.next_id = candidate.next_id.max(next_col).max(next_row);
        *self = candidate;
        Ok(result)
    }

    /// Switches a Diagram Smart Object to another Diagram definition, preserving its
    /// `DataTable` and compatible options, embedding the new definition closure, and
    /// reclaiming the old embedded definition if no other entity references it.
    pub fn switch_smart_object_view(
        &mut self,
        object_id: crate::board::CanvasObjectId,
        target: &crate::smart_view::SmartViewDefinition,
    ) -> Result<(), String> {
        target.validate()?;
        if target.mark != crate::smart_view::SmartMarkFamily::Diagram {
            return Err(
                "in-place layout switch is only supported between SmartArt diagrams".into(),
            );
        }
        let mut candidate = self.clone();
        let (old_ref, old_view) = {
            let obj = candidate
                .canvas
                .object(object_id)
                .ok_or_else(|| format!("canvas object {object_id} not found"))?;
            let smart = obj
                .smart
                .as_ref()
                .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
            let current_def = crate::smart_view::resolve_smart_view_definition(
                &smart.view,
                &candidate.resources,
            )?
            .ok_or("current Smart Object view definition is unavailable")?;
            if current_def.mark != crate::smart_view::SmartMarkFamily::Diagram {
                return Err(
                    "in-place layout switch is only supported between SmartArt diagrams".into(),
                );
            }
            (smart.view.package_resource.clone(), smart.view.clone())
        };
        if old_view.package == target.package
            && old_view.definition == target.id
            && old_view
                .definition_hash
                .eq_ignore_ascii_case(&target.content_hash())
        {
            return Ok(());
        }

        let bytes = serde_json::to_vec(target).map_err(|error| error.to_string())?;
        let resource =
            crate::resources::Resource::new("smart-view.json", "application/json", bytes)?;
        let new_resource_ref = format!("{}{}", crate::resources::RESOURCE_PREFIX, resource.id());

        // Reclaim the old definition before inserting if we're near the resource cap and nothing else uses it.
        if let Some(old) = old_ref.as_deref()
            && old != new_resource_ref
            && !candidate.is_resource_referenced_excluding(old, Some(object_id))
            && let Some(old_id) = old.strip_prefix(crate::resources::RESOURCE_PREFIX)
        {
            candidate.resources.entries.remove(old_id);
        }
        let inserted_ref = candidate.resources.insert(resource)?;

        let obj = candidate
            .canvas
            .object_mut(object_id)
            .ok_or_else(|| format!("canvas object {object_id} not found"))?;
        let smart = obj
            .smart
            .as_mut()
            .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
        smart.view = crate::smart_object::SmartViewRef {
            package: target.package.clone(),
            definition: target.id.clone(),
            definition_hash: target.content_hash(),
            package_resource: Some(inserted_ref),
        };
        // Strip any non-diagram options so layout switch never creates an invalid-options placeholder.
        for incompatible in [
            "stacking",
            "emptyCells",
            "dataLabels",
            "markers",
            "valueMin",
            "valueMax",
            "tickCount",
            "layout",
            "timeScale",
            "labels",
            "todayMarker",
            "tickUnit",
        ] {
            smart.options.remove(incompatible);
        }
        smart.series_orientation = crate::smart_object::SeriesOrientation::Columns;
        smart.edit_revision = smart
            .edit_revision
            .checked_add(1)
            .ok_or("smart object edit revision is exhausted")?;
        smart.validate()?;
        candidate.validate_data_tables()?;
        *self = candidate;
        Ok(())
    }

    fn is_resource_referenced_excluding(
        &self,
        reference: &str,
        exclude_smart_object: Option<crate::board::CanvasObjectId>,
    ) -> bool {
        for topic in self.topics.values() {
            if topic.image.as_deref() == Some(reference)
                || topic
                    .attachment
                    .as_ref()
                    .is_some_and(|a| a.resource == reference)
            {
                return true;
            }
        }
        for object in &self.canvas.objects {
            if object
                .stencil
                .as_ref()
                .and_then(|s| s.package_resource.as_deref())
                == Some(reference)
            {
                return true;
            }
            if Some(object.id) != exclude_smart_object
                && object
                    .smart
                    .as_ref()
                    .and_then(|s| s.view.package_resource.as_deref())
                    == Some(reference)
            {
                return true;
            }
        }
        false
    }

    fn next_data_column_id(&self) -> u64 {
        self.next_id.max(
            self.data_tables
                .values()
                .flat_map(|record| match record {
                    crate::data_table::DataTableRecord::Typed(table) => {
                        table.columns.iter().map(|c| c.id.0).collect::<Vec<_>>()
                    }
                    crate::data_table::DataTableRecord::Opaque(_) => Vec::new(),
                })
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        )
    }

    fn next_data_row_id(&self) -> u64 {
        self.next_id.max(
            self.data_tables
                .values()
                .flat_map(|record| match record {
                    crate::data_table::DataTableRecord::Typed(table) => {
                        table.rows.iter().map(|r| r.id.0).collect::<Vec<_>>()
                    }
                    crate::data_table::DataTableRecord::Opaque(_) => Vec::new(),
                })
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        )
    }

    /// Whether the sheet needs draw.io segment-route-aware persistence.
    pub fn has_drawio_segment_routes(&self) -> bool {
        self.canvas.has_drawio_segment_routes()
    }

    /// Whether the sheet needs adjustable-corner-aware persistence.
    pub fn has_shape_rounding(&self) -> bool {
        self.canvas.has_shape_rounding()
    }

    /// Whether this sheet needs standard draw.io rectangle rounding.
    pub fn has_drawio_rectangle_rounding(&self) -> bool {
        self.canvas.has_drawio_rectangle_rounding()
    }

    /// Whether the sheet needs partial-rectangle-aware persistence.
    pub fn has_rectangle_sides(&self) -> bool {
        self.canvas.has_rectangle_sides()
    }

    /// Whether the sheet needs double-ellipse-aware persistence.
    pub fn has_double_ellipses(&self) -> bool {
        self.canvas.has_double_ellipses()
    }

    /// Whether the sheet needs final-state-aware persistence.
    pub fn has_final_states(&self) -> bool {
        self.canvas.has_final_states()
    }

    pub fn has_stencils(&self) -> bool {
        self.canvas.has_stencils()
    }

    pub fn has_smart_objects(&self) -> bool {
        self.canvas
            .objects
            .iter()
            .any(|object| object.smart.is_some())
    }

    pub fn has_v2_smart_views(&self) -> bool {
        self.canvas.objects.iter().any(|object| {
            object.smart.as_ref().is_some_and(|smart| {
                crate::smart_view::is_v2_smart_view(&smart.view, &self.resources)
            })
        })
    }

    pub fn has_drawio_passthrough(&self) -> bool {
        self.drawio.is_some()
            || self.canvas.has_drawio_passthrough()
            || self.has_drawio_zone_source_ids()
            || self.has_drawio_topic_source_ids()
    }

    pub fn has_drawio_group_source_ids(&self) -> bool {
        self.canvas
            .groups
            .iter()
            .any(|group| group.drawio_source_id.is_some())
    }

    pub fn has_drawio_topic_source_ids(&self) -> bool {
        self.topics
            .values()
            .any(|topic| topic.drawio_source_id.is_some())
    }

    pub fn has_drawio_zone_source_ids(&self) -> bool {
        self.zones
            .iter()
            .any(|zone| zone.drawio_source_id.is_some())
    }

    pub fn has_scene_hierarchy(&self) -> bool {
        !self.canvas.scene.is_empty()
    }

    pub fn has_scene_collapse(&self) -> bool {
        !self.canvas.scene.collapsed.is_empty()
    }

    pub fn has_scene_layout_policies(&self) -> bool {
        !self.canvas.scene.layout_policies.is_empty()
    }

    pub fn has_scene_fill_last_resize(&self) -> bool {
        self.canvas.scene.layout_policies.values().any(|policy| {
            matches!(
                policy.layout,
                ContainerLayout::Stack {
                    resize: StackResizePolicy::FillLast,
                    ..
                }
            )
        })
    }

    pub fn has_scene_grow_parent_resize(&self) -> bool {
        self.canvas.scene.layout_policies.values().any(|policy| {
            matches!(
                policy.layout,
                ContainerLayout::Stack {
                    resize: StackResizePolicy::GrowParent,
                    ..
                }
            )
        })
    }

    pub fn has_scene_fit_parent_resize(&self) -> bool {
        self.canvas.scene.layout_policies.values().any(|policy| {
            matches!(
                policy.layout,
                ContainerLayout::Stack {
                    resize: StackResizePolicy::FitParent,
                    ..
                }
            )
        })
    }

    pub fn has_scene_distribute_resize(&self) -> bool {
        self.canvas.scene.layout_policies.values().any(|policy| {
            matches!(
                policy.layout,
                ContainerLayout::Stack {
                    resize: StackResizePolicy::Distribute,
                    ..
                }
            )
        })
    }

    pub fn has_scene_cross_axis_fill(&self) -> bool {
        self.canvas.scene.layout_policies.values().any(|policy| {
            matches!(
                policy.layout,
                ContainerLayout::Stack {
                    cross_axis: crate::scene_layout::StackCrossAxisPolicy::Fill,
                    ..
                }
            )
        })
    }

    /// Whether any stencil instance pins a specific definition revision.
    pub fn has_stencil_definition_hashes(&self) -> bool {
        self.canvas.objects.iter().any(|object| {
            object
                .stencil
                .as_ref()
                .is_some_and(|stencil| stencil.definition_hash.is_some())
        })
    }

    /// Whether a stencil instance carries an embedded definition closure.
    pub fn has_stencil_definition_closures(&self) -> bool {
        self.canvas.objects.iter().any(|object| {
            object
                .stencil
                .as_ref()
                .is_some_and(|stencil| stencil.package_resource.is_some())
        })
    }

    /// Resolves embedded stencil package closures after loading persisted data.
    pub fn hydrate_stencil_packages(&mut self) -> Result<(), String> {
        let resources = &self.resources;
        for object in &mut self.canvas.objects {
            if let Some(stencil) = &mut object.stencil {
                stencil.hydrate_package(resources)?;
            }
        }
        Ok(())
    }

    fn allocated_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.topics
            .keys()
            .map(|t| t.0)
            .chain(self.relationships.iter().map(|r| r.id.0))
            .chain(self.boundaries.iter().map(|b| b.id.0))
            .chain(self.summaries.iter().map(|s| s.id.0))
            .chain(self.zones.iter().map(|z| z.id.0))
            .chain(self.canvas.objects.iter().map(|o| o.id.0))
            .chain(self.canvas.groups.iter().map(|g| g.id.0))
            .chain(self.presentation.slides.iter().map(|s| s.id.0))
            .chain(
                self.semantic
                    .iter()
                    .flat_map(|model| model.entities.keys().map(|id| id.0)),
            )
            .chain(
                self.semantic
                    .iter()
                    .flat_map(|model| model.relations.keys().map(|id| id.0)),
            )
            .chain(self.data_tables.keys().map(|id| id.0))
            .chain(self.data_tables.values().flat_map(|record| {
                match record {
                    crate::data_table::DataTableRecord::Typed(table) => table
                        .columns
                        .iter()
                        .map(|column| column.id.0)
                        .chain(table.rows.iter().map(|row| row.id.0))
                        .collect::<Vec<_>>(),
                    crate::data_table::DataTableRecord::Opaque(_) => Vec::new(),
                }
            }))
            .chain(
                self.canvas
                    .objects
                    .iter()
                    .filter_map(|object| object.smart.as_ref())
                    .flat_map(|smart| smart.bindings.values().flatten().map(|id| id.0)),
            )
    }

    fn bump_next_id(&mut self) {
        let max = self.allocated_ids().max().unwrap_or(0);
        if max == u64::MAX {
            let used: HashSet<_> = self.allocated_ids().collect();
            let mut candidate = self.next_id.max(1);
            while used.contains(&candidate) {
                candidate = candidate.wrapping_add(1).max(1);
            }
            self.next_id = candidate;
        } else if self.next_id <= max {
            self.next_id = max + 1;
        }
    }

    pub(crate) fn alloc(&mut self) -> u64 {
        self.bump_next_id();
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }

    pub fn alloc_topic_id(&mut self) -> TopicId {
        TopicId(self.alloc())
    }

    pub fn alloc_relationship_id(&mut self) -> RelationshipId {
        RelationshipId(self.alloc())
    }

    pub fn alloc_boundary_id(&mut self) -> BoundaryId {
        BoundaryId(self.alloc())
    }

    pub fn alloc_summary_id(&mut self) -> SummaryId {
        SummaryId(self.alloc())
    }

    pub fn alloc_zone_id(&mut self) -> ZoneId {
        ZoneId(self.alloc())
    }

    pub fn alloc_data_table_id(&mut self) -> crate::data_table::DataTableId {
        crate::data_table::DataTableId(self.alloc())
    }

    pub fn alloc_data_column_id(&mut self) -> crate::data_table::ColumnId {
        crate::data_table::ColumnId(self.alloc())
    }

    pub fn alloc_data_row_id(&mut self) -> crate::data_table::RowId {
        crate::data_table::RowId(self.alloc())
    }

    pub fn alloc_semantic_entity_id(&mut self) -> crate::semantic::SemanticEntityId {
        crate::semantic::SemanticEntityId(self.alloc())
    }

    pub fn alloc_semantic_relation_id(&mut self) -> crate::semantic::SemanticRelationId {
        crate::semantic::SemanticRelationId(self.alloc())
    }

    pub fn add_semantic_entity(
        &mut self,
        entity: crate::semantic::SemanticEntity,
    ) -> Result<crate::semantic::SemanticEntityId, String> {
        let id = self.alloc_semantic_entity_id();
        let mut candidate = self.semantic.clone().unwrap_or_default();
        candidate.entities.insert(id, entity);
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(id)
    }

    pub fn add_semantic_relation(
        &mut self,
        relation: crate::semantic::SemanticRelation,
    ) -> Result<crate::semantic::SemanticRelationId, String> {
        let id = self.alloc_semantic_relation_id();
        let mut candidate = self.semantic.clone().unwrap_or_default();
        candidate.relations.insert(id, relation);
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(id)
    }

    pub fn update_semantic_relation(
        &mut self,
        id: crate::semantic::SemanticRelationId,
        relation: crate::semantic::SemanticRelation,
    ) -> Result<(), String> {
        let mut candidate = self.semantic.clone().ok_or("semantic model not found")?;
        if !candidate.relations.contains_key(&id) {
            return Err(format!("semantic relation {id} not found"));
        }
        candidate.relations.insert(id, relation);
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(())
    }

    pub fn bind_semantic_occurrence(
        &mut self,
        object: CanvasObjectId,
        binding: crate::semantic::SemanticBinding,
    ) -> Result<(), String> {
        let mut candidate = self.semantic.clone().unwrap_or_default();
        candidate.bindings.insert(object, binding);
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(())
    }

    pub fn remove_semantic_entity(
        &mut self,
        id: crate::semantic::SemanticEntityId,
    ) -> Result<(), String> {
        let mut candidate = self.semantic.clone().ok_or("semantic model not found")?;
        if candidate.entities.remove(&id).is_none() {
            return Err(format!("semantic entity {id} not found"));
        }
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(())
    }

    pub fn remove_semantic_relation(
        &mut self,
        id: crate::semantic::SemanticRelationId,
    ) -> Result<(), String> {
        let mut candidate = self.semantic.clone().ok_or("semantic model not found")?;
        if candidate.relations.remove(&id).is_none() {
            return Err(format!("semantic relation {id} not found"));
        }
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(())
    }

    pub fn remove_semantic_binding(&mut self, object: CanvasObjectId) -> Result<(), String> {
        let mut candidate = self.semantic.clone().ok_or("semantic model not found")?;
        if candidate.bindings.remove(&object).is_none() {
            return Err(format!(
                "semantic binding for canvas object {object} not found"
            ));
        }
        candidate.validate(self)?;
        self.semantic = Some(candidate);
        Ok(())
    }

    pub fn topic(&self, id: TopicId) -> Option<&Topic> {
        self.topics.get(&id)
    }

    pub fn topic_mut(&mut self, id: TopicId) -> Option<&mut Topic> {
        self.topics.get_mut(&id)
    }

    pub fn contains(&self, id: TopicId) -> bool {
        self.topics.contains_key(&id)
    }

    pub fn root_topic(&self) -> &Topic {
        &self.topics[&self.root]
    }

    pub fn children(&self, id: TopicId) -> &[TopicId] {
        self.topics
            .get(&id)
            .map(|t| t.children.as_slice())
            .unwrap_or(&[])
    }

    pub fn parent(&self, id: TopicId) -> Option<TopicId> {
        self.topics.get(&id).and_then(|t| t.parent)
    }

    pub fn topic_count(&self) -> usize {
        self.topics.len().saturating_sub(usize::from(
            self.is_anchor(self.root) && self.contains(self.root),
        ))
    }

    pub fn index_in_parent(&self, id: TopicId) -> Option<usize> {
        let p = self.parent(id)?;
        self.children(p).iter().position(|c| *c == id)
    }

    /// Ancestors from the direct parent up to the top-level topic.
    pub fn ancestors(&self, id: TopicId) -> Vec<TopicId> {
        let mut out = Vec::new();
        let mut cur = self.parent(id);
        while let Some(p) = cur {
            if out.contains(&p) {
                break; // defensive against corrupt cycles
            }
            out.push(p);
            cur = self.parent(p);
        }
        out
    }

    /// `true` if `ancestor` is `id` or one of its ancestors.
    pub fn is_ancestor_or_self(&self, ancestor: TopicId, id: TopicId) -> bool {
        ancestor == id || self.ancestors(id).contains(&ancestor)
    }

    /// Depth below the top-level topic of the tree (root = 0).
    pub fn depth(&self, id: TopicId) -> usize {
        self.ancestors(id).len()
    }

    /// Top level topic (root, floating topic or summary topic) owning `id`.
    pub fn top_of(&self, id: TopicId) -> TopicId {
        self.ancestors(id).last().copied().unwrap_or(id)
    }

    pub fn is_floating(&self, id: TopicId) -> bool {
        self.floating.contains(&id)
    }

    pub fn summary_for_topic(&self, id: TopicId) -> Option<&Summary> {
        self.summaries.iter().find(|s| s.topic == id)
    }

    /// Main branch (child of the central topic) that contains `id`.
    pub fn main_branch_of(&self, id: TopicId) -> Option<TopicId> {
        let mut chain = vec![id];
        chain.extend(self.ancestors(id));
        let pos = chain.iter().position(|t| *t == self.root)?;
        if pos == 0 { None } else { Some(chain[pos - 1]) }
    }

    /// Preorder list of `id` and all descendants.
    pub fn subtree_ids(&self, id: TopicId) -> Vec<TopicId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(t) = stack.pop() {
            if !self.contains(t) || out.contains(&t) {
                continue;
            }
            out.push(t);
            for c in self.children(t).iter().rev() {
                stack.push(*c);
            }
        }
        out
    }

    /// Topics not hidden by a collapsed ancestor.
    pub fn is_visible(&self, id: TopicId) -> bool {
        self.ancestors(id).iter().all(|a| !self.topics[a].collapsed)
    }

    /// Roots of all independent trees: central topic, floating topics and summary topics.
    pub fn top_level_ids(&self) -> Vec<TopicId> {
        let mut v = vec![self.root];
        v.extend(self.floating.iter().copied());
        v.extend(self.summaries.iter().map(|s| s.topic));
        v
    }

    /// Every topic in document order (central tree, floating trees, summary trees).
    pub fn all_ids_ordered(&self) -> Vec<TopicId> {
        self.top_level_ids()
            .into_iter()
            .flat_map(|t| self.subtree_ids(t))
            .collect()
    }

    /// Low-level: inserts a new child topic. Index `None` appends.
    pub fn add_child(
        &mut self,
        parent: TopicId,
        index: Option<usize>,
        title: impl Into<String>,
    ) -> TopicId {
        let id = self.alloc_topic_id();
        let mut t = Topic::new(id, title);
        t.parent = Some(parent);
        self.topics.insert(id, t);
        let p = self.topics.get_mut(&parent).expect("parent exists");
        let idx = index.unwrap_or(p.children.len()).min(p.children.len());
        p.children.insert(idx, id);
        self.on_child_inserted(parent, idx);
        id
    }

    /// Low-level: adds a floating topic centered at `position`.
    pub fn add_floating(&mut self, title: impl Into<String>, position: Vec2) -> TopicId {
        let id = self.alloc_topic_id();
        let mut t = Topic::new(id, title);
        t.position = Some(position);
        self.topics.insert(id, t);
        self.floating.push(id);
        id
    }

    /// Clones the subtree rooted at `id`.
    pub fn copy_subtree(&self, id: TopicId) -> Option<Subtree> {
        // A generic Subtree cannot retain the FIM document's reference closure.
        // Full-sheet clipboard is lossless; in-document duplication uses its
        // XML-first command instead. Never silently turn source into plain topics.
        if self.fim.is_some() {
            return None;
        }
        if !self.contains(id) {
            return None;
        }
        let ids = self.subtree_ids(id);
        let owned: HashSet<_> = ids.iter().copied().collect();
        let topics = ids.iter().map(|t| self.topics[t].clone()).collect();
        let tasks = self
            .scheduling
            .tasks
            .iter()
            .filter(|(topic, _)| owned.contains(topic))
            .map(|(topic, task)| (*topic, task.clone()))
            .collect();
        let dependencies = self
            .scheduling
            .dependencies
            .iter()
            .filter(|dependency| {
                owned.contains(&dependency.predecessor) && owned.contains(&dependency.successor)
            })
            .copied()
            .collect();
        Some(Subtree {
            root: id,
            topics,
            tasks,
            dependencies,
            resources: self
                .resources
                .for_topics(ids.iter().map(|id| &self.topics[id])),
        })
    }

    /// Removes the subtree rooted at `id` from the sheet and returns it. Relationships,
    /// boundaries and summaries referencing removed topics are dropped as well and
    /// ranges of the former parent are adjusted.
    pub fn detach_subtree(&mut self, id: TopicId) -> Option<Subtree> {
        if id == self.root {
            return None;
        }
        if let Some(member) = self.board_member_for_topic(id)
            && self.require_unlocked_board_selection(&[member]).is_err()
        {
            return None;
        }
        let sub = self.copy_subtree(id)?;
        let parent = self.parent(id);
        let index = self.index_in_parent(id);

        if let Some(p) = parent {
            self.topics
                .get_mut(&p)
                .unwrap()
                .children
                .retain(|c| *c != id);
        }
        self.floating.retain(|f| *f != id);

        let removed: HashSet<TopicId> = sub.topics.iter().map(|t| t.id).collect();
        for t in &removed {
            self.topics.remove(t);
            self.scheduling.tasks.remove(t);
        }
        self.remove_card_board_states(&removed);
        self.scheduling.dependencies.retain(|dependency| {
            !removed.contains(&dependency.predecessor) && !removed.contains(&dependency.successor)
        });
        for zone in &mut self.zones {
            zone.roots.retain(|root| !removed.contains(root));
        }
        self.zones
            .retain(|zone| zone.keep_empty || !zone.roots.is_empty() || !zone.objects.is_empty());
        self.presentation.slides.retain(|slide| match slide.source {
            PresentationSource::Branch(root) => !removed.contains(&root),
            PresentationSource::Zone(zone) => self.zones.iter().any(|item| item.id == zone),
            PresentationSource::Viewport => true,
        });
        // summary topics owned by removed parents are removed as well
        let orphan_summaries: Vec<TopicId> = self
            .summaries
            .iter()
            .filter(|s| removed.contains(&s.parent))
            .map(|s| s.topic)
            .collect();
        self.summaries
            .retain(|s| !removed.contains(&s.parent) && !removed.contains(&s.topic));
        for st in orphan_summaries {
            self.detach_subtree(st);
        }
        let alive = |s: &Sheet, t: TopicId| s.topics.contains_key(&t);
        let rels: Vec<_> = self
            .relationships
            .iter()
            .filter(|r| alive(self, r.from) && alive(self, r.to))
            .cloned()
            .collect();
        self.relationships = rels;
        self.boundaries.retain(|b| !removed.contains(&b.parent));

        if let (Some(p), Some(i)) = (parent, index) {
            self.on_child_removed(p, i);
        }
        let mut sub = sub;
        if let Some(t) = sub.topics.iter_mut().find(|t| t.id == id) {
            t.parent = None;
        }
        Some(sub)
    }

    /// Re-inserts a detached subtree as a child of `parent` at `index` (clamped).
    /// On rejection, neither the sheet nor the returned subtree is changed.
    pub fn attach_child(
        &mut self,
        parent: TopicId,
        index: usize,
        sub: Subtree,
    ) -> Result<TopicId, AttachChildError> {
        let validation = if self.contains(parent) {
            sub.ensure_can_be_child()
        } else {
            Err(format!("parent topic {parent} not found"))
        };
        if let Err(message) = validation {
            return Err(AttachChildError {
                message,
                subtree: Box::new(sub),
            });
        }
        let Subtree {
            root,
            topics,
            tasks,
            dependencies,
            resources,
        } = sub;
        for (id, resource) in resources.entries {
            self.resources.entries.entry(id).or_insert(resource);
        }
        for mut t in topics {
            if t.id == root {
                t.parent = Some(parent);
                t.position = None;
                t.card = None;
            }
            self.topics.insert(t.id, t);
        }
        self.scheduling.tasks.extend(tasks);
        self.scheduling.dependencies.extend(dependencies);
        let p = self.topics.get_mut(&parent).expect("parent exists");
        let idx = index.min(p.children.len());
        p.children.insert(idx, root);
        self.on_child_inserted(parent, idx);
        self.bump_next_id();
        Ok(root)
    }

    /// Re-inserts a detached subtree as a floating topic.
    pub fn attach_floating(&mut self, position: Vec2, sub: Subtree) -> TopicId {
        let Subtree {
            root,
            topics,
            tasks,
            dependencies,
            resources,
        } = sub;
        for (id, resource) in resources.entries {
            self.resources.entries.entry(id).or_insert(resource);
        }
        for mut t in topics {
            if t.id == root {
                t.parent = None;
                t.position = Some(position);
            }
            self.topics.insert(t.id, t);
        }
        self.scheduling.tasks.extend(tasks);
        self.scheduling.dependencies.extend(dependencies);
        self.floating.push(root);
        self.bump_next_id();
        root
    }

    fn on_child_inserted(&mut self, parent: TopicId, index: usize) {
        let adjust = |r: &mut ChildRange| {
            if index <= r.start {
                r.start += 1;
                r.end += 1;
            } else if index <= r.end {
                r.end += 1;
            }
        };
        for b in self.boundaries.iter_mut().filter(|b| b.parent == parent) {
            if let Some(r) = b.range.as_mut() {
                adjust(r);
            }
        }
        for s in self.summaries.iter_mut().filter(|s| s.parent == parent) {
            adjust(&mut s.range);
        }
    }

    fn on_child_removed(&mut self, parent: TopicId, index: usize) {
        // returns false if the range becomes empty
        let adjust = |r: &mut ChildRange| -> bool {
            if index < r.start {
                r.start -= 1;
                r.end -= 1;
                true
            } else if index <= r.end {
                if r.start == r.end {
                    false
                } else {
                    r.end -= 1;
                    true
                }
            } else {
                true
            }
        };
        self.boundaries
            .retain_mut(|b| match (b.parent == parent, b.range.as_mut()) {
                (true, Some(r)) => adjust(r),
                _ => true,
            });
        let mut dead_topics = Vec::new();
        self.summaries.retain_mut(|s| {
            if s.parent != parent {
                return true;
            }
            let keep = adjust(&mut s.range);
            if !keep {
                dead_topics.push(s.topic);
            }
            keep
        });
        for st in dead_topics {
            self.detach_subtree(st);
        }
    }

    pub(crate) fn validate_resources(&self) -> Result<(), String> {
        self.resources.validate()?;
        self.validate_resource_references()
    }

    pub(crate) fn validate_resource_references(&self) -> Result<(), String> {
        self.validate_data_tables()?;
        for topic in self.topics.values() {
            if let Some(attachment) = &topic.attachment {
                attachment.validate(self)?;
            }
            if topic
                .image_size
                .is_some_and(|size| !crate::images::valid_size(size))
            {
                return Err("invalid image display size".into());
            }
            if let Some(reference) = topic.image.as_deref()
                && reference.starts_with(crate::resources::RESOURCE_PREFIX)
            {
                self.resources.get(reference)?;
            }
        }
        for object in &self.canvas.objects {
            if let Some(smart) = &object.smart {
                smart.validate()?;
                if smart.view.package_resource.is_some() {
                    self.resources.get(
                        smart
                            .view
                            .package_resource
                            .as_deref()
                            .ok_or("missing smart view package resource")?,
                    )?;
                }
            }
            if let Some(stencil) = &object.stencil {
                stencil.validate()?;
                if stencil.package_resource.is_some() {
                    let mut stencil = stencil.clone();
                    stencil.hydrate_package(&self.resources)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn validate_data_tables(&self) -> Result<(), String> {
        if self.data_tables.len() > crate::smart_object::MAX_SMART_OBJECTS_PER_SHEET {
            return Err(format!(
                "sheet exceeds {} Smart Objects",
                crate::smart_object::MAX_SMART_OBJECTS_PER_SHEET
            ));
        }
        let mut column_ids = HashSet::new();
        let mut row_ids = HashSet::new();
        let mut table_owners = std::collections::BTreeMap::new();
        for object in &self.canvas.objects {
            if let Some(smart) = &object.smart {
                if !self.data_tables.contains_key(&smart.table) {
                    return Err(format!(
                        "Smart Object {} references missing data table {}",
                        object.id, smart.table
                    ));
                }
                *table_owners.entry(smart.table).or_insert(0usize) += 1;
            }
        }
        let mut total_bytes = 0usize;
        for (id, record) in &self.data_tables {
            record.validate()?;
            if table_owners.get(id).copied() != Some(1) {
                return Err(format!(
                    "data table {id} must be referenced by exactly one Smart Object"
                ));
            }
            if let crate::data_table::DataTableRecord::Typed(table) = record {
                if table.id != *id {
                    return Err(format!("data table map key does not match table ID {id}"));
                }
                for column in &table.columns {
                    if !column_ids.insert(column.id) {
                        return Err(format!("duplicate sheet column ID {}", column.id));
                    }
                }
                for row in &table.rows {
                    if !row_ids.insert(row.id) {
                        return Err(format!("duplicate sheet row ID {}", row.id));
                    }
                }
            }
            total_bytes = total_bytes.saturating_add(match record {
                crate::data_table::DataTableRecord::Typed(table) => {
                    serde_json::to_vec(table).map_or(usize::MAX, |bytes| bytes.len())
                }
                crate::data_table::DataTableRecord::Opaque(table) => table.raw.as_bytes().len(),
            });
        }
        if total_bytes > crate::smart_object::MAX_SMART_DATA_BYTES_PER_SHEET {
            return Err(format!(
                "sheet Smart Object data exceeds {} bytes",
                crate::smart_object::MAX_SMART_DATA_BYTES_PER_SHEET
            ));
        }
        Ok(())
    }

    /// Checks structural invariants; used by tests and after imports.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_resources()?;
        crate::fim::validate_projection(self).map_err(|e| e.to_string())?;
        if !self.contains(self.root) {
            return Err("root topic missing".into());
        }
        self.theme.validate()?;
        if self.root_topic().parent.is_some() {
            return Err("root has a parent".into());
        }
        let label_syntaxes = self
            .relationships
            .iter()
            .map(|relationship| {
                (
                    relationship.id.to_string(),
                    relationship.title_syntax.as_ref(),
                )
            })
            .chain(
                self.boundaries
                    .iter()
                    .map(|boundary| (boundary.id.to_string(), boundary.title_syntax.as_ref())),
            );
        for (id, syntax) in label_syntaxes {
            if let Some(syntax) = syntax {
                syntax
                    .validate()
                    .map_err(|error| format!("label {id}: {error}"))?;
                if syntax.profile != crate::markup::MarkupProfile::Inline {
                    return Err(format!("label {id} markup must use the Inline profile"));
                }
            }
        }
        for (id, t) in &self.topics {
            if let Some(syntax) = &t.title_syntax {
                syntax
                    .validate()
                    .map_err(|error| format!("topic {id}: {error}"))?;
                let expected_profile = if t.card.is_some_and(|card| {
                    matches!(
                        card.kind,
                        crate::board::CardKind::Sticky | crate::board::CardKind::Text
                    )
                }) {
                    crate::markup::MarkupProfile::Label
                } else {
                    crate::markup::MarkupProfile::Inline
                };
                if syntax.profile != expected_profile {
                    return Err(format!(
                        "topic {id} title markup must use the {expected_profile:?} profile"
                    ));
                }
                if !t.inline_text.is_empty() {
                    return Err(format!(
                        "topic {id} cannot combine markup syntax with inline text formatting"
                    ));
                }
            }
            if let Some(source) = &t.drawio_source_id {
                crate::drawio_passthrough::valid_id(source, "draw.io topic id")?;
                if matches!(source.as_str(), "0" | "1") {
                    return Err("draw.io topic id is reserved".into());
                }
            }
            if !t.inline_text.is_empty() {
                if !t.card.is_some_and(|card| {
                    matches!(
                        card.kind,
                        crate::board::CardKind::Sticky | crate::board::CardKind::Text
                    )
                }) {
                    return Err(format!(
                        "topic {id} has inline text formatting without a sticky or text card"
                    ));
                }
                t.inline_text
                    .validate(&t.title)
                    .map_err(|error| format!("topic {id}: {error}"))?;
            }
            if t.marker_colors
                .keys()
                .any(|index| *index >= t.markers.len())
            {
                return Err(format!("topic {id} has a color for a missing marker"));
            }
            if t.id != *id {
                return Err(format!("topic key {id} != id {}", t.id));
            }
            if t.child_numbering.is_some_and(|n| !n.valid()) {
                return Err(format!("topic {id} has invalid numbering"));
            }
            for c in &t.children {
                let ct = self.topic(*c).ok_or(format!("child {c} of {id} missing"))?;
                if ct.parent != Some(*id) {
                    return Err(format!("child {c} has wrong parent {:?}", ct.parent));
                }
            }
            match t.parent {
                Some(p) => {
                    let pt = self.topic(p).ok_or(format!("parent {p} of {id} missing"))?;
                    if pt.children.iter().filter(|c| **c == *id).count() != 1 {
                        return Err(format!("{id} not listed exactly once in parent {p}"));
                    }
                }
                None => {
                    let is_top = *id == self.root
                        || self.floating.contains(id)
                        || self.summaries.iter().any(|s| s.topic == *id);
                    if !is_top {
                        return Err(format!("orphan topic {id}"));
                    }
                }
            }
        }
        let mut reachable = 0;
        for top in self.top_level_ids() {
            reachable += self.subtree_ids(top).len();
        }
        if reachable != self.topics.len() {
            return Err(format!(
                "{} topics but {reachable} reachable",
                self.topics.len()
            ));
        }
        for r in &self.relationships {
            if !self.contains(r.from) || !self.contains(r.to) {
                return Err(format!("relationship {:?} dangling", r.id));
            }
            if !Relationship::valid_control_points(r.control_points) {
                return Err(format!(
                    "relationship {:?} has invalid curve controls",
                    r.id
                ));
            }
        }
        for b in &self.boundaries {
            let n = self.children(b.parent).len();
            if !self.contains(b.parent) {
                return Err(format!("boundary {:?} dangling", b.id));
            }
            if let Some(r) = b.range
                && (r.start > r.end || r.end >= n)
            {
                return Err(format!("boundary {:?} range out of bounds", b.id));
            }
        }
        for s in &self.summaries {
            let n = self.children(s.parent).len();
            if !self.contains(s.parent) || !self.contains(s.topic) {
                return Err(format!("summary {:?} dangling", s.id));
            }
            if s.range.start > s.range.end || s.range.end >= n {
                return Err(format!("summary {:?} range out of bounds", s.id));
            }
        }
        if self.zones.len() > MAX_ZONES {
            return Err(format!("zone count exceeds {MAX_ZONES}"));
        }
        let mut zone_ids = HashSet::new();
        let mut zone_roots = HashSet::new();
        let mut zone_objects = HashSet::new();
        let mut membership_count = 0usize;
        for zone in &self.zones {
            if !zone_ids.insert(zone.id) {
                return Err(format!("duplicate zone id {}", zone.id));
            }
            if let Some(id) = &zone.drawio_source_id {
                crate::drawio_passthrough::valid_id(id, "draw.io zone id")?;
                if matches!(id.as_str(), "0" | "1") {
                    return Err("draw.io zone id is reserved".into());
                }
            }
            if zone.roots.is_empty() && zone.objects.is_empty() && !zone.keep_empty {
                return Err(format!("zone {} has no floating topics", zone.id));
            }
            validate_presentation_name(&zone.name, "zone")?;
            validate_frame(zone.frame, true)?;
            for object in &zone.objects {
                membership_count += 1;
                if membership_count > MAX_ZONE_MEMBERSHIPS {
                    return Err(format!(
                        "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
                    ));
                }
                if !zone_objects.insert(*object) {
                    return Err(format!(
                        "canvas object {object} belongs to more than one zone"
                    ));
                }
                if self.canvas.object(*object).is_none() {
                    return Err(format!(
                        "zone {} canvas object {object} is missing",
                        zone.id
                    ));
                }
            }
            for root in &zone.roots {
                membership_count += 1;
                if membership_count > MAX_ZONE_MEMBERSHIPS {
                    return Err(format!(
                        "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
                    ));
                }
                if !zone_roots.insert(*root) {
                    return Err(format!(
                        "floating topic {root} belongs to more than one zone"
                    ));
                }
                if *root == self.root
                    || !self.floating.contains(root)
                    || self.parent(*root).is_some()
                {
                    return Err(format!(
                        "zone {} member {root} is not a floating root",
                        zone.id
                    ));
                }
                if self
                    .topic(*root)
                    .and_then(|topic| topic.position)
                    .is_none_or(|position| !valid_position(position))
                {
                    return Err(format!(
                        "zone {} member {root} has an invalid position",
                        zone.id
                    ));
                }
            }
        }
        self.presentation.validate(self)?;
        self.scheduling
            .validate(self)
            .map_err(|error| error.to_string())?;
        crate::board::validate_board(self)?;
        if let Some(semantic) = &self.semantic {
            semantic.validate(self)?;
        }
        Ok(())
    }
}

impl Presentation {
    pub fn validate(&self, sheet: &Sheet) -> Result<(), String> {
        if self.slides.len() > MAX_PRESENTATION_SLIDES {
            return Err(format!(
                "presentation slide count exceeds {MAX_PRESENTATION_SLIDES}"
            ));
        }
        let mut ids = HashSet::new();
        for slide in &self.slides {
            if !ids.insert(slide.id) {
                return Err(format!("duplicate presentation slide id {}", slide.id));
            }
            validate_presentation_name(&slide.title, "slide")?;
            validate_frame(slide.frame, false)?;
            match slide.source {
                PresentationSource::Branch(root) if sheet.is_presentation_branch(root) => {}
                PresentationSource::Branch(root) => {
                    return Err(format!(
                        "presentation slide {} has invalid branch source {root}",
                        slide.id
                    ));
                }
                PresentationSource::Zone(zone)
                    if sheet.zones.iter().any(|item| item.id == zone) => {}
                PresentationSource::Zone(zone) => {
                    return Err(format!(
                        "presentation slide {} references missing zone {zone}",
                        slide.id
                    ));
                }
                PresentationSource::Viewport => {}
            }
        }
        Ok(())
    }
}

fn validate_presentation_name(name: &str, kind: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(format!("{kind} name cannot be empty"));
    }
    if name.len() > MAX_PRESENTATION_NAME_BYTES {
        return Err(format!(
            "{kind} name exceeds {MAX_PRESENTATION_NAME_BYTES} bytes"
        ));
    }
    Ok(())
}

fn validate_frame(frame: Rect, zone: bool) -> Result<(), String> {
    let max = frame.max();
    let min_size = if zone { MIN_ZONE_SIZE } else { 1.0 };
    if !valid_position(frame.min)
        || !valid_position(max)
        || !frame.size.x.is_finite()
        || !frame.size.y.is_finite()
        || frame.size.x < min_size
        || frame.size.y < min_size
        || frame.size.x > MAX_PRESENTATION_COORDINATE
        || frame.size.y > MAX_PRESENTATION_COORDINATE
    {
        return Err(if zone {
            "zone frame must be finite, bounded and at least 100 by 100".into()
        } else {
            "slide frame must be finite, bounded and at least 1 by 1".into()
        });
    }
    Ok(())
}

pub(crate) fn valid_position(position: Vec2) -> bool {
    position.x.is_finite()
        && position.y.is_finite()
        && position.x.abs() <= MAX_PRESENTATION_COORDINATE
        && position.y.abs() <= MAX_PRESENTATION_COORDINATE
}

impl Sheet {
    pub fn create_zone(
        &mut self,
        name: &str,
        roots: Vec<TopicId>,
        frame: Rect,
    ) -> Result<ZoneId, String> {
        self.create_zone_inner(name, roots, frame, false)
    }

    /// Creates a freeform frame that can exist without member topics.
    pub fn create_board_frame(&mut self, name: &str, frame: Rect) -> Result<ZoneId, String> {
        self.create_zone_inner(name, Vec::new(), frame, true)
    }

    fn create_zone_inner(
        &mut self,
        name: &str,
        roots: Vec<TopicId>,
        frame: Rect,
        keep_empty: bool,
    ) -> Result<ZoneId, String> {
        validate_presentation_name(name, "zone")?;
        validate_frame(frame, true)?;
        if self.zones.len() >= MAX_ZONES {
            return Err(format!("zone count exceeds {MAX_ZONES}"));
        }
        if roots.is_empty() && !keep_empty {
            return Err("a zone needs at least one floating topic".into());
        }
        if roots.len() > MAX_ZONE_MEMBERSHIPS
            || self
                .zones
                .iter()
                .map(|zone| zone.roots.len() + zone.objects.len())
                .sum::<usize>()
                .saturating_add(roots.len())
                > MAX_ZONE_MEMBERSHIPS
        {
            return Err(format!(
                "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
            ));
        }
        let existing: HashSet<_> = self
            .zones
            .iter()
            .flat_map(|zone| zone.roots.iter().copied())
            .collect();
        let mut new_roots = HashSet::new();
        for root in &roots {
            if *root == self.root
                || !self.floating.contains(root)
                || self.parent(*root).is_some()
                || !new_roots.insert(*root)
                || existing.contains(root)
                || self
                    .topic(*root)
                    .and_then(|topic| topic.position)
                    .is_none_or(|position| !valid_position(position))
            {
                return Err(format!("topic {root} is not an available floating root"));
            }
        }
        let id = self.alloc_zone_id();
        let color = automatic_zone_color(self.zones.len());
        self.zones.push(Zone {
            id,
            name: name.trim().to_string(),
            frame,
            drawio_source_id: None,
            roots,
            objects: Vec::new(),
            keep_empty,
            color: Some(color),
            background_color: None,
            clip: false,
        });
        Ok(id)
    }

    pub fn rename_zone(&mut self, id: ZoneId, name: &str) -> Result<(), String> {
        validate_presentation_name(name, "zone")?;
        let zone = self
            .zones
            .iter_mut()
            .find(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        zone.name = name.trim().to_string();
        Ok(())
    }

    /// Replaces a Zone's floating roots and transfers roots from other Zones if needed.
    pub fn set_zone_roots(&mut self, id: ZoneId, roots: Vec<TopicId>) -> Result<(), String> {
        if roots.len() > MAX_ZONE_MEMBERSHIPS {
            return Err(format!(
                "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
            ));
        }
        let index = self
            .zones
            .iter()
            .position(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        if roots.is_empty() && self.zones[index].objects.is_empty() && !self.zones[index].keep_empty
        {
            return Err("a zone needs at least one floating topic".into());
        }
        let mut unique = HashSet::new();
        for root in &roots {
            if *root == self.root
                || !self.floating.contains(root)
                || self.parent(*root).is_some()
                || !unique.insert(*root)
                || self
                    .topic(*root)
                    .and_then(|topic| topic.position)
                    .is_none_or(|position| !valid_position(position))
            {
                return Err(format!("topic {root} is not an available floating root"));
            }
        }
        let current_memberships = self
            .zones
            .iter()
            .enumerate()
            .filter(|(zone_index, _)| *zone_index != index)
            .map(|(_, zone)| {
                zone.roots
                    .iter()
                    .filter(|root| !unique.contains(root))
                    .count()
                    + zone.objects.len()
            })
            .sum::<usize>()
            + self.zones[index].objects.len();
        if current_memberships.saturating_add(roots.len()) > MAX_ZONE_MEMBERSHIPS {
            return Err(format!(
                "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
            ));
        }

        let mut zones = self.zones.clone();
        zones[index].roots = roots.clone();
        for (zone_index, zone) in zones.iter_mut().enumerate() {
            if zone_index != index {
                zone.roots.retain(|root| !unique.contains(root));
            }
        }
        let removed: HashSet<_> = zones
            .iter()
            .filter(|zone| zone.roots.is_empty() && zone.objects.is_empty() && !zone.keep_empty)
            .map(|zone| zone.id)
            .collect();
        zones.retain(|zone| zone.keep_empty || !zone.roots.is_empty() || !zone.objects.is_empty());
        self.zones = zones;
        self.presentation.slides.retain(|slide| {
            !matches!(slide.source, PresentationSource::Zone(zone) if removed.contains(&zone))
        });
        Ok(())
    }

    /// Replaces all explicit membership, transferring members from other Zones.
    /// The target and every donor remain valid freeform frames even when emptied.
    /// Invalid membership leaves the sheet unchanged.
    pub fn set_zone_members(
        &mut self,
        id: ZoneId,
        roots: Vec<TopicId>,
        objects: Vec<crate::board::CanvasObjectId>,
    ) -> Result<(), String> {
        let index = self
            .zones
            .iter()
            .position(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        if roots.len().saturating_add(objects.len()) > MAX_ZONE_MEMBERSHIPS {
            return Err(format!(
                "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
            ));
        }
        let mut root_set = HashSet::new();
        for root in &roots {
            if *root == self.root
                || !self.floating.contains(root)
                || self.parent(*root).is_some()
                || !root_set.insert(*root)
                || self
                    .topic(*root)
                    .and_then(|topic| topic.position)
                    .is_none_or(|position| !valid_position(position))
            {
                return Err(format!("topic {root} is not an available floating root"));
            }
        }
        let mut object_set = HashSet::new();
        for object in &objects {
            if self.canvas.object(*object).is_none() || !object_set.insert(*object) {
                return Err(format!("canvas object {object} is not an available object"));
            }
        }
        let remaining = self
            .zones
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, zone)| {
                zone.roots
                    .iter()
                    .filter(|root| !root_set.contains(root))
                    .count()
                    + zone
                        .objects
                        .iter()
                        .filter(|object| !object_set.contains(object))
                        .count()
            })
            .sum::<usize>();
        if remaining
            .saturating_add(roots.len())
            .saturating_add(objects.len())
            > MAX_ZONE_MEMBERSHIPS
        {
            return Err(format!(
                "zone membership count exceeds {MAX_ZONE_MEMBERSHIPS}"
            ));
        }
        for (other, zone) in self.zones.iter_mut().enumerate() {
            if other == index {
                continue;
            }
            let before = zone.roots.len() + zone.objects.len();
            zone.roots.retain(|root| !root_set.contains(root));
            zone.objects.retain(|object| !object_set.contains(object));
            if before != zone.roots.len() + zone.objects.len() {
                zone.keep_empty = true;
            }
        }
        self.zones[index].roots = roots;
        self.zones[index].objects = objects;
        self.zones[index].keep_empty = true;
        Ok(())
    }

    pub fn reorder_zone(&mut self, id: ZoneId, index: usize) -> Result<(), String> {
        let current = self
            .zones
            .iter()
            .position(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        if index >= self.zones.len() {
            return Err("zone order index out of bounds".into());
        }
        let zone = self.zones.remove(current);
        self.zones.insert(index, zone);
        Ok(())
    }

    /// Moves the frame, floating topic trees and explicit objects by `delta`.
    pub fn move_zone(&mut self, id: ZoneId, delta: Vec2) -> Result<(), String> {
        if !delta.x.is_finite()
            || !delta.y.is_finite()
            || delta.x.abs() > MAX_PRESENTATION_COORDINATE
            || delta.y.abs() > MAX_PRESENTATION_COORDINATE
        {
            return Err("zone movement must be finite and bounded".into());
        }
        let zone = self
            .zones
            .iter()
            .find(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        let frame = zone.frame.translate(delta);
        validate_frame(frame, true)?;
        let positions = zone
            .roots
            .iter()
            .map(|root| {
                self.topic(*root)
                    .and_then(|topic| topic.position)
                    .map(|position| (*root, position + delta))
                    .ok_or_else(|| format!("zone {id} has a floating topic without a position"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let cards: Vec<_> = zone
            .roots
            .iter()
            .filter(|root| self.topic(**root).is_some_and(|topic| topic.card.is_some()))
            .map(|root| crate::board::BoardMember::Card(*root))
            .collect();
        let mut board_members = cards.clone();
        board_members.extend(
            zone.objects
                .iter()
                .copied()
                .map(crate::board::BoardMember::Object),
        );
        let card_roots: HashSet<_> = cards
            .iter()
            .filter_map(|member| match member {
                crate::board::BoardMember::Card(root) => Some(*root),
                crate::board::BoardMember::Object(_) => None,
            })
            .collect();
        if positions.iter().any(|(_, position)| {
            !position.x.is_finite()
                || !position.y.is_finite()
                || position.x.abs() > MAX_PRESENTATION_COORDINATE
                || position.y.abs() > MAX_PRESENTATION_COORDINATE
        }) {
            return Err("zone movement would place a topic outside the coordinate limit".into());
        }
        if !board_members.is_empty() {
            self.move_board_members(&board_members, delta)?;
        }
        self.zones
            .iter_mut()
            .find(|zone| zone.id == id)
            .expect("zone checked above")
            .frame = frame;
        for (root, position) in positions {
            if !card_roots.contains(&root) {
                self.topic_mut(root)
                    .expect("zone root checked above")
                    .position = Some(position);
            }
        }
        Ok(())
    }

    pub fn resize_zone(&mut self, id: ZoneId, size: Vec2) -> Result<(), String> {
        let zone = self
            .zones
            .iter_mut()
            .find(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        let frame = Rect::from_min_size(zone.frame.min, size);
        validate_frame(frame, true)?;
        zone.frame = frame;
        Ok(())
    }

    /// Removes only the Zone and its Pitch slides; floating topics are retained.
    pub fn remove_zone(&mut self, id: ZoneId) -> Result<(), String> {
        let index = self
            .zones
            .iter()
            .position(|zone| zone.id == id)
            .ok_or_else(|| format!("zone {id} not found"))?;
        self.zones.remove(index);
        self.presentation
            .slides
            .retain(|slide| slide.source != PresentationSource::Zone(id));
        Ok(())
    }

    pub fn replace_presentation(&mut self, presentation: Presentation) -> Result<(), String> {
        presentation.validate(self)?;
        self.presentation = presentation;
        Ok(())
    }

    pub fn add_presentation_slide(
        &mut self,
        title: &str,
        source: PresentationSource,
        frame: SlideFrame,
    ) -> Result<SlideId, String> {
        if self.presentation.slides.len() >= MAX_PRESENTATION_SLIDES {
            return Err(format!(
                "presentation slide count exceeds {MAX_PRESENTATION_SLIDES}"
            ));
        }
        let next_id = self
            .presentation
            .slides
            .iter()
            .map(|slide| slide.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| "presentation slide id space exhausted".to_string())?;
        let slide = PresentationSlide {
            id: SlideId(next_id),
            title: title.trim().to_string(),
            source,
            frame,
            scope: PresentationScope::Source,
            auto_frame: true,
            hidden_topics: Vec::new(),
            max_depth: None,
        };
        validate_presentation_name(&slide.title, "slide")?;
        validate_frame(slide.frame, false)?;
        let mut candidate = self.presentation.clone();
        candidate.slides.push(slide.clone());
        candidate.validate(self)?;
        self.presentation.slides.push(slide);
        Ok(SlideId(next_id))
    }

    pub fn rename_presentation_slide(&mut self, id: SlideId, title: &str) -> Result<(), String> {
        validate_presentation_name(title, "slide")?;
        let slide = self
            .presentation
            .slides
            .iter_mut()
            .find(|slide| slide.id == id)
            .ok_or_else(|| format!("presentation slide {id} not found"))?;
        slide.title = title.trim().to_string();
        Ok(())
    }

    pub fn set_presentation_slide_frame(
        &mut self,
        id: SlideId,
        frame: SlideFrame,
    ) -> Result<(), String> {
        validate_frame(frame, false)?;
        let slide = self
            .presentation
            .slides
            .iter_mut()
            .find(|slide| slide.id == id)
            .ok_or_else(|| format!("presentation slide {id} not found"))?;
        slide.frame = frame;
        slide.auto_frame = false;
        Ok(())
    }

    pub fn reorder_presentation_slide(&mut self, id: SlideId, index: usize) -> Result<(), String> {
        let current = self
            .presentation
            .slides
            .iter()
            .position(|slide| slide.id == id)
            .ok_or_else(|| format!("presentation slide {id} not found"))?;
        if index >= self.presentation.slides.len() {
            return Err("presentation order index out of bounds".into());
        }
        let slide = self.presentation.slides.remove(current);
        self.presentation.slides.insert(index, slide);
        Ok(())
    }

    pub fn remove_presentation_slide(&mut self, id: SlideId) -> Result<(), String> {
        let index = self
            .presentation
            .slides
            .iter()
            .position(|slide| slide.id == id)
            .ok_or_else(|| format!("presentation slide {id} not found"))?;
        self.presentation.slides.remove(index);
        Ok(())
    }
}

#[cfg(test)]
mod zone_presentation_tests {
    use super::*;

    fn frame(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(Vec2::new(x, y), Vec2::new(width, height))
    }

    #[test]
    fn zones_validate_floating_roots_and_allow_overlap() {
        let mut sheet = Sheet::new("Map", "Central");
        let first = sheet.add_floating("First", Vec2::new(120.0, 120.0));
        let second = sheet.add_floating("Second", Vec2::new(200.0, 120.0));
        let first_zone = sheet
            .create_zone("One", vec![first], frame(0.0, 0.0, 100.0, 100.0))
            .unwrap();
        sheet
            .create_zone("Two", vec![second], frame(50.0, 50.0, 100.0, 100.0))
            .unwrap();
        sheet.validate().unwrap();
        assert!(
            sheet
                .create_zone("Small", vec![first], frame(0.0, 0.0, 99.0, 100.0))
                .is_err()
        );
        assert!(
            sheet
                .create_zone("Child", vec![sheet.root], frame(0.0, 0.0, 100.0, 100.0))
                .is_err()
        );
        assert!(sheet.rename_zone(first_zone, "  ").is_err());
    }

    #[test]
    fn empty_board_frames_survive_membership_changes_and_undo() {
        let mut sheet = Sheet::new("Map", "Central");
        let first = sheet.add_floating("First", Vec2::new(40.0, 40.0));
        let second = sheet.add_floating("Second", Vec2::new(140.0, 40.0));
        let board_frame = sheet
            .create_board_frame("Frame", frame(0.0, 0.0, 200.0, 200.0))
            .unwrap();
        let slide = sheet
            .add_presentation_slide(
                "Frame",
                PresentationSource::Zone(board_frame),
                frame(0.0, 0.0, 200.0, 200.0),
            )
            .unwrap();
        sheet.validate().unwrap();
        sheet.set_zone_roots(board_frame, vec![first]).unwrap();
        let legacy_zone = sheet
            .create_zone("Legacy", vec![second], frame(0.0, 0.0, 200.0, 200.0))
            .unwrap();
        sheet
            .set_zone_roots(legacy_zone, vec![first, second])
            .unwrap();
        assert!(
            sheet
                .zones
                .iter()
                .any(|zone| { zone.id == board_frame && zone.keep_empty && zone.roots.is_empty() })
        );
        assert!(sheet.presentation.slides.iter().any(|s| s.id == slide));
        sheet.set_zone_roots(board_frame, vec![second]).unwrap();
        sheet.set_zone_roots(board_frame, Vec::new()).unwrap();
        sheet.set_zone_roots(board_frame, vec![second]).unwrap();
        sheet.validate().unwrap();

        let mut doc = crate::Document::new(Workbook::new(sheet));
        doc.edit_sheet("Remove", |sheet| sheet.remove_topics(&[second]))
            .unwrap();
        assert!(
            doc.sheet()
                .zones
                .iter()
                .any(|zone| zone.id == board_frame && zone.roots.is_empty())
        );
        assert!(
            doc.sheet()
                .presentation
                .slides
                .iter()
                .any(|s| s.id == slide)
        );
        assert!(doc.undo());
        assert!(
            doc.sheet()
                .zones
                .iter()
                .any(|zone| zone.id == board_frame && zone.roots == vec![second])
        );
        assert!(doc.redo());
        doc.sheet().validate().unwrap();
        let new_frame = doc
            .create_board_frame("New frame", frame(250.0, 0.0, 200.0, 200.0))
            .unwrap();
        assert!(doc.sheet().zones.iter().any(|zone| zone.id == new_frame));
        assert!(doc.undo());
        assert!(doc.sheet().zones.iter().all(|zone| zone.id != new_frame));
        assert!(doc.redo());
        assert!(doc.sheet().zones.iter().any(|zone| zone.id == new_frame));
    }

    #[test]
    fn moving_resizing_and_removing_zone_preserve_content() {
        let mut sheet = Sheet::new("Map", "Central");
        let floating = sheet.add_floating("Floating", Vec2::new(125.0, 130.0));
        let zone = sheet
            .create_zone("Ideas", vec![floating], frame(0.0, 0.0, 200.0, 200.0))
            .unwrap();
        let slide = sheet
            .add_presentation_slide(
                "Ideas",
                PresentationSource::Zone(zone),
                frame(0.0, 0.0, 200.0, 200.0),
            )
            .unwrap();
        sheet.move_zone(zone, Vec2::new(20.0, -10.0)).unwrap();
        assert_eq!(
            sheet.topic(floating).unwrap().position,
            Some(Vec2::new(145.0, 120.0))
        );
        assert_eq!(sheet.zones[0].frame, frame(20.0, -10.0, 200.0, 200.0));
        assert!(sheet.resize_zone(zone, Vec2::new(99.0, 200.0)).is_err());
        sheet.resize_zone(zone, Vec2::new(250.0, 225.0)).unwrap();
        sheet.remove_zone(zone).unwrap();
        assert!(sheet.contains(floating));
        assert!(sheet.presentation.slides.is_empty());
        assert!(sheet.remove_presentation_slide(slide).is_err());
        sheet.validate().unwrap();
    }

    #[test]
    fn deleting_topic_roots_cleans_zone_and_branch_slide_references() {
        let mut sheet = Sheet::new("Map", "Central");
        let branch = sheet.add_child(sheet.root, None, "Branch");
        let floating = sheet.add_floating("Floating", Vec2::new(120.0, 120.0));
        let zone = sheet
            .create_zone("Ideas", vec![floating], frame(0.0, 0.0, 200.0, 200.0))
            .unwrap();
        sheet
            .add_presentation_slide(
                "Branch",
                PresentationSource::Branch(branch),
                frame(0.0, 0.0, 200.0, 200.0),
            )
            .unwrap();
        sheet
            .add_presentation_slide(
                "Ideas",
                PresentationSource::Zone(zone),
                frame(0.0, 0.0, 200.0, 200.0),
            )
            .unwrap();
        sheet.detach_subtree(branch).unwrap();
        assert_eq!(sheet.presentation.slides.len(), 1);
        sheet.detach_subtree(floating).unwrap();
        assert!(sheet.zones.is_empty());
        assert!(sheet.presentation.slides.is_empty());
        sheet.validate().unwrap();
    }

    #[test]
    fn duplicating_and_moving_topics_never_leave_stale_sources_or_memberships() {
        let mut sheet = Sheet::new("Map", "Central");
        let branch = sheet.add_child(sheet.root, None, "Branch");
        let floating = sheet.add_floating("Floating", Vec2::new(160.0, 120.0));
        let zone = sheet
            .create_zone("Ideas", vec![floating], frame(0.0, 0.0, 200.0, 180.0))
            .unwrap();
        sheet
            .add_presentation_slide(
                "Branch",
                PresentationSource::Branch(branch),
                frame(0.0, 0.0, 200.0, 180.0),
            )
            .unwrap();
        sheet
            .add_presentation_slide(
                "Ideas",
                PresentationSource::Zone(zone),
                frame(0.0, 0.0, 200.0, 180.0),
            )
            .unwrap();

        sheet.duplicate(branch).unwrap();
        sheet.validate().unwrap();
        sheet
            .detach_to_floating(branch, Vec2::new(260.0, 180.0))
            .unwrap();
        assert!(
            sheet
                .presentation
                .slides
                .iter()
                .all(|slide| slide.source != PresentationSource::Branch(branch))
        );
        sheet.move_topic(floating, branch, 0).unwrap();
        assert!(sheet.zones.is_empty());
        assert!(sheet.presentation.slides.is_empty());
        sheet.validate().unwrap();
    }

    #[test]
    fn moving_roots_between_zones_cleans_empty_zone_slides() {
        let mut sheet = Sheet::new("Map", "Central");
        let first = sheet.add_floating("First", Vec2::new(100.0, 120.0));
        let second = sheet.add_floating("Second", Vec2::new(220.0, 120.0));
        let first_zone = sheet
            .create_zone("First zone", vec![first], frame(0.0, 0.0, 160.0, 140.0))
            .unwrap();
        let second_zone = sheet
            .create_zone("Second zone", vec![second], frame(180.0, 0.0, 160.0, 140.0))
            .unwrap();
        sheet
            .add_presentation_slide(
                "Second",
                PresentationSource::Zone(second_zone),
                frame(180.0, 0.0, 160.0, 140.0),
            )
            .unwrap();
        sheet.set_zone_roots(first_zone, vec![second]).unwrap();
        assert_eq!(sheet.zones.len(), 1);
        assert_eq!(sheet.zones[0].roots, vec![second]);
        assert!(sheet.presentation.slides.is_empty());
        sheet.validate().unwrap();
    }

    #[test]
    fn saved_zone_and_presentation_roundtrip_and_legacy_sheet_defaults() {
        let mut sheet = Sheet::new("Map", "Central");
        let floating = sheet.add_floating("Floating", Vec2::new(140.0, 150.0));
        let zone = sheet
            .create_zone("Ideas", vec![floating], frame(0.0, 0.0, 300.0, 200.0))
            .unwrap();
        sheet
            .add_presentation_slide(
                "Ideas",
                PresentationSource::Zone(zone),
                frame(0.0, 0.0, 300.0, 200.0),
            )
            .unwrap();
        let json = serde_json::to_value(&sheet).unwrap();
        let restored: Sheet = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(restored, sheet);
        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("zones");
        legacy.as_object_mut().unwrap().remove("presentation");
        let restored: Sheet = serde_json::from_value(legacy).unwrap();
        assert!(restored.zones.is_empty());
        assert!(restored.presentation.slides.is_empty());
    }
}

/// Document metadata.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub creator: String,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub description: Option<String>,
}

/// A Thinoda document: a set of sheets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
    #[serde(default)]
    pub active_sheet: usize,
    #[serde(default)]
    pub metadata: Metadata,
    /// Imported draw.io document data without a Thinoda field, kept for round trips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawio: Option<std::sync::Arc<crate::drawio_passthrough::DrawioDocumentPassthrough>>,
}

impl Workbook {
    pub fn new(sheet: Sheet) -> Self {
        Self {
            sheets: vec![sheet],
            active_sheet: 0,
            metadata: Metadata::default(),
            drawio: None,
        }
    }

    /// Whether any sheet needs inline-card-text-aware persistence.
    pub fn has_inline_text(&self) -> bool {
        self.sheets.iter().any(Sheet::has_inline_text)
    }

    /// Whether a sheet contains syntax metadata for source-first markup.
    pub fn has_text_markup(&self) -> bool {
        self.sheets.iter().any(Sheet::has_text_markup)
    }

    /// Whether an imported draw.io page remembers `math="1"`.
    pub fn has_drawio_page_math(&self) -> bool {
        self.sheets
            .iter()
            .any(|sheet| sheet.drawio.as_ref().is_some_and(|page| page.math))
    }

    /// Older readers reserved these settings and rejected them in passthrough.
    pub fn has_drawio_page_setup(&self) -> bool {
        self.sheets.iter().any(|sheet| {
            sheet
                .drawio
                .as_ref()
                .is_some_and(|page| page.has_page_setup())
        })
    }

    /// Whether any sheet uses card baseline overrides.
    pub fn has_card_baseline_overrides(&self) -> bool {
        self.sheets.iter().any(Sheet::has_card_baseline_overrides)
    }

    /// Whether any sheet needs waypoint-aware persistence.
    pub fn has_connector_waypoints(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_waypoints)
    }

    /// Whether any sheet needs fixed-connector-port-aware persistence.
    pub fn has_fixed_connector_ports(&self) -> bool {
        self.sheets.iter().any(Sheet::has_fixed_connector_ports)
    }

    /// Whether any sheet needs marker-aware persistence.
    pub fn has_connector_markers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_markers)
    }

    /// Whether any sheet needs the extended connector-marker format.
    pub fn has_extended_connector_markers(&self) -> bool {
        self.sheets
            .iter()
            .any(Sheet::has_extended_connector_markers)
    }

    /// Whether any sheet needs marker-size-aware persistence.
    pub fn has_connector_marker_sizes(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_marker_sizes)
    }

    /// Whether any sheet needs marker-fill-aware persistence.
    pub fn has_connector_marker_fills(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_marker_fills)
    }

    /// Whether any sheet needs diamond-marker-aware persistence.
    pub fn has_diamond_connector_markers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_diamond_connector_markers)
    }

    /// Whether any sheet needs oval-marker-aware persistence.
    pub fn has_oval_connector_markers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_oval_connector_markers)
    }

    /// Whether any sheet needs half-circle-marker-aware persistence.
    pub fn has_half_circle_connector_markers(&self) -> bool {
        self.sheets
            .iter()
            .any(Sheet::has_half_circle_connector_markers)
    }

    /// Whether any sheet needs bar-marker-aware persistence.
    pub fn has_bar_connector_markers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_bar_connector_markers)
    }

    /// Whether any sheet needs draw.io marker-library-aware persistence.
    pub fn has_library_connector_markers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_library_connector_markers)
    }

    /// Whether any sheet needs line-jump-aware persistence.
    pub fn has_connector_line_jumps(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_line_jumps)
    }

    /// Whether any sheet needs draw.io edge-route-aware persistence.
    pub fn has_drawio_edge_routes(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_edge_routes)
    }

    /// Whether any sheet needs connector edge-shape-aware persistence.
    pub fn has_connector_edge_shapes(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_edge_shapes)
    }

    /// Whether any sheet needs connector-label-aware persistence.
    pub fn has_connector_labels(&self) -> bool {
        self.sheets.iter().any(Sheet::has_connector_labels)
    }

    /// Whether any sheet needs object-data-aware persistence.
    pub fn has_object_data(&self) -> bool {
        self.sheets.iter().any(Sheet::has_object_data)
    }

    /// Whether any sheet needs shape-style-aware persistence.
    pub fn has_shape_styles(&self) -> bool {
        self.sheets.iter().any(Sheet::has_shape_styles)
    }

    pub fn has_label_styles(&self) -> bool {
        self.sheets.iter().any(Sheet::has_label_styles)
    }

    /// Whether any sheet needs inline-label-aware persistence.
    pub fn has_rich_labels(&self) -> bool {
        self.sheets.iter().any(Sheet::has_rich_labels)
    }

    /// Whether any sheet needs rich-connector-label-aware persistence.
    pub fn has_rich_connector_labels(&self) -> bool {
        self.sheets.iter().any(Sheet::has_rich_connector_labels)
    }

    /// Whether any sheet has an additional connector label with inline formatting.
    pub fn has_rich_extra_connector_labels(&self) -> bool {
        self.sheets
            .iter()
            .any(Sheet::has_rich_extra_connector_labels)
    }

    /// Whether any sheet needs layer-aware persistence.
    pub fn has_layers(&self) -> bool {
        self.sheets.iter().any(Sheet::has_layers)
    }

    /// Whether any sheet needs table-aware persistence.
    pub fn has_tables(&self) -> bool {
        self.sheets.iter().any(Sheet::has_tables)
    }

    /// Whether any sheet needs draw.io segment-route-aware persistence.
    pub fn has_drawio_segment_routes(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_segment_routes)
    }

    /// Whether any sheet needs adjustable-corner-aware persistence.
    pub fn has_shape_rounding(&self) -> bool {
        self.sheets.iter().any(Sheet::has_shape_rounding)
    }

    /// Whether any sheet needs standard draw.io rectangle rounding.
    pub fn has_drawio_rectangle_rounding(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_rectangle_rounding)
    }

    /// Whether any sheet needs partial-rectangle-aware persistence.
    pub fn has_rectangle_sides(&self) -> bool {
        self.sheets.iter().any(Sheet::has_rectangle_sides)
    }

    /// Whether any sheet needs double-ellipse-aware persistence.
    pub fn has_double_ellipses(&self) -> bool {
        self.sheets.iter().any(Sheet::has_double_ellipses)
    }

    /// Whether any sheet needs Sankey-aware persistence.
    pub fn has_sankey(&self) -> bool {
        self.sheets.iter().any(Sheet::has_sankey)
    }

    /// Whether any sheet needs final-state-aware persistence.
    pub fn has_final_states(&self) -> bool {
        self.sheets.iter().any(Sheet::has_final_states)
    }

    pub fn has_stencils(&self) -> bool {
        self.sheets.iter().any(Sheet::has_stencils)
    }

    pub fn has_data_tables(&self) -> bool {
        self.sheets.iter().any(Sheet::has_data_tables)
    }

    pub fn has_smart_objects(&self) -> bool {
        self.sheets.iter().any(Sheet::has_smart_objects)
    }

    pub fn has_v2_smart_views(&self) -> bool {
        self.sheets.iter().any(Sheet::has_v2_smart_views)
    }

    pub fn has_drawio_passthrough(&self) -> bool {
        self.drawio.is_some() || self.has_drawio_page_passthrough()
    }

    pub fn has_drawio_page_passthrough(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_passthrough)
    }

    pub fn has_drawio_zone_source_ids(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_zone_source_ids)
    }

    pub fn has_drawio_topic_source_ids(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_topic_source_ids)
    }

    pub fn has_drawio_group_source_ids(&self) -> bool {
        self.sheets.iter().any(Sheet::has_drawio_group_source_ids)
    }

    pub fn has_scene_hierarchy(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_hierarchy)
    }

    pub fn has_scene_collapse(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_collapse)
    }

    pub fn has_scene_layout_policies(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_layout_policies)
    }

    pub fn has_scene_fill_last_resize(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_fill_last_resize)
    }

    pub fn has_scene_grow_parent_resize(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_grow_parent_resize)
    }

    pub fn has_scene_fit_parent_resize(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_fit_parent_resize)
    }

    pub fn has_scene_distribute_resize(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_distribute_resize)
    }

    pub fn has_scene_cross_axis_fill(&self) -> bool {
        self.sheets.iter().any(Sheet::has_scene_cross_axis_fill)
    }

    pub fn has_semantic_model(&self) -> bool {
        self.sheets.iter().any(Sheet::has_semantic_model)
    }

    /// Whether any stencil instance pins a specific definition revision.
    pub fn has_stencil_definition_hashes(&self) -> bool {
        self.sheets.iter().any(Sheet::has_stencil_definition_hashes)
    }

    /// Whether any stencil instance carries an embedded definition closure.
    pub fn has_stencil_definition_closures(&self) -> bool {
        self.sheets
            .iter()
            .any(Sheet::has_stencil_definition_closures)
    }

    /// Resolves embedded stencil package closures after loading persisted data.
    pub fn hydrate_stencil_packages(&mut self) -> Result<(), String> {
        for sheet in &mut self.sheets {
            sheet.hydrate_stencil_packages()?;
        }
        Ok(())
    }

    pub fn active(&self) -> &Sheet {
        &self.sheets[self.active_sheet.min(self.sheets.len() - 1)]
    }

    pub fn active_mut(&mut self) -> &mut Sheet {
        let i = self.active_sheet.min(self.sheets.len() - 1);
        &mut self.sheets[i]
    }

    /// Creates a derived, text-masked document. Structure, colors and task states
    /// remain observable; this is not a guarantee of anonymity.
    pub fn masked_copy(&self) -> Self {
        let mut copy = self.clone();
        copy.metadata = Metadata::default();
        copy.drawio = None;
        for (sheet_index, sheet) in copy.sheets.iter_mut().enumerate() {
            sheet.fim = None;
            sheet.drawio = None;
            sheet.resources = Default::default();
            sheet.title = format!("Sheet {}", sheet_index + 1);
            sheet.theme.font_family = None;
            if let Some(custom) = &mut sheet.theme.custom_theme {
                custom.name = "Custom Theme".into();
                custom.font_family = None;
                for role in [
                    crate::theme::Level::Central,
                    crate::theme::Level::Main,
                    crate::theme::Level::Sub,
                    crate::theme::Level::Floating,
                    crate::theme::Level::Summary,
                ] {
                    custom.roles.get_mut(role).font_family = None;
                }
            }
            if !crate::theme::Theme::IDS.contains(&sheet.theme.theme_id.as_str()) {
                sheet.theme.theme_id = crate::theme::ThemeSettings::default().theme_id;
            }
            let hidden_anchor = sheet.is_anchor(sheet.root).then_some(sheet.root);
            let mut topic_index = 0;
            for topic in sheet.topics.values_mut() {
                if Some(topic.id) == hidden_anchor {
                    topic.title.clear();
                } else {
                    topic_index += 1;
                    topic.title = format!("Topic {topic_index}");
                }
                topic.notes = None;
                topic.labels.clear();
                topic.hyperlink = None;
                topic.drawio_source_id = None;
                topic.image = None;
                topic.attachment = None;
                topic.image_size = None;
                topic.image_below = false;
                topic.markers.clear();
                topic.marker_colors.clear();
                topic.style.font_family = None;
            }
            for (index, relationship) in sheet.relationships.iter_mut().enumerate() {
                relationship.title = format!("Relationship {}", index + 1);
            }
            for boundary in &mut sheet.boundaries {
                boundary.title = None;
            }
            for (index, zone) in sheet.zones.iter_mut().enumerate() {
                zone.name = format!("Frame {}", index + 1);
                zone.drawio_source_id = None;
            }
            for (index, slide) in sheet.presentation.slides.iter_mut().enumerate() {
                slide.title = format!("Slide {}", index + 1);
            }
            crate::board::mask_canvas(sheet);
            if let Some(semantic) = &mut sheet.semantic {
                for (id, entity) in &mut semantic.entities {
                    entity.set_name(format!("Entity {id}"));
                    match entity {
                        crate::semantic::SemanticEntity::Participant(value) => {
                            value.description.clear()
                        }
                        crate::semantic::SemanticEntity::Role(value) => value.description.clear(),
                        crate::semantic::SemanticEntity::Process(value) => {
                            value.description.clear()
                        }
                        crate::semantic::SemanticEntity::Lane(value) => value.description.clear(),
                        crate::semantic::SemanticEntity::Step(value) => {
                            value.description.clear();
                            value.rationale = None;
                        }
                        crate::semantic::SemanticEntity::UseCase(value) => {
                            value.intent.clear();
                            value.description.clear();
                        }
                        crate::semantic::SemanticEntity::Boundary(value) => {
                            value.description.clear()
                        }
                    }
                }
                for (id, relation) in &mut semantic.relations {
                    match relation {
                        crate::semantic::SemanticRelation::Sequence { label, .. } => {
                            if !label.is_empty() {
                                *label = format!("Relation {id}");
                            }
                        }
                        crate::semantic::SemanticRelation::Exchange {
                            label,
                            payload_description,
                            ..
                        } => {
                            if !label.is_empty() {
                                *label = format!("Relation {id}");
                            }
                            payload_description.clear();
                        }
                        _ => {}
                    }
                }
                for draft in &mut semantic.unresolved {
                    draft.reference_text = "Unresolved reference".into();
                }
                let bindings: Vec<_> = semantic
                    .bindings
                    .iter()
                    .map(|(object, binding)| (*object, *binding))
                    .collect();
                for (object_id, binding) in bindings {
                    let Some(object) = sheet.canvas.object(object_id) else {
                        continue;
                    };
                    let label = object.label().to_owned();
                    match binding {
                        crate::semantic::SemanticBinding::Entity(entity_id) => {
                            if let Some(entity) = semantic.entities.get_mut(&entity_id) {
                                entity.set_name(label);
                            }
                        }
                        crate::semantic::SemanticBinding::Relation(relation_id) => {
                            if let Some(relation) = semantic.relations.get_mut(&relation_id) {
                                relation.set_display_label(label);
                            }
                        }
                    }
                }
            }
        }
        copy
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.sheets.is_empty() {
            return Err("workbook has no sheets".into());
        }
        if let Some(drawio) = &self.drawio {
            drawio.validate()?;
        }
        self.validate_resource_limits()?;
        for (i, s) in self.sheets.iter().enumerate() {
            s.validate().map_err(|e| format!("sheet {i}: {e}"))?;
        }
        Ok(())
    }

    pub(crate) fn validate_resources(&self) -> Result<(), String> {
        self.validate_resource_limits()?;
        for (i, s) in self.sheets.iter().enumerate() {
            s.validate_resources()
                .map_err(|e| format!("sheet {i}: {e}"))?;
        }
        Ok(())
    }

    fn validate_resource_limits(&self) -> Result<(), String> {
        let resource_bytes = self.sheets.iter().fold(0usize, |total, sheet| {
            total.saturating_add(sheet.resources.byte_len())
        });
        if resource_bytes > crate::resources::MAX_WORKBOOK_RESOURCE_BYTES {
            return Err("workbook embedded resources exceed 64 MiB".into());
        }
        let resource_count = self.sheets.iter().fold(0usize, |total, sheet| {
            total.saturating_add(sheet.resources.entries.len())
        });
        if resource_count > crate::resources::MAX_RESOURCES {
            return Err("workbook embedded resources exceed 128 entries".into());
        }
        Ok(())
    }
}

impl Default for Workbook {
    fn default() -> Self {
        crate::templates::blank("Map 1", "Central Topic", "Main Topic", 4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationship_and_boundary_labels_carry_inline_markup() {
        let mut sheet = Sheet::new("S", "Root");
        let a = sheet.insert_child(sheet.root, "A").unwrap();
        let b = sheet.insert_child(sheet.root, "B").unwrap();
        let rel = sheet.add_relationship(a, b).unwrap();
        let boundary = sheet.add_boundary(&[a, b]).unwrap();
        sheet
            .set_relationship_title(rel, "**links** to `B`")
            .unwrap();
        sheet
            .set_boundary_title(boundary, Some("_Group_ & co".into()))
            .unwrap();
        assert!(!sheet.has_text_markup());
        assert_eq!(sheet.relationships[0].display_title(), "**links** to `B`");

        let inline = crate::MarkupSyntax::gfm(crate::MarkupProfile::Inline);
        sheet
            .set_relationship_title_syntax(rel, Some(inline.clone()))
            .unwrap();
        sheet
            .set_boundary_title_syntax(boundary, Some(inline))
            .unwrap();
        assert!(sheet.has_text_markup());
        sheet.validate().unwrap();
        assert_eq!(sheet.relationships[0].display_title(), "links to B");
        assert_eq!(
            sheet.boundaries[0].display_title().as_deref(),
            Some("Group & co")
        );
        assert!(
            sheet
                .set_relationship_title_syntax(
                    rel,
                    Some(crate::MarkupSyntax::gfm(crate::MarkupProfile::Label)),
                )
                .is_err()
        );
        sheet.relationships[0].title_syntax =
            Some(crate::MarkupSyntax::gfm(crate::MarkupProfile::Label));
        assert!(sheet.validate().unwrap_err().contains("Inline profile"));
    }

    #[test]
    fn markup_metadata_cannot_coexist_with_inline_formatting() {
        let mut sheet = Sheet::new("S", "Root");
        let mut rich_title = crate::InlineText::default();
        rich_title
            .update_range("Root", 0..4, |style| style.bold = Some(true))
            .unwrap();
        let topic = sheet.topic_mut(sheet.root).unwrap();
        topic.title_syntax = Some(crate::MarkupSyntax::gfm(crate::MarkupProfile::Inline));
        topic.inline_text = rich_title;
        assert!(
            sheet
                .validate()
                .unwrap_err()
                .contains("cannot combine markup syntax with inline text formatting")
        );

        let mut sheet = Sheet::new("Board", "");
        let mut shape = crate::CanvasObject::shape(
            crate::ShapeKind::Rectangle,
            crate::Rect::from_min_size(crate::Vec2::ZERO, crate::Vec2::new(80.0, 60.0)),
        );
        shape.set_label("Label").unwrap();
        let mut rich_label = crate::InlineText::default();
        rich_label
            .update_range("Label", 0..5, |style| style.italic = Some(true))
            .unwrap();
        let id = sheet.add_canvas_object(shape).unwrap();
        let shape = sheet.canvas.object_mut(id).unwrap();
        shape.label_rich_text = Some(std::sync::Arc::new(rich_label));
        shape.label_syntax = Some(crate::MarkupSyntax::gfm(crate::MarkupProfile::Label));
        assert!(
            sheet
                .validate()
                .unwrap_err()
                .contains("cannot combine markup syntax with inline label formatting")
        );
    }

    #[test]
    fn update_semantic_relation_validates_before_replacing_the_record() {
        use crate::semantic::{
            Participant, ParticipantKind, PerformerRef, Role, SemanticEntity, SemanticEntityId,
            SemanticRelation,
        };

        let mut sheet = Sheet::new("S", "Root");
        let participant_a = sheet
            .add_semantic_entity(SemanticEntity::Participant(Participant {
                kind: ParticipantKind::Human,
                name: "A".into(),
                description: String::new(),
            }))
            .unwrap();
        let participant_b = sheet
            .add_semantic_entity(SemanticEntity::Participant(Participant {
                kind: ParticipantKind::Human,
                name: "B".into(),
                description: String::new(),
            }))
            .unwrap();
        let role = sheet
            .add_semantic_entity(SemanticEntity::Role(Role {
                name: "Reviewer".into(),
                description: String::new(),
            }))
            .unwrap();
        let relation_id = sheet
            .add_semantic_relation(SemanticRelation::RoleFulfillment {
                participant: participant_a,
                role,
            })
            .unwrap();

        sheet
            .update_semantic_relation(
                relation_id,
                SemanticRelation::RoleFulfillment {
                    participant: participant_b,
                    role,
                },
            )
            .unwrap();
        assert!(matches!(
            sheet.semantic.as_ref().unwrap().relations.get(&relation_id),
            Some(SemanticRelation::RoleFulfillment { participant, role: actual_role })
                if *participant == participant_b && *actual_role == role
        ));

        let previous = sheet.semantic.clone().unwrap();
        assert!(
            sheet
                .update_semantic_relation(
                    relation_id,
                    SemanticRelation::Accountability {
                        target: participant_a,
                        accountable: PerformerRef::Role(SemanticEntityId(u64::MAX)),
                    },
                )
                .is_err()
        );
        assert_eq!(sheet.semantic.as_ref().unwrap(), &previous);
    }

    fn sample() -> (Sheet, TopicId, TopicId, TopicId) {
        let mut s = Sheet::new("S", "Root");
        let a = s.add_child(s.root, None, "A");
        let b = s.add_child(s.root, None, "B");
        let a1 = s.add_child(a, None, "A1");
        (s, a, b, a1)
    }

    #[test]
    fn masked_copy_removes_every_free_text_field_without_changing_source_or_structure() {
        let (mut s, a, b, _) = sample();
        let summary = s.add_summary(&[a, b], "SECRET Summary").unwrap();
        s.add_child(summary, None, "SECRET summary child");
        s.add_boundary(&[a, b]).unwrap();
        s.boundaries[0].title = Some("SECRET boundary".into());
        s.add_relationship(a, b).unwrap();
        s.relationships[0].title = "SECRET relationship".into();
        s.title = "SECRET sheet".into();
        s.theme.theme_id = "SECRET custom theme".into();
        s.theme.font_family = Some("SECRET font".into());
        for topic in s.topics.values_mut() {
            topic.title = "SECRET title".into();
            topic.notes = Some("SECRET notes".into());
            topic.labels = vec!["SECRET label".into()];
            topic.markers = vec!["SECRET marker".into()];
            topic.hyperlink = Some("file:///SECRET/file".into());
            topic.image = Some("SECRET image path".into());
            topic.style.font_family = Some("SECRET topic font".into());
            topic.todo = Some(true);
        }
        let mut semantic_shape = crate::board::CanvasObject::shape(
            crate::board::ShapeKind::Rectangle,
            crate::geometry::Rect::from_min_size(
                crate::geometry::Vec2::ZERO,
                crate::geometry::Vec2::new(80.0, 40.0),
            ),
        );
        if let crate::board::CanvasObjectKind::Shape { label, .. } = &mut semantic_shape.kind {
            *label = "SECRET semantic task".into();
        }
        let semantic_object = s.add_canvas_object(semantic_shape).unwrap();
        let step = s
            .add_semantic_entity(crate::semantic::SemanticEntity::Step(
                crate::semantic::Step {
                    kind: crate::semantic::StepKind::Task,
                    automation: crate::semantic::AutomationMode::Manual,
                    name: "SECRET semantic task".into(),
                    description: "SECRET semantic description".into(),
                    rationale: Some("SECRET rationale".into()),
                },
            ))
            .unwrap();
        s.bind_semantic_occurrence(
            semantic_object,
            crate::semantic::SemanticBinding::Entity(step),
        )
        .unwrap();
        s.semantic
            .as_mut()
            .unwrap()
            .unresolved
            .push(crate::semantic::UnresolvedReferenceDraft {
                relation: None,
                slot: crate::semantic::SemanticReferenceSlot::From,
                expected: crate::semantic::SemanticEntityKind::Step,
                reference_text: "SECRET unresolved source".into(),
            });
        let mut book = Workbook::new(s);
        book.metadata.creator = "SECRET creator".into();
        book.metadata.description = Some("SECRET description".into());
        book.metadata.created = Some("SECRET date".into());
        book.metadata.modified = Some("SECRET changed".into());
        book.sheets.push(book.sheets[0].clone());
        book.active_sheet = 1;
        let original = book.clone();
        let copy = book.masked_copy();
        copy.validate().unwrap();
        assert!(!serde_json::to_string(&copy).unwrap().contains("SECRET"));
        assert_eq!(copy.metadata, Metadata::default());
        assert_eq!(copy.sheets.len(), 2);
        assert_eq!(copy.active_sheet, 1);
        for (masked, source) in copy.sheets.iter().zip(&book.sheets) {
            assert_eq!(masked.root, source.root);
            assert_eq!(masked.summaries, source.summaries);
            assert_eq!(masked.structure, source.structure);
            for (id, topic) in &masked.topics {
                assert_eq!(topic.parent, source.topics[id].parent);
                assert_eq!(topic.children, source.topics[id].children);
                assert_eq!(topic.todo, Some(true));
            }
        }
        assert_eq!(book, original);
        assert_eq!(copy.masked_copy(), copy);
    }

    #[test]
    fn masked_board_removes_legacy_anchor_frame_and_scene_text() {
        let mut sheet = Sheet::new("SECRET board", "SECRET old anchor");
        sheet.root_mode = crate::SheetRootMode::Hidden;
        let card = sheet.add_floating("SECRET card", Vec2::new(50.0, 50.0));
        let frame = sheet
            .create_board_frame(
                "SECRET frame",
                Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 200.0)),
            )
            .unwrap();
        sheet.set_zone_roots(frame, vec![card]).unwrap();
        sheet
            .add_presentation_slide(
                "SECRET scene",
                PresentationSource::Zone(frame),
                Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 200.0)),
            )
            .unwrap();
        let mut shape = crate::CanvasObject::shape(
            crate::ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(50.0, 50.0)),
        );
        if let crate::CanvasObjectKind::Shape { label, .. } = &mut shape.kind {
            *label = "SECRET shape".into();
        }
        shape.alt_text = "SECRET alt".into();
        sheet.add_canvas_object(shape).unwrap();
        let mut container = crate::CanvasObject::shape(
            crate::ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::new(300.0, 0.0), Vec2::new(200.0, 200.0)),
        );
        if let crate::CanvasObjectKind::Shape { label, .. } = &mut container.kind {
            *label = "SECRET container".into();
        }
        let container_id = sheet.add_canvas_object(container).unwrap();
        sheet.canvas.scene.containers.insert(container_id);
        let mut child = crate::CanvasObject::shape(
            crate::ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::new(320.0, 40.0), Vec2::new(80.0, 40.0)),
        );
        if let crate::CanvasObjectKind::Shape { label, .. } = &mut child.kind {
            *label = "SECRET child".into();
        }
        let child_id = sheet.add_canvas_object(child).unwrap();
        sheet.canvas.scene.parents.insert(child_id, container_id);
        sheet
            .set_canvas_container_collapsed(
                container_id,
                Some(Rect::from_min_size(
                    Vec2::new(300.0, 0.0),
                    Vec2::new(200.0, 40.0),
                )),
            )
            .unwrap();
        let mut package = crate::stencil_object::find_package("thinoda.general")
            .unwrap()
            .clone();
        package.id = "SECRET.package".into();
        package.title = "SECRET library".into();
        let stencil = crate::stencil_object::new_object(
            &package,
            package.definition("message").unwrap(),
            Vec2::new(100.0, 100.0),
        );
        sheet.add_canvas_object(stencil).unwrap();
        let source = Workbook::new(sheet);
        let scene = source.active().canvas.scene.clone();
        let masked = source.masked_copy();
        masked.validate().unwrap();
        assert!(!serde_json::to_string(&masked).unwrap().contains("SECRET"));
        assert_eq!(masked.active().canvas.scene, scene);
        assert!(masked.active().resources.is_empty());
        assert!(!masked.has_stencils());
        assert!(masked.active().root_topic().title.is_empty());
        assert_eq!(masked.active().zones[0].name, "Frame 1");
        assert_eq!(masked.active().presentation.slides[0].title, "Slide 1");
        assert_eq!(masked.masked_copy(), masked);
    }

    #[test]
    fn build_and_query_tree() {
        let (s, a, b, a1) = sample();
        assert_eq!(s.children(s.root), &[a, b]);
        assert_eq!(s.parent(a1), Some(a));
        assert_eq!(s.depth(a1), 2);
        assert_eq!(s.ancestors(a1), vec![a, s.root]);
        assert_eq!(s.index_in_parent(b), Some(1));
        assert_eq!(s.main_branch_of(a1), Some(a));
        assert_eq!(s.main_branch_of(s.root), None);
        assert_eq!(s.subtree_ids(s.root), vec![s.root, a, a1, b]);
        assert!(s.is_ancestor_or_self(a, a1));
        assert!(!s.is_ancestor_or_self(b, a1));
        s.validate().unwrap();
    }

    #[test]
    fn detach_and_attach_roundtrip() {
        let (mut s, a, b, a1) = sample();
        let sub = s.detach_subtree(a).unwrap();
        assert_eq!(sub.len(), 2);
        assert!(!s.contains(a1));
        s.validate().unwrap();
        s.attach_child(b, 0, sub).unwrap();
        assert_eq!(s.parent(a), Some(b));
        assert_eq!(s.depth(a1), 3);
        s.validate().unwrap();
    }

    #[test]
    fn cannot_detach_root() {
        let (mut s, ..) = sample();
        assert!(s.detach_subtree(s.root).is_none());
    }

    #[test]
    fn detach_removes_dangling_relationships_and_boundaries() {
        let (mut s, a, b, a1) = sample();
        let rid = s.alloc_relationship_id();
        s.relationships.push(Relationship {
            id: rid,
            from: a1,
            to: b,
            title: String::new(),
            color: None,
            control_points: None,
            title_syntax: None,
        });
        let bid = s.alloc_boundary_id();
        s.boundaries.push(Boundary {
            id: bid,
            parent: a,
            range: None,
            title: None,
            color: None,
            title_syntax: None,
        });
        s.detach_subtree(a).unwrap();
        assert!(s.relationships.is_empty());
        assert!(s.boundaries.is_empty());
        s.validate().unwrap();
    }

    #[test]
    fn ranges_follow_child_insert_and_remove() {
        let mut s = Sheet::new("S", "Root");
        let kids: Vec<_> = (0..4)
            .map(|i| s.add_child(s.root, None, format!("{i}")))
            .collect();
        let bid = s.alloc_boundary_id();
        s.boundaries.push(Boundary {
            id: bid,
            parent: s.root,
            range: Some(ChildRange { start: 1, end: 2 }),
            title: None,
            color: None,
            title_syntax: None,
        });
        s.add_child(s.root, Some(0), "new first");
        assert_eq!(s.boundaries[0].range, Some(ChildRange { start: 2, end: 3 }));
        s.detach_subtree(kids[1]).unwrap();
        assert_eq!(s.boundaries[0].range, Some(ChildRange { start: 2, end: 2 }));
        s.detach_subtree(kids[2]).unwrap();
        assert!(s.boundaries.is_empty());
        s.validate().unwrap();
    }

    #[test]
    fn reassign_ids_produces_fresh_ids() {
        let (mut s, a, ..) = sample();
        let mut sub = s.copy_subtree(a).unwrap();
        sub.reassign_ids(&mut s);
        assert_ne!(sub.root, a);
        let root = sub.root;
        s.attach_child(s.root, 0, sub).unwrap();
        assert_eq!(s.children(root).len(), 1);
        s.validate().unwrap();
    }

    #[test]
    fn structure_class_roundtrip() {
        for st in Structure::ALL {
            assert_eq!(Structure::from_xmind_class(st.xmind_class()), Some(st));
        }
        assert_eq!(
            Structure::from_xmind_class("org.xmind.ui.map"),
            Some(Structure::MapClockwise)
        );
        assert_eq!(
            Structure::from_xmind_class("org.xmind.ui.timeline.vertical.btt"),
            Some(Structure::TimelineVertical)
        );
        assert_eq!(Structure::from_xmind_class("bogus"), None);
    }

    #[test]
    fn serde_roundtrip() {
        let (s, ..) = sample();
        let wb = Workbook::new(s);
        let json = serde_json::to_string(&wb).unwrap();
        let back: Workbook = serde_json::from_str(&json).unwrap();
        assert_eq!(wb, back);
    }
}
