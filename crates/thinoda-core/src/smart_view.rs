//! Versioned Smart Object view definitions and a shared bounded interpreter.
//!
//! Definitions select data roles and a mark family; the interpreter turns a
//! table into renderer-neutral marks. Backends must consume this scene rather
//! than implementing chart-specific rendering logic.

use crate::{
    data_table::{Cell, Column, ColumnId, ColumnKind, DataTable, DateTimeValue, RowId},
    geometry::Color,
    schedule::LocalDate,
    smart_object::{SeriesOrientation, SmartObjectRef},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const SMART_VIEW_SCHEMA: &str = "thinoda.smart-view";
pub const SMART_VIEW_SCHEMA_VERSION: u32 = 1;
pub const SMART_VIEW_DSL_VERSION: u32 = 1;
pub const MAX_SMART_VIEW_DSL_VERSION: u32 = 2;
pub const MAX_SMART_VIEW_DEFINITION_BYTES: usize = 256 * 1024;
pub const MAX_SMART_VIEW_DEFINITIONS: usize = 128;
pub const MAX_SMART_VIEW_REQUIREMENTS: usize = 32;
pub const MAX_SMART_VIEW_ROLES: usize = 16;

pub const MAX_EXPRESSION_EVALUATIONS: usize = 200_000;
pub const MAX_TICKS_PER_AXIS: usize = 200;
pub const MAX_EMITTED_MARKS: usize = 50_000;
pub const MAX_TEXT_RUNS: usize = 10_000;
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub const MAX_HIT_REGIONS: usize = 25_000;
pub const MAX_LABEL_COLLISION_ITERATIONS: usize = 100_000;
pub const MAX_PLOTTED_SERIES: usize = 32;
pub const MAX_PLOTTED_POINTS: usize = 20_000;
const MAX_TIMELINE_EVENTS: usize = 2_000;
const MAX_TIMELINE_LANES: usize = 32;
const MAX_DIAGNOSTICS: usize = 200;
const MAX_LABEL_CHARS: usize = 256;

const BUILTIN_DEFINITIONS: [&str; 50] = [
    include_str!("../../../assets/smart-views/chart.column.json"),
    include_str!("../../../assets/smart-views/chart.bar.json"),
    include_str!("../../../assets/smart-views/chart.line.json"),
    include_str!("../../../assets/smart-views/chart.area.json"),
    include_str!("../../../assets/smart-views/chart.pie.json"),
    include_str!("../../../assets/smart-views/chart.doughnut.json"),
    include_str!("../../../assets/smart-views/chart.scatter.json"),
    include_str!("../../../assets/smart-views/timeline.horizontal.json"),
    include_str!("../../../assets/smart-views/timeline.vertical.json"),
    // List (5)
    include_str!("../../../assets/smart-views/diagram.list.block.json"),
    include_str!("../../../assets/smart-views/diagram.list.vertical-box.json"),
    include_str!("../../../assets/smart-views/diagram.list.grouped.json"),
    include_str!("../../../assets/smart-views/diagram.list.hexagon.json"),
    include_str!("../../../assets/smart-views/diagram.list.accent.json"),
    // Process (6)
    include_str!("../../../assets/smart-views/diagram.process.basic.json"),
    include_str!("../../../assets/smart-views/diagram.process.chevron.json"),
    include_str!("../../../assets/smart-views/diagram.process.vertical.json"),
    include_str!("../../../assets/smart-views/diagram.process.detailed.json"),
    include_str!("../../../assets/smart-views/diagram.process.step-up.json"),
    include_str!("../../../assets/smart-views/diagram.process.bending.json"),
    // Cycle (4)
    include_str!("../../../assets/smart-views/diagram.cycle.basic.json"),
    include_str!("../../../assets/smart-views/diagram.cycle.block.json"),
    include_str!("../../../assets/smart-views/diagram.cycle.segmented.json"),
    include_str!("../../../assets/smart-views/diagram.cycle.radial.json"),
    // Hierarchy (4)
    include_str!("../../../assets/smart-views/diagram.hierarchy.org-chart.json"),
    include_str!("../../../assets/smart-views/diagram.hierarchy.name-title.json"),
    include_str!("../../../assets/smart-views/diagram.hierarchy.horizontal.json"),
    include_str!("../../../assets/smart-views/diagram.hierarchy.list.json"),
    // Relationship (7)
    include_str!("../../../assets/smart-views/diagram.relationship.venn.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.linear-venn.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.radial.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.target.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.funnel.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.balance.json"),
    include_str!("../../../assets/smart-views/diagram.relationship.equation.json"),
    // Matrix (3)
    include_str!("../../../assets/smart-views/diagram.matrix.basic.json"),
    include_str!("../../../assets/smart-views/diagram.matrix.titled.json"),
    include_str!("../../../assets/smart-views/diagram.matrix.grid.json"),
    // Pyramid (3)
    include_str!("../../../assets/smart-views/diagram.pyramid.basic.json"),
    include_str!("../../../assets/smart-views/diagram.pyramid.inverted.json"),
    include_str!("../../../assets/smart-views/diagram.pyramid.list.json"),
    // Picture (2)
    include_str!("../../../assets/smart-views/diagram.picture.blocks.json"),
    include_str!("../../../assets/smart-views/diagram.picture.circles.json"),
    // Sequence (2)
    include_str!("../../../assets/smart-views/diagram.sequence.dots-horizontal.json"),
    include_str!("../../../assets/smart-views/diagram.sequence.alternating.json"),
    // Meet the team (2)
    include_str!("../../../assets/smart-views/diagram.team.cards.json"),
    include_str!("../../../assets/smart-views/diagram.team.oval.json"),
    // Text card (3)
    include_str!("../../../assets/smart-views/diagram.card.numbered.json"),
    include_str!("../../../assets/smart-views/diagram.card.quote.json"),
    include_str!("../../../assets/smart-views/diagram.card.short-line.json"),
];

const INTERPRETER_CAPABILITIES: &[&str] = &[
    "mark.rect",
    "mark.path",
    "mark.arc",
    "mark.point",
    "mark.text",
    "mark.axis",
    "mark.legend",
    "scale.linear",
    "scale.band",
    "stack.signed",
    "scale.civil-time",
    "sequence-scale",
    "lane-layout",
    "label-collision",
    "diagram.grid",
    "diagram.flow",
    "diagram.cycle",
    "diagram.tree",
    "diagram.radial",
    "diagram.venn",
    "diagram.target",
    "diagram.matrix",
    "diagram.pyramid",
    "diagram.funnel",
    "diagram.balance",
];

/// One versioned JSON view definition. The hash is over its normalized,
/// serde-serialized representation, matching the pinned reference contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmartViewDefinition {
    pub schema: String,
    pub schema_version: u32,
    pub dsl_version: u32,
    pub package: String,
    pub id: String,
    pub title: String,
    pub revision: u32,
    #[serde(default)]
    pub requires: Vec<String>,
    pub roles: Vec<String>,
    pub mark: SmartMarkFamily,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<crate::smart_diagram::DiagramCategory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<crate::smart_diagram::DiagramSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SmartMarkFamily {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Timeline,
    Diagram,
}

impl SmartViewDefinition {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_SMART_VIEW_DEFINITION_BYTES {
            return Err(format!(
                "smart view definition exceeds {MAX_SMART_VIEW_DEFINITION_BYTES} bytes"
            ));
        }
        let definition: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("invalid view definition: {error}"))?;
        definition.validate()?;
        Ok(definition)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SMART_VIEW_SCHEMA {
            return Err("unsupported-view-schema".into());
        }
        if self.schema_version != SMART_VIEW_SCHEMA_VERSION
            || !(SMART_VIEW_DSL_VERSION..=MAX_SMART_VIEW_DSL_VERSION).contains(&self.dsl_version)
        {
            return Err("unsupported-view-schema".into());
        }
        if self.dsl_version == SMART_VIEW_DSL_VERSION {
            if self.mark == SmartMarkFamily::Diagram
                || self.category.is_some()
                || self.description.is_some()
                || self.diagram.is_some()
            {
                return Err("dslVersion 1 view definitions cannot use diagram fields".into());
            }
        } else {
            if self.mark != SmartMarkFamily::Diagram {
                return Err("dslVersion 2 view definitions require mark 'diagram'".into());
            }
            if self.category.is_none() {
                return Err("diagram view definition requires a category".into());
            }
            if let Some(description) = &self.description
                && (description.trim().is_empty() || description.chars().count() > MAX_LABEL_CHARS)
            {
                return Err("invalid smart view description".into());
            }
            let Some(spec) = &self.diagram else {
                return Err("diagram view definition requires a diagram spec".into());
            };
            spec.validate()?;
        }
        if !valid_identifier(&self.package) || !valid_identifier(&self.id) {
            return Err("invalid smart view identifier".into());
        }
        if self.title.trim().is_empty() || self.title.chars().count() > MAX_LABEL_CHARS {
            return Err("invalid smart view title".into());
        }
        if self.roles.len() > MAX_SMART_VIEW_ROLES
            || self.roles.iter().any(|role| !valid_identifier(role))
            || self.roles.iter().collect::<BTreeSet<_>>().len() != self.roles.len()
        {
            return Err("invalid smart view roles".into());
        }
        let required_roles: &[&str] = match self.mark {
            SmartMarkFamily::Scatter => &["x", "values"],
            SmartMarkFamily::Timeline => &["event_id", "start", "title"],
            SmartMarkFamily::Diagram => &["node_id", "title"],
            _ => &["category", "values"],
        };
        if required_roles
            .iter()
            .any(|role| !self.roles.iter().any(|candidate| candidate == role))
        {
            return Err("smart view definition omits a required role".into());
        }
        if self.requires.len() > MAX_SMART_VIEW_REQUIREMENTS
            || self
                .requires
                .iter()
                .any(|capability| !valid_identifier(capability))
            || self.requires.iter().collect::<BTreeSet<_>>().len() != self.requires.len()
        {
            return Err("invalid smart view requirements".into());
        }
        let mandatory_capabilities: &[&str] = match self.mark {
            SmartMarkFamily::Column | SmartMarkFamily::Bar => &[
                "mark.axis",
                "mark.rect",
                "mark.text",
                "scale.band",
                "scale.linear",
                "stack.signed",
            ],
            SmartMarkFamily::Line => &[
                "mark.axis",
                "mark.path",
                "mark.point",
                "mark.text",
                "scale.band",
                "scale.linear",
                "stack.signed",
            ],
            SmartMarkFamily::Area => &[
                "mark.axis",
                "mark.path",
                "mark.text",
                "scale.band",
                "scale.linear",
                "stack.signed",
            ],
            SmartMarkFamily::Pie | SmartMarkFamily::Doughnut => {
                &["mark.arc", "mark.legend", "mark.text"]
            }
            SmartMarkFamily::Scatter => &["mark.axis", "mark.point", "mark.text", "scale.linear"],
            SmartMarkFamily::Timeline => &[
                "label-collision",
                "lane-layout",
                "mark.axis",
                "mark.path",
                "mark.point",
                "mark.rect",
                "mark.text",
                "scale.civil-time",
                "sequence-scale",
            ],
            SmartMarkFamily::Diagram => &["mark.text"],
        };
        if mandatory_capabilities
            .iter()
            .any(|capability| !self.requires.iter().any(|required| required == capability))
        {
            return Err("smart view definition omits a required capability".into());
        }
        if let Some(spec) = &self.diagram {
            let alg_cap = spec.algorithm.capability();
            if !self.requires.iter().any(|required| required == alg_cap) {
                return Err(format!(
                    "diagram view definition omits required capability {alg_cap}"
                ));
            }
        }
        let encoded = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        if encoded.len() > MAX_SMART_VIEW_DEFINITION_BYTES {
            return Err(format!(
                "smart view definition exceeds {MAX_SMART_VIEW_DEFINITION_BYTES} bytes"
            ));
        }
        Ok(())
    }

    pub fn content_hash(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        format!("{:x}", Sha256::digest(bytes))
    }
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'/' | b':')
        })
}

/// Built-in definitions are parsed once from the shipped JSON assets.
pub fn builtin_smart_view_definitions() -> &'static [SmartViewDefinition] {
    static DEFINITIONS: std::sync::OnceLock<Vec<SmartViewDefinition>> = std::sync::OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        BUILTIN_DEFINITIONS
            .iter()
            .map(|json| {
                SmartViewDefinition::from_json(json.as_bytes())
                    .expect("bundled smart view definition must validate")
            })
            .collect()
    })
}

pub fn builtin_smart_view(package: &str, id: &str) -> Option<&'static SmartViewDefinition> {
    builtin_smart_view_definitions()
        .iter()
        .find(|definition| definition.package == package && definition.id == id)
}

/// Resolves an embedded definition first, then a matching built-in definition.
/// A missing or malformed embedded package is returned as an error so callers
/// can surface a diagnostic instead of silently substituting another view.
pub fn resolve_smart_view_definition(
    reference: &crate::smart_object::SmartViewRef,
    resources: &crate::resources::ResourceStore,
) -> Result<Option<SmartViewDefinition>, String> {
    reference.validate()?;
    if let Some(resource_reference) = &reference.package_resource {
        let resource = resources.get(resource_reference)?;
        let expected_id = resource_reference
            .strip_prefix(crate::resources::RESOURCE_PREFIX)
            .ok_or("not an embedded resource reference")?;
        if resource.id() != expected_id {
            return Err("smart view package resource digest mismatch".into());
        }
        if resource.media_type != "application/json" {
            return Err("smart view package resource must be JSON".into());
        }
        return SmartViewDefinition::from_json(resource.bytes()).map(Some);
    }
    Ok(builtin_smart_view(&reference.package, &reference.definition).cloned())
}

/// Conservative detector for whether a Smart Object view requires DSL v2
/// (SmartArt diagrams or any newer DSL) persistence/interchange support.
pub fn is_v2_smart_view(
    reference: &crate::smart_object::SmartViewRef,
    resources: &crate::resources::ResourceStore,
) -> bool {
    if let Some(resource_reference) = &reference.package_resource
        && let Ok(resource) = resources.get(resource_reference)
    {
        if let Ok(def) = SmartViewDefinition::from_json(resource.bytes()) {
            return def.dsl_version >= 2 || def.mark == SmartMarkFamily::Diagram;
        }
        // If embedded JSON has a higher dslVersion or mark == "diagram", be conservative.
        if let Ok(raw) = serde_json::from_slice::<serde_json::Value>(resource.bytes()) {
            let dsl = raw
                .get("dslVersion")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(1);
            let mark = raw.get("mark").and_then(serde_json::Value::as_str);
            return dsl >= 2 || mark == Some("diagram");
        }
    }
    if let Some(def) = builtin_smart_view(&reference.package, &reference.definition) {
        return def.dsl_version >= 2 || def.mark == SmartMarkFamily::Diagram;
    }
    reference.definition.starts_with("diagram.")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmartViewContext {
    pub rect: SceneRect,
    pub palette: Vec<Color>,
    pub locale: String,
    pub as_of: Option<SmartViewAsOf>,
    /// Optional canvas background color used to compute text contrast over translucent fills.
    pub background: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartViewAsOf {
    /// Viewer-local civil time, represented as a floating date-time.
    pub local: DateTimeValue,
    /// The same instant as seconds since 0001-01-01T00:00Z.
    pub utc_seconds: i64,
}

impl Default for SmartViewContext {
    fn default() -> Self {
        Self {
            rect: SceneRect {
                x: 0.0,
                y: 0.0,
                width: 640.0,
                height: 360.0,
            },
            palette: vec![
                Color::rgb(66, 133, 244),
                Color::rgb(234, 67, 53),
                Color::rgb(52, 168, 83),
                Color::rgb(251, 188, 5),
                Color::rgb(171, 71, 188),
                Color::rgb(0, 172, 193),
                Color::rgb(255, 112, 67),
                Color::rgb(124, 179, 66),
            ],
            locale: "en".into(),
            as_of: None,
            background: None,
        }
    }
}

/// Requested budgets may lower, but can never raise, the interpreter's hard caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterpreterBudget {
    pub expression_evaluations: usize,
    pub ticks_per_axis: usize,
    pub emitted_marks: usize,
    pub text_runs: usize,
    pub text_bytes: usize,
    pub hit_regions: usize,
    pub label_collision_iterations: usize,
    pub plotted_series: usize,
    pub plotted_points: usize,
}

impl Default for InterpreterBudget {
    fn default() -> Self {
        Self {
            expression_evaluations: MAX_EXPRESSION_EVALUATIONS,
            ticks_per_axis: MAX_TICKS_PER_AXIS,
            emitted_marks: MAX_EMITTED_MARKS,
            text_runs: MAX_TEXT_RUNS,
            text_bytes: MAX_TEXT_BYTES,
            hit_regions: MAX_HIT_REGIONS,
            label_collision_iterations: MAX_LABEL_COLLISION_ITERATIONS,
            plotted_series: MAX_PLOTTED_SERIES,
            plotted_points: MAX_PLOTTED_POINTS,
        }
    }
}

impl InterpreterBudget {
    fn bounded(self) -> Self {
        Self {
            expression_evaluations: self.expression_evaluations.min(MAX_EXPRESSION_EVALUATIONS),
            ticks_per_axis: self.ticks_per_axis.min(MAX_TICKS_PER_AXIS),
            emitted_marks: self.emitted_marks.min(MAX_EMITTED_MARKS),
            text_runs: self.text_runs.min(MAX_TEXT_RUNS),
            text_bytes: self.text_bytes.min(MAX_TEXT_BYTES),
            hit_regions: self.hit_regions.min(MAX_HIT_REGIONS),
            label_collision_iterations: self
                .label_collision_iterations
                .min(MAX_LABEL_COLLISION_ITERATIONS),
            plotted_series: self.plotted_series.min(MAX_PLOTTED_SERIES),
            plotted_points: self.plotted_points.min(MAX_PLOTTED_POINTS),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmartScene {
    pub marks: Vec<SmartMark>,
    pub text_runs: Vec<SmartTextRun>,
    pub hit_regions: Vec<SmartHitRegion>,
    pub diagnostics: Vec<SmartViewDiagnostic>,
    pub diagnostic_overflow: usize,
    pub accessible_summary: String,
    pub placeholder: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SmartMark {
    Rect {
        bounds: SceneRect,
        fill: Color,
        series: SeriesKey,
        row: Option<RowId>,
        value: f64,
    },
    Path {
        points: Vec<[f64; 2]>,
        closed: bool,
        fill: Option<Color>,
        stroke: Color,
        series: SeriesKey,
    },
    Arc {
        center: [f64; 2],
        inner_radius: f64,
        outer_radius: f64,
        start_radians: f64,
        end_radians: f64,
        fill: Color,
        row: Option<RowId>,
        series: SeriesKey,
        value: f64,
    },
    Point {
        center: [f64; 2],
        radius: f64,
        fill: Color,
        series: SeriesKey,
        row: Option<RowId>,
        value: f64,
    },
    Axis {
        start: [f64; 2],
        end: [f64; 2],
        minimum: f64,
        maximum: f64,
        ticks: usize,
        horizontal: bool,
    },
    Legend {
        bounds: SceneRect,
        series: SeriesKey,
        color: Color,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeriesKey {
    Column(ColumnId),
    Row(RowId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmartTextRun {
    pub text: String,
    pub bounds: SceneRect,
    pub role: SmartTextRole,
    pub full_text: String,
    /// Optional explicit text color (e.g. luminance-contrasting label over filled shapes).
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartTextRole {
    Title,
    Subtitle,
    Category,
    Legend,
    DataLabel,
    NodeTitle,
    NodeBody,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmartHitRegion {
    pub bounds: SceneRect,
    pub row: Option<RowId>,
    pub column: Option<ColumnId>,
    pub series: Option<SeriesKey>,
    pub tooltip: String,
    pub link: Option<String>,
    /// Optional inner bounds for inline text editing on interactive diagram parts.
    pub edit_bounds: Option<SceneRect>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SmartViewDiagnosticCode {
    UnboundRole,
    MissingColumn,
    InvalidCell,
    NegativeInPartToWhole,
    ZeroTotal,
    PercentStackNegative,
    TooManySlices,
    PointsClipped,
    LabelOverflow,
    ValueOverflow,
    UnsupportedViewCapability,
    HashMismatch,
    LimitExceeded,
    UnsupportedSchema,
    RenderBudgetExceeded,
    InvalidDefinition,
    UnsupportedMark,
    DuplicateEventId,
    EmptyEventId,
    InvalidEventId,
    MissingStart,
    MissingTitle,
    EndBeforeStart,
    InvalidEnd,
    InvalidMarker,
    MixedZoneMode,
    EventsClustered,
    TickBudgetExceeded,
    EventsOutsideRange,
    EmptyNodeId,
    DuplicateNodeId,
    MissingParent,
    CycleInHierarchy,
    MaxDepthExceeded,
    NodesExceedLayoutCapacity,
    InvalidNodeType,
    InvalidColor,
}

impl SmartViewDiagnosticCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::UnboundRole => "unbound-role",
            Self::MissingColumn => "missing-column",
            Self::InvalidCell => "invalid-cell",
            Self::NegativeInPartToWhole => "negative-in-part-to-whole",
            Self::ZeroTotal => "zero-total",
            Self::PercentStackNegative => "percent-stack-negative",
            Self::TooManySlices => "too-many-slices",
            Self::PointsClipped => "points-clipped",
            Self::LabelOverflow => "label-overflow",
            Self::ValueOverflow => "value-overflow",
            Self::UnsupportedViewCapability => "unsupported-view-capability",
            Self::HashMismatch => "hash-mismatch",
            Self::LimitExceeded => "limit-exceeded",
            Self::UnsupportedSchema => "unsupported-schema",
            Self::RenderBudgetExceeded => "render-budget-exceeded",
            Self::InvalidDefinition => "invalid-definition",
            Self::UnsupportedMark => "unsupported-mark",
            Self::DuplicateEventId => "duplicate-event-id",
            Self::EmptyEventId => "empty-event-id",
            Self::InvalidEventId => "invalid-event-id",
            Self::MissingStart => "missing-start",
            Self::MissingTitle => "missing-title",
            Self::EndBeforeStart => "end-before-start",
            Self::InvalidEnd => "invalid-end",
            Self::InvalidMarker => "invalid-marker",
            Self::MixedZoneMode => "mixed-zone-mode",
            Self::EventsClustered => "events-clustered",
            Self::TickBudgetExceeded => "tick-budget-exceeded",
            Self::EventsOutsideRange => "events-outside-range",
            Self::EmptyNodeId => "empty-node-id",
            Self::DuplicateNodeId => "duplicate-node-id",
            Self::MissingParent => "missing-parent",
            Self::CycleInHierarchy => "cycle-in-hierarchy",
            Self::MaxDepthExceeded => "max-depth-exceeded",
            Self::NodesExceedLayoutCapacity => "nodes-exceed-layout-capacity",
            Self::InvalidNodeType => "invalid-node-type",
            Self::InvalidColor => "invalid-color",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartViewDiagnostic {
    pub code: SmartViewDiagnosticCode,
    pub row: Option<RowId>,
    pub column: Option<ColumnId>,
}

#[derive(Default)]
pub(crate) struct DiagnosticSet {
    items: Vec<SmartViewDiagnostic>,
    overflow: usize,
}

impl DiagnosticSet {
    pub(crate) fn add(
        &mut self,
        code: SmartViewDiagnosticCode,
        row: Option<RowId>,
        column: Option<ColumnId>,
    ) {
        let item = SmartViewDiagnostic { code, row, column };
        if self.items.contains(&item) {
            return;
        }
        if self.items.len() == MAX_DIAGNOSTICS {
            self.overflow = self.overflow.saturating_add(1);
        } else {
            self.items.push(item);
        }
    }
}

/// Interpret one pinned Smart Object view into deterministic renderer-neutral output.
/// Any fatal error returns a placeholder with no partial marks.
pub fn interpret_smart_view(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: Option<&SmartViewDefinition>,
    context: &SmartViewContext,
    requested_budget: InterpreterBudget,
) -> SmartScene {
    let mut diagnostics = DiagnosticSet::default();
    if object.validate().is_err() || object.table != table.id {
        diagnostics.add(SmartViewDiagnosticCode::UnsupportedSchema, None, None);
        return placeholder("Invalid Smart Object reference", diagnostics);
    }
    let Some(definition) = definition else {
        diagnostics.add(SmartViewDiagnosticCode::UnsupportedSchema, None, None);
        return placeholder("Unsupported Smart Object view", diagnostics);
    };
    if let Err(error) = definition.validate() {
        let code = if error == "unsupported-view-schema" {
            SmartViewDiagnosticCode::UnsupportedSchema
        } else {
            SmartViewDiagnosticCode::InvalidDefinition
        };
        diagnostics.add(code, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if definition.package != object.view.package || definition.id != object.view.definition {
        diagnostics.add(SmartViewDiagnosticCode::UnsupportedSchema, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if definition.content_hash() != object.view.definition_hash.to_ascii_lowercase() {
        diagnostics.add(SmartViewDiagnosticCode::HashMismatch, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if let Err(code) = validate_options(object, definition.mark) {
        diagnostics.add(code, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if definition
        .requires
        .iter()
        .any(|requirement| !INTERPRETER_CAPABILITIES.contains(&requirement.as_str()))
    {
        diagnostics.add(
            SmartViewDiagnosticCode::UnsupportedViewCapability,
            None,
            None,
        );
        return placeholder(&definition.title, diagnostics);
    }
    if table.validate().is_err() {
        diagnostics.add(SmartViewDiagnosticCode::UnsupportedSchema, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if object
        .options
        .get("titleText")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|text| text.chars().count() > MAX_LABEL_CHARS)
        || object
            .options
            .get("subtitleText")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|text| text.chars().count() > MAX_LABEL_CHARS)
    {
        diagnostics.add(SmartViewDiagnosticCode::LimitExceeded, None, None);
        return placeholder(&definition.title, diagnostics);
    }
    if !valid_rect(context.rect) {
        diagnostics.add(SmartViewDiagnosticCode::InvalidDefinition, None, None);
        return placeholder(&definition.title, diagnostics);
    }

    let budget = requested_budget.bounded();
    let mut output = OutputBuilder::new(budget, &mut diagnostics);
    let built = match definition.mark {
        SmartMarkFamily::Pie | SmartMarkFamily::Doughnut => {
            build_part_to_whole(table, object, definition, context, &mut output)
        }
        SmartMarkFamily::Scatter => build_scatter(table, object, definition, context, &mut output),
        SmartMarkFamily::Timeline => {
            build_timeline(table, object, definition, context, &mut output)
        }
        SmartMarkFamily::Diagram => build_diagram(table, object, definition, context, &mut output),
        _ => build_cartesian(table, object, definition, context, &mut output),
    };
    if let Err(failure) = built {
        output
            .diagnostics
            .add(failure.code, failure.row, failure.column);
        return placeholder(
            &definition.title,
            DiagnosticSet {
                items: output.diagnostics.items.clone(),
                overflow: output.diagnostics.overflow,
            },
        );
    }
    if let Err(failure) = output.check_label_collisions() {
        output
            .diagnostics
            .add(failure.code, failure.row, failure.column);
        return placeholder(
            &definition.title,
            DiagnosticSet {
                items: output.diagnostics.items.clone(),
                overflow: output.diagnostics.overflow,
            },
        );
    }
    output.finish(definition, table, object, context)
}

fn validate_options(
    object: &SmartObjectRef,
    mark: SmartMarkFamily,
) -> Result<(), SmartViewDiagnosticCode> {
    for key in ["titleText", "subtitleText"] {
        if object.options.get(key).is_some_and(|value| {
            value
                .as_str()
                .is_none_or(|text| text.chars().count() > MAX_LABEL_CHARS)
        }) {
            return Err(SmartViewDiagnosticCode::LimitExceeded);
        }
    }
    for key in ["valueMin", "valueMax", "tickCount"] {
        if object
            .options
            .get(key)
            .is_some_and(|value| value.as_f64().is_none_or(|number| !number.is_finite()))
        {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
    }
    if object.options.get("tickCount").is_some_and(|value| {
        value.as_f64().is_none_or(|number| {
            number.fract() != 0.0 || !(2.0..=MAX_TICKS_PER_AXIS as f64).contains(&number)
        })
    }) {
        return Err(SmartViewDiagnosticCode::LimitExceeded);
    }
    if object
        .options
        .get("markers")
        .is_some_and(|value| value.as_bool().is_none())
    {
        return Err(SmartViewDiagnosticCode::InvalidDefinition);
    }
    if let Some(value) = object.options.get("stacking") {
        let allowed = matches!(
            mark,
            SmartMarkFamily::Column
                | SmartMarkFamily::Bar
                | SmartMarkFamily::Line
                | SmartMarkFamily::Area
        ) && value
            .as_str()
            .is_some_and(|value| matches!(value, "none" | "stacked" | "percent"));
        if !allowed {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
    }
    if let Some(value) = object.options.get("emptyCells") {
        let allowed = match mark {
            SmartMarkFamily::Column | SmartMarkFamily::Bar => value
                .as_str()
                .is_some_and(|value| matches!(value, "gap" | "zero")),
            SmartMarkFamily::Line | SmartMarkFamily::Area => value
                .as_str()
                .is_some_and(|value| matches!(value, "gap" | "zero" | "connect")),
            _ => false,
        };
        if !allowed {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
    }
    if let Some(value) = object.options.get("dataLabels") {
        let allowed = match mark {
            SmartMarkFamily::Pie | SmartMarkFamily::Doughnut => value
                .as_str()
                .is_some_and(|value| matches!(value, "off" | "value" | "category" | "percent")),
            SmartMarkFamily::Scatter => value
                .as_str()
                .is_some_and(|value| matches!(value, "off" | "value")),
            SmartMarkFamily::Timeline | SmartMarkFamily::Diagram => false,
            _ => value
                .as_str()
                .is_some_and(|value| matches!(value, "off" | "value" | "category")),
        };
        if !allowed {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
    }
    if mark == SmartMarkFamily::Diagram {
        if object
            .options
            .get("reverse")
            .is_some_and(|value| value.as_bool().is_none())
        {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
        if object.options.get("colorMode").is_some_and(|value| {
            value.as_str().is_none_or(|mode| {
                crate::smart_diagram::DiagramColorMode::from_option(mode).is_none()
            })
        }) {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
        for forbidden in ["layout", "timeScale", "labels", "todayMarker", "tickUnit"] {
            if object.options.contains_key(forbidden) {
                return Err(SmartViewDiagnosticCode::InvalidDefinition);
            }
        }
    }
    if mark == SmartMarkFamily::Timeline {
        for (key, values) in [
            ("layout", &["single", "alternating", "lanes"][..]),
            ("timeScale", &["proportional", "sequence"][..]),
            (
                "labels",
                &["title", "titleDate", "titleDateDescription"][..],
            ),
        ] {
            if object
                .options
                .get(key)
                .is_some_and(|value| value.as_str().is_none_or(|value| !values.contains(&value)))
            {
                return Err(SmartViewDiagnosticCode::InvalidDefinition);
            }
        }
        if object
            .options
            .get("todayMarker")
            .is_some_and(|value| value.as_bool().is_none())
        {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
        if object.options.get("tickUnit").is_some_and(|value| {
            value.as_str().is_none_or(|value| {
                !matches!(
                    value,
                    "auto" | "hour" | "day" | "week" | "month" | "quarter" | "year" | "decade"
                )
            })
        }) {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
        if object
            .options
            .get("valueMin")
            .and_then(serde_json::Value::as_f64)
            .zip(
                object
                    .options
                    .get("valueMax")
                    .and_then(serde_json::Value::as_f64),
            )
            .is_some_and(|(minimum, maximum)| minimum >= maximum)
        {
            return Err(SmartViewDiagnosticCode::InvalidDefinition);
        }
    }
    Ok(())
}

fn valid_rect(rect: SceneRect) -> bool {
    finite_rect(rect)
        && rect.width > 0.0
        && rect.height > 0.0
        && (rect.x + rect.width).is_finite()
        && (rect.y + rect.height).is_finite()
}

fn finite_rect(rect: SceneRect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .into_iter()
        .all(f64::is_finite)
        && (rect.x + rect.width).is_finite()
        && (rect.y + rect.height).is_finite()
}

fn placeholder(title: &str, diagnostics: DiagnosticSet) -> SmartScene {
    SmartScene {
        marks: Vec::new(),
        text_runs: Vec::new(),
        hit_regions: Vec::new(),
        diagnostics: diagnostics.items,
        diagnostic_overflow: diagnostics.overflow,
        accessible_summary: format!("{title}: view unavailable"),
        placeholder: true,
    }
}

#[derive(Debug)]
pub(crate) struct BuildFailure {
    code: SmartViewDiagnosticCode,
    row: Option<RowId>,
    column: Option<ColumnId>,
}

impl BuildFailure {
    pub(crate) fn diagnostic(code: SmartViewDiagnosticCode) -> Self {
        Self {
            code,
            row: None,
            column: None,
        }
    }

    fn at(code: SmartViewDiagnosticCode, row: Option<RowId>, column: Option<ColumnId>) -> Self {
        Self { code, row, column }
    }
}

pub(crate) struct OutputBuilder<'a> {
    budget: InterpreterBudget,
    marks: Vec<SmartMark>,
    text_runs: Vec<SmartTextRun>,
    hit_regions: Vec<SmartHitRegion>,
    text_bytes: usize,
    point_count: usize,
    evaluations: usize,
    pub(crate) accessible_details: Option<String>,
    pub(crate) skip_label_collision_check: bool,
    pub(crate) diagnostics: &'a mut DiagnosticSet,
}

impl<'a> OutputBuilder<'a> {
    fn new(budget: InterpreterBudget, diagnostics: &'a mut DiagnosticSet) -> Self {
        Self {
            budget,
            marks: Vec::new(),
            text_runs: Vec::new(),
            hit_regions: Vec::new(),
            text_bytes: 0,
            point_count: 0,
            evaluations: 0,
            accessible_details: None,
            skip_label_collision_check: false,
            diagnostics,
        }
    }

    pub(crate) fn evaluate(&mut self) -> Result<(), BuildFailure> {
        self.evaluations = self.evaluations.saturating_add(1);
        if self.evaluations > self.budget.expression_evaluations {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        Ok(())
    }

    fn point(&mut self) -> Result<(), BuildFailure> {
        self.point_count = self.point_count.saturating_add(1);
        if self.point_count > self.budget.plotted_points {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        Ok(())
    }

    pub(crate) fn mark(&mut self, mark: SmartMark) -> Result<(), BuildFailure> {
        let finite = match &mark {
            SmartMark::Rect { bounds, value, .. } => finite_rect(*bounds) && value.is_finite(),
            SmartMark::Path { points, .. } => {
                points.iter().flatten().all(|value| value.is_finite())
            }
            SmartMark::Arc {
                center,
                inner_radius,
                outer_radius,
                start_radians,
                end_radians,
                value,
                ..
            } => {
                center.iter().all(|value| value.is_finite())
                    && [
                        *inner_radius,
                        *outer_radius,
                        *start_radians,
                        *end_radians,
                        *value,
                    ]
                    .into_iter()
                    .all(f64::is_finite)
            }
            SmartMark::Point {
                center,
                radius,
                value,
                ..
            } => {
                center.iter().all(|value| value.is_finite())
                    && radius.is_finite()
                    && value.is_finite()
            }
            SmartMark::Axis {
                start,
                end,
                minimum,
                maximum,
                ..
            } => {
                start.iter().chain(end).all(|value| value.is_finite())
                    && minimum.is_finite()
                    && maximum.is_finite()
            }
            SmartMark::Legend { bounds, .. } => finite_rect(*bounds),
        };
        if !finite {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
            ));
        }
        if self.marks.len() >= self.budget.emitted_marks {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        self.marks.push(mark);
        Ok(())
    }

    fn text(
        &mut self,
        text: &str,
        bounds: SceneRect,
        role: SmartTextRole,
    ) -> Result<(), BuildFailure> {
        self.text_colored(text, bounds, role, None)
    }

    pub(crate) fn text_colored(
        &mut self,
        text: &str,
        bounds: SceneRect,
        role: SmartTextRole,
        color: Option<Color>,
    ) -> Result<(), BuildFailure> {
        if !finite_rect(bounds) {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
            ));
        }
        if self.text_runs.len() >= self.budget.text_runs {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        let full_text = text.to_owned();
        let clipped = elide(text, MAX_LABEL_CHARS);
        if clipped != full_text {
            self.diagnostics
                .add(SmartViewDiagnosticCode::LabelOverflow, None, None);
        }
        let bytes = full_text.len();
        self.text_bytes = self.text_bytes.saturating_add(bytes);
        if self.text_bytes > self.budget.text_bytes {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        self.text_runs.push(SmartTextRun {
            text: clipped,
            bounds,
            role,
            full_text,
            color,
        });
        Ok(())
    }

    pub(crate) fn hit(&mut self, hit: SmartHitRegion) -> Result<(), BuildFailure> {
        if !finite_rect(hit.bounds) {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
            ));
        }
        self.text_bytes = self.text_bytes.saturating_add(hit.tooltip.len());
        if self.text_bytes > self.budget.text_bytes {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        if self.hit_regions.len() >= self.budget.hit_regions {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        self.hit_regions.push(hit);
        Ok(())
    }

    fn check_label_collisions(&mut self) -> Result<(), BuildFailure> {
        if self.skip_label_collision_check {
            return Ok(());
        }
        let label_indices = self
            .text_runs
            .iter()
            .enumerate()
            .filter_map(|(index, run)| {
                matches!(run.role, SmartTextRole::Category | SmartTextRole::DataLabel)
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        let mut iterations = 0usize;
        for left in 0..label_indices.len() {
            for right in (left + 1)..label_indices.len() {
                iterations = iterations.saturating_add(1);
                if iterations > self.budget.label_collision_iterations {
                    return Err(BuildFailure::diagnostic(
                        SmartViewDiagnosticCode::RenderBudgetExceeded,
                    ));
                }
                let first = self.text_runs[label_indices[left]].bounds;
                let second = self.text_runs[label_indices[right]].bounds;
                if rects_overlap(first, second) {
                    self.diagnostics
                        .add(SmartViewDiagnosticCode::LabelOverflow, None, None);
                }
            }
        }
        Ok(())
    }

    fn finish(
        self,
        definition: &SmartViewDefinition,
        table: &DataTable,
        object: &SmartObjectRef,
        context: &SmartViewContext,
    ) -> SmartScene {
        let value_columns = object.bindings.get("values");
        let mut summary = if definition.mark == SmartMarkFamily::Diagram {
            format!("{} diagram, {} items", definition.title, table.rows.len())
        } else if definition.mark == SmartMarkFamily::Timeline {
            let unplaced = crate::timeline::TimelineBinding::from_smart_object(object)
                .ok()
                .and_then(|binding| {
                    let column = table
                        .columns
                        .iter()
                        .find(|column| column.id == binding.start)?;
                    let index = table.columns.iter().position(|item| item.id == column.id)?;
                    Some(
                        table
                            .rows
                            .iter()
                            .filter(|row| {
                                crate::timeline::timeline_instant(&row.cells[index], &column.kind)
                                    .is_none()
                            })
                            .count(),
                    )
                })
                .unwrap_or(0);
            format!(
                "{} timeline, {} events, {} unplaced",
                definition.title,
                table.rows.len(),
                unplaced
            )
        } else {
            let series_count = match object.series_orientation {
                SeriesOrientation::Columns => value_columns.map_or(0, Vec::len),
                SeriesOrientation::Rows => table.rows.len(),
            };
            let category_count = match object.series_orientation {
                SeriesOrientation::Columns => table.rows.len(),
                SeriesOrientation::Rows => value_columns.map_or(0, Vec::len),
            };
            let mut minimum = f64::INFINITY;
            let mut maximum = f64::NEG_INFINITY;
            for id in value_columns.into_iter().flatten() {
                let Some(index) = table.columns.iter().position(|column| column.id == *id) else {
                    continue;
                };
                for row in &table.rows {
                    if let Some(value) = row.cells.get(index).and_then(numeric_cell) {
                        minimum = minimum.min(value);
                        maximum = maximum.max(value);
                    }
                }
            }
            let mut summary = format!(
                "{} chart, {series_count} series, {category_count} categories",
                definition.title
            );
            if minimum.is_finite() && maximum.is_finite() {
                summary.push_str(&format!(
                    ", values {} to {}",
                    format_number(minimum, &context.locale),
                    format_number(maximum, &context.locale)
                ));
            }
            summary
        };
        if element_enabled(object, "title", true)
            && let Some(title) = object
                .options
                .get("titleText")
                .and_then(|value| value.as_str())
            && !title.is_empty()
        {
            summary.push_str(&format!(", titled {title}"));
        }
        if let Some(details) = self.accessible_details {
            summary.push_str("; ");
            summary.push_str(&details);
        }
        SmartScene {
            marks: self.marks,
            text_runs: self.text_runs,
            hit_regions: self.hit_regions,
            diagnostics: self.diagnostics.items.clone(),
            diagnostic_overflow: self.diagnostics.overflow,
            accessible_summary: summary,
            placeholder: false,
        }
    }
}

fn elide(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut result = text
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect::<String>();
    result.push('…');
    result
}

fn rects_overlap(first: SceneRect, second: SceneRect) -> bool {
    first.x < second.x + second.width
        && first.x + first.width > second.x
        && first.y < second.y + second.height
        && first.y + first.height > second.y
}

fn option_string<'a>(object: &'a SmartObjectRef, name: &str, fallback: &'a str) -> &'a str {
    object
        .options
        .get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(fallback)
}

fn option_number(object: &SmartObjectRef, name: &str) -> Option<f64> {
    object.options.get(name).and_then(serde_json::Value::as_f64)
}

fn element_enabled(object: &SmartObjectRef, name: &str, default: bool) -> bool {
    object.elements.get(name).copied().unwrap_or(default)
}

fn data_label_mode(object: &SmartObjectRef) -> &str {
    option_string(object, "dataLabels", "off")
}

fn color(context: &SmartViewContext, index: usize) -> Color {
    context
        .palette
        .get(index % context.palette.len().max(1))
        .copied()
        .unwrap_or(Color::rgb(66, 133, 244))
}

fn bound_column<'a>(
    table: &'a DataTable,
    object: &SmartObjectRef,
    role: &str,
    required: bool,
    output: &mut OutputBuilder<'_>,
) -> Result<Option<&'a Column>, BuildFailure> {
    let Some(ids) = object.bindings.get(role) else {
        if required {
            output
                .diagnostics
                .add(SmartViewDiagnosticCode::UnboundRole, None, None);
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::UnboundRole,
            ));
        }
        return Ok(None);
    };
    if ids.len() != 1 {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::UnboundRole, None, None);
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnboundRole,
        ));
    }
    let column = table.columns.iter().find(|column| column.id == ids[0]);
    if column.is_none() {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::MissingColumn, None, Some(ids[0]));
        return Err(BuildFailure::at(
            SmartViewDiagnosticCode::MissingColumn,
            None,
            Some(ids[0]),
        ));
    }
    Ok(column)
}

fn bound_value_columns<'a>(
    table: &'a DataTable,
    object: &SmartObjectRef,
    output: &mut OutputBuilder<'_>,
) -> Result<Vec<&'a Column>, BuildFailure> {
    let ids = object.bindings.get("values").ok_or_else(|| {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::UnboundRole, None, None);
        BuildFailure::diagnostic(SmartViewDiagnosticCode::UnboundRole)
    })?;
    if ids.is_empty() || ids.len() > MAX_PLOTTED_SERIES {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    let mut columns = Vec::with_capacity(ids.len());
    for id in ids {
        let column = table.columns.iter().find(|column| column.id == *id);
        let Some(column) = column else {
            return Err(BuildFailure::at(
                SmartViewDiagnosticCode::MissingColumn,
                None,
                Some(*id),
            ));
        };
        if !matches!(column.kind, ColumnKind::Number) {
            return Err(BuildFailure::at(
                SmartViewDiagnosticCode::UnboundRole,
                None,
                Some(*id),
            ));
        }
        columns.push(column);
    }
    Ok(columns)
}

#[derive(Clone)]
struct PlotSeries {
    key: SeriesKey,
    name: String,
    column: Option<ColumnId>,
    values: Vec<Option<f64>>,
}

struct PlotData {
    categories: Vec<String>,
    category_rows: Vec<Option<RowId>>,
    category_columns: Vec<Option<ColumnId>>,
    series: Vec<PlotSeries>,
}

fn chart_data(
    table: &DataTable,
    object: &SmartObjectRef,
    locale: &str,
    output: &mut OutputBuilder<'_>,
) -> Result<PlotData, BuildFailure> {
    let value_columns = bound_value_columns(table, object, output)?;
    let category_column = bound_column(table, object, "category", false, output)?;
    let category_index = category_column.and_then(|column| {
        table
            .columns
            .iter()
            .position(|candidate| candidate.id == column.id)
    });
    let mut categories = Vec::new();
    let mut category_rows = Vec::new();
    let mut category_columns = Vec::new();
    let mut series = Vec::new();
    match object.series_orientation {
        SeriesOrientation::Columns => {
            if value_columns.len() > output.budget.plotted_series {
                return Err(BuildFailure::diagnostic(
                    SmartViewDiagnosticCode::LimitExceeded,
                ));
            }
            for row in &table.rows {
                categories.push(
                    category_index
                        .and_then(|index| row.cells.get(index))
                        .map(|cell| cell_label(cell, locale))
                        .filter(|value| !value.is_empty())
                        .unwrap_or_else(|| (categories.len() + 1).to_string()),
                );
                category_rows.push(Some(row.id));
                category_columns.push(category_column.map(|column| column.id));
            }
            for column in value_columns {
                let index = table
                    .columns
                    .iter()
                    .position(|candidate| candidate.id == column.id)
                    .expect("bound column was found");
                let mut values = Vec::with_capacity(table.rows.len());
                for row in &table.rows {
                    output.evaluate()?;
                    let cell = &row.cells[index];
                    values.push(numeric_cell(cell));
                    if matches!(cell, Cell::Invalid { .. }) {
                        output.diagnostics.add(
                            SmartViewDiagnosticCode::InvalidCell,
                            Some(row.id),
                            Some(column.id),
                        );
                    }
                }
                series.push(PlotSeries {
                    key: SeriesKey::Column(column.id),
                    name: column.name.clone(),
                    column: Some(column.id),
                    values,
                });
            }
        }
        SeriesOrientation::Rows => {
            if table.rows.len() > output.budget.plotted_series {
                return Err(BuildFailure::diagnostic(
                    SmartViewDiagnosticCode::LimitExceeded,
                ));
            }
            for column in &value_columns {
                categories.push(column.name.clone());
                category_rows.push(None);
                category_columns.push(Some(column.id));
            }
            let label_index = category_index;
            for row in &table.rows {
                let name = label_index
                    .and_then(|index| row.cells.get(index))
                    .map(|cell| cell_label(cell, locale))
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| (series.len() + 1).to_string());
                let mut values = Vec::with_capacity(value_columns.len());
                for column in &value_columns {
                    output.evaluate()?;
                    let index = table
                        .columns
                        .iter()
                        .position(|candidate| candidate.id == column.id)
                        .expect("bound column was found");
                    let cell = &row.cells[index];
                    values.push(numeric_cell(cell));
                    if matches!(cell, Cell::Invalid { .. }) {
                        output.diagnostics.add(
                            SmartViewDiagnosticCode::InvalidCell,
                            Some(row.id),
                            Some(column.id),
                        );
                    }
                }
                series.push(PlotSeries {
                    key: SeriesKey::Row(row.id),
                    name,
                    column: None,
                    values,
                });
            }
        }
    }
    Ok(PlotData {
        categories,
        category_rows,
        category_columns,
        series,
    })
}

fn numeric_cell(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Number(value) if value.is_finite() => Some(*value),
        _ => None,
    }
}

fn cell_label(cell: &Cell, locale: &str) -> String {
    match cell {
        Cell::Text(text) | Cell::Link(text) => text.clone(),
        Cell::Number(value) => format_number(*value, locale),
        Cell::Date(date) => date.to_string(),
        Cell::DateTime(value) => datetime_label(*value),
        Cell::Boolean(value) => value.to_string(),
        Cell::Invalid { raw, .. } => raw.clone(),
        Cell::Empty => String::new(),
    }
}

fn format_number(value: f64, locale: &str) -> String {
    let text = value.to_string();
    let language = locale.split(['-', '_']).next().unwrap_or(locale);
    if matches!(language, "de" | "fr" | "pt" | "es" | "it" | "nl" | "ru") {
        text.replace('.', ",")
    } else {
        text
    }
}

fn datetime_label(value: DateTimeValue) -> String {
    format!(
        "{} {:02}:{:02}:{:02}",
        value.date, value.hour, value.minute, value.second
    )
}

fn add_standard_text(
    object: &SmartObjectRef,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if element_enabled(object, "title", true) {
        let title = object
            .options
            .get("titleText")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if !title.is_empty() {
            output.text(
                title,
                SceneRect {
                    x: context.rect.x,
                    y: context.rect.y,
                    width: context.rect.width,
                    height: 24.0_f64.min(context.rect.height),
                },
                SmartTextRole::Title,
            )?;
        }
    }
    if element_enabled(object, "subtitle", true) {
        let subtitle = object
            .options
            .get("subtitleText")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if !subtitle.is_empty() {
            output.text(
                subtitle,
                SceneRect {
                    x: context.rect.x,
                    y: context.rect.y + 24.0,
                    width: context.rect.width,
                    height: 20.0,
                },
                SmartTextRole::Subtitle,
            )?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct TimelineEvent {
    row: RowId,
    event_id: String,
    title: String,
    description: String,
    link: Option<String>,
    lane: usize,
    start: Option<f64>,
    end: Option<f64>,
    marker: String,
    error: Option<&'static str>,
    label: String,
}

#[derive(Debug, Clone, Copy)]
struct TimelinePlacement {
    event: usize,
    lane: usize,
    side: bool,
    coordinate: f64,
    baseline: f64,
    center: [f64; 2],
}

fn build_timeline(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    output.skip_label_collision_check = true;
    if table.rows.len() > MAX_TIMELINE_EVENTS {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    let binding = crate::timeline::TimelineBinding::from_smart_object(object).map_err(|error| {
        let code = if error.contains("missing column") {
            SmartViewDiagnosticCode::MissingColumn
        } else {
            SmartViewDiagnosticCode::UnboundRole
        };
        BuildFailure::diagnostic(code)
    })?;
    if let Err(error) = binding.validate(table) {
        let code = if error.contains("missing column") {
            SmartViewDiagnosticCode::MissingColumn
        } else if error.contains("zone mode") || error.contains("start kind") {
            SmartViewDiagnosticCode::MixedZoneMode
        } else {
            SmartViewDiagnosticCode::UnboundRole
        };
        output.diagnostics.add(code.clone(), None, None);
        return Err(BuildFailure::diagnostic(code));
    }
    let column_index = |id: ColumnId| table.columns.iter().position(|column| column.id == id);
    let event_id_index = column_index(binding.event_id)
        .ok_or_else(|| BuildFailure::diagnostic(SmartViewDiagnosticCode::MissingColumn))?;
    let start_index = column_index(binding.start)
        .ok_or_else(|| BuildFailure::diagnostic(SmartViewDiagnosticCode::MissingColumn))?;
    let end_index = binding.end.and_then(column_index);
    let title_index = column_index(binding.title)
        .ok_or_else(|| BuildFailure::diagnostic(SmartViewDiagnosticCode::MissingColumn))?;
    let description_index = binding.description.and_then(column_index);
    let link_index = binding.link.and_then(column_index);
    let lane_index = binding.lane.and_then(column_index);
    let marker_index = binding.marker.and_then(column_index);
    let start_kind = table.columns[start_index].kind;
    for diagnostic in crate::timeline::diagnose_timeline(table, &binding).items {
        let code = match diagnostic.code {
            crate::timeline::TimelineDiagnosticCode::EmptyEventId => {
                SmartViewDiagnosticCode::EmptyEventId
            }
            crate::timeline::TimelineDiagnosticCode::InvalidEventId => {
                SmartViewDiagnosticCode::InvalidEventId
            }
            crate::timeline::TimelineDiagnosticCode::DuplicateEventId => {
                SmartViewDiagnosticCode::DuplicateEventId
            }
            crate::timeline::TimelineDiagnosticCode::MissingStart => {
                SmartViewDiagnosticCode::MissingStart
            }
            crate::timeline::TimelineDiagnosticCode::InvalidCell => {
                SmartViewDiagnosticCode::InvalidCell
            }
            crate::timeline::TimelineDiagnosticCode::InvalidEnd => {
                SmartViewDiagnosticCode::InvalidEnd
            }
            crate::timeline::TimelineDiagnosticCode::EndBeforeStart => {
                SmartViewDiagnosticCode::EndBeforeStart
            }
            crate::timeline::TimelineDiagnosticCode::MissingTitle => {
                SmartViewDiagnosticCode::MissingTitle
            }
            crate::timeline::TimelineDiagnosticCode::InvalidMarker => {
                SmartViewDiagnosticCode::InvalidMarker
            }
            crate::timeline::TimelineDiagnosticCode::MixedZoneMode => {
                SmartViewDiagnosticCode::MixedZoneMode
            }
            crate::timeline::TimelineDiagnosticCode::LimitExceeded => {
                SmartViewDiagnosticCode::LimitExceeded
            }
            crate::timeline::TimelineDiagnosticCode::UnboundRole => {
                SmartViewDiagnosticCode::UnboundRole
            }
            crate::timeline::TimelineDiagnosticCode::MissingColumn => {
                SmartViewDiagnosticCode::MissingColumn
            }
        };
        output
            .diagnostics
            .add(code, diagnostic.row, diagnostic.column);
    }
    let ordered_rows = crate::timeline::ordered_event_rows(table, &binding)
        .map_err(|_| BuildFailure::diagnostic(SmartViewDiagnosticCode::UnboundRole))?;
    let layout = option_string(object, "layout", "alternating");
    let time_scale = option_string(object, "timeScale", "proportional");
    let label_mode = option_string(object, "labels", "titleDate");
    let vertical = definition.id == "timeline.vertical";

    let lane_label = |row: &crate::data_table::Row| {
        lane_index
            .and_then(|index| row.cells.get(index))
            .and_then(|cell| match cell {
                Cell::Text(value) if !value.trim().is_empty() => Some(value.trim().to_owned()),
                _ => None,
            })
            .unwrap_or_else(|| "Unassigned".to_owned())
    };
    let mut lane_names = Vec::new();
    if layout == "lanes" {
        for row in &table.rows {
            output.evaluate()?;
            let name = lane_label(row);
            if !lane_names.contains(&name) {
                lane_names.push(name);
                if lane_names.len() > MAX_TIMELINE_LANES {
                    return Err(BuildFailure::diagnostic(
                        SmartViewDiagnosticCode::LimitExceeded,
                    ));
                }
            }
        }
        if lane_names.is_empty() {
            lane_names.push("Unassigned".to_owned());
        }
    } else {
        lane_names.push("Events".to_owned());
    }

    let mut events = Vec::with_capacity(table.rows.len());
    let mut start_values = Vec::new();
    let mut sequence_values = Vec::new();
    for row_id in ordered_rows {
        output.evaluate()?;
        output.point()?;
        let row = table
            .rows
            .iter()
            .find(|row| row.id == row_id)
            .ok_or_else(|| BuildFailure::diagnostic(SmartViewDiagnosticCode::UnsupportedSchema))?;
        let event_id = match &row.cells[event_id_index] {
            Cell::Text(value) => value.trim().to_owned(),
            _ => String::new(),
        };
        let title = match &row.cells[title_index] {
            Cell::Text(value) if !value.trim().is_empty() => value.clone(),
            Cell::Empty => "(untitled)".to_owned(),
            Cell::Text(_) => "(untitled)".to_owned(),
            cell => cell_label(cell, &context.locale),
        };
        let description = description_index
            .and_then(|index| row.cells.get(index))
            .map(|cell| match cell {
                Cell::Text(value) | Cell::Invalid { raw: value, .. } => value.clone(),
                _ => String::new(),
            })
            .unwrap_or_default();
        let link = link_index
            .and_then(|index| row.cells.get(index))
            .and_then(|cell| match cell {
                Cell::Link(value) if crate::link_policy::parse_link(value).is_ok() => {
                    Some(value.clone())
                }
                _ => None,
            });
        let start = crate::timeline::timeline_instant(&row.cells[start_index], &start_kind)
            .map(|value| value as f64);
        let end_cell = end_index.and_then(|index| row.cells.get(index));
        let raw_end = end_cell.and_then(|cell| {
            crate::timeline::timeline_instant(cell, &start_kind).map(|value| value as f64)
        });
        let error = match (start, end_cell, raw_end) {
            (_, Some(Cell::Invalid { .. }), _) => Some("invalid end"),
            (Some(start), Some(_), Some(end)) if end < start => Some("end before start"),
            _ => None,
        };
        let end =
            raw_end.filter(|value| start.is_some_and(|start| *value > start) && error.is_none());
        let end_label = end_cell
            .map(|cell| timeline_cell_label(cell, start_kind))
            .unwrap_or_default();
        let default_marker = if end.is_some() { "bar" } else { "dot" };
        if marker_index
            .and_then(|index| row.cells.get(index))
            .is_some_and(|cell| {
                !matches!(cell, Cell::Empty)
                    && !matches!(
                        cell,
                        Cell::Text(value)
                            if matches!(
                                value.as_str(),
                                "dot" | "diamond" | "flag" | "bar" | "callout"
                            )
                    )
            })
        {
            output.diagnostics.add(
                SmartViewDiagnosticCode::InvalidMarker,
                Some(row.id),
                binding.marker,
            );
        }
        let marker = marker_index
            .and_then(|index| row.cells.get(index))
            .and_then(|cell| match cell {
                Cell::Text(value)
                    if matches!(
                        value.as_str(),
                        "dot" | "diamond" | "flag" | "bar" | "callout"
                    ) =>
                {
                    Some(value.as_str())
                }
                _ => None,
            })
            .unwrap_or(default_marker)
            .to_owned();
        let lane = if layout == "lanes" {
            lane_names
                .iter()
                .position(|name| *name == lane_label(row))
                .unwrap_or(0)
        } else {
            0
        };
        let date = timeline_cell_label(&row.cells[start_index], start_kind);
        let mut label = title.clone();
        if label_mode != "title" && !date.is_empty() {
            label.push_str(" · ");
            label.push_str(&date);
        }
        if time_scale == "sequence" && end.is_some() && !end_label.is_empty() {
            label.push_str(" → ");
            label.push_str(&end_label);
        }
        if label_mode == "titleDateDescription" && !description.is_empty() {
            label.push_str(" — ");
            label.push_str(&description);
        }
        if let Some(start) = start {
            start_values.push(start);
            if !sequence_values.contains(&start) {
                sequence_values.push(start);
            }
        }
        events.push(TimelineEvent {
            row: row.id,
            event_id,
            title,
            description,
            link,
            lane,
            start,
            end,
            marker,
            error,
            label,
        });
    }
    sequence_values.sort_by(f64::total_cmp);
    let mut minimum = start_values.iter().copied().fold(f64::INFINITY, f64::min);
    let mut maximum = start_values
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    if time_scale == "proportional" {
        for event in &events {
            if let Some(end) = event.end {
                maximum = maximum.max(end);
            }
        }
    }
    if !minimum.is_finite() {
        minimum = 0.0;
        maximum = 1.0;
    }
    if time_scale == "sequence" {
        minimum = 0.0;
        maximum = sequence_values.len().saturating_sub(1).max(1) as f64;
    } else if minimum == maximum {
        let padding = if matches!(start_kind, ColumnKind::Date) {
            0.5
        } else {
            1.0
        };
        minimum -= padding;
        maximum += padding;
    }
    if let Some(value) = option_number(object, "valueMin") {
        minimum = value;
    }
    if let Some(value) = option_number(object, "valueMax") {
        maximum = value;
    }
    if minimum >= maximum {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::InvalidDefinition,
        ));
    }
    let outside_events = events
        .iter()
        .filter(|event| {
            event.start.is_some_and(|start| {
                let axis_start = if time_scale == "sequence" {
                    sequence_values
                        .iter()
                        .position(|value| *value == start)
                        .unwrap_or_default() as f64
                } else {
                    start
                };
                let axis_end = if time_scale == "sequence" {
                    axis_start
                } else {
                    event.end.unwrap_or(start)
                };
                axis_end < minimum || axis_start > maximum
            })
        })
        .map(|event| event.row)
        .collect::<BTreeSet<_>>();
    if !outside_events.is_empty() {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::EventsOutsideRange, None, None);
    }

    let tick_unit = option_string(object, "tickUnit", "auto");
    let requested_ticks = option_number(object, "tickCount").map(|value| value as usize);
    let tick_count = if time_scale == "sequence" {
        requested_ticks.unwrap_or_else(|| sequence_values.len().clamp(2, 5))
    } else if tick_unit == "auto" {
        requested_ticks.unwrap_or(5)
    } else {
        let seconds = tick_unit_seconds(tick_unit);
        let axis_units_per_second = if matches!(start_kind, ColumnKind::Date) {
            1.0 / 86_400.0
        } else {
            1.0
        };
        let step = seconds * axis_units_per_second;
        ((maximum - minimum) / step).ceil().max(1.0) as usize + 1
    };
    if tick_count > output.budget.ticks_per_axis || tick_count > MAX_TICKS_PER_AXIS {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::TickBudgetExceeded, None, None);
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::TickBudgetExceeded,
        ));
    }
    let has_unplaced = events.iter().any(|event| event.start.is_none());
    let mut plot = plot_bounds(context.rect);
    if has_unplaced {
        plot.height = (plot.height - 22.0).max(1.0);
    }
    let lanes = lane_names.len();
    let lane_band = if vertical {
        plot.width / lanes.max(1) as f64
    } else {
        plot.height / lanes.max(1) as f64
    };
    let axis_key = SeriesKey::Column(binding.start);
    add_standard_text(object, context, output)?;
    if element_enabled(object, "axis", true) {
        let axis_length = if vertical { plot.height } else { plot.width };
        let max_axis_labels = (axis_length / 96.0).floor().max(2.0) as usize;
        let tick_label_stride = tick_count.div_ceil(max_axis_labels).max(1);
        let (axis_start, axis_end) = if vertical {
            (
                [plot.x + plot.width / 2.0, plot.y + plot.height],
                [plot.x + plot.width / 2.0, plot.y],
            )
        } else {
            (
                [plot.x, plot.y + plot.height / 2.0],
                [plot.x + plot.width, plot.y + plot.height / 2.0],
            )
        };
        output.mark(SmartMark::Axis {
            start: axis_start,
            end: axis_end,
            minimum,
            maximum,
            ticks: tick_count,
            horizontal: !vertical,
        })?;
        for tick in 0..tick_count {
            output.evaluate()?;
            if tick % tick_label_stride != 0 && tick + 1 != tick_count {
                continue;
            }
            let value = if tick_count <= 1 {
                minimum
            } else {
                minimum + (maximum - minimum) * tick as f64 / (tick_count - 1) as f64
            };
            let label = if time_scale == "sequence" && !sequence_values.is_empty() {
                let index = value.round() as usize;
                let row = events.iter().find(|event| {
                    event.start.is_some_and(|start| {
                        sequence_values
                            .get(index)
                            .is_some_and(|value| *value == start)
                    })
                });
                row.map(|event| {
                    event
                        .start
                        .map_or_else(String::new, |start| format_timeline_axis(start, start_kind))
                })
                .unwrap_or_default()
            } else {
                format_timeline_axis(value, start_kind)
            };
            let coordinate = map_value(
                value,
                minimum,
                maximum,
                if vertical { plot.y } else { plot.x },
                if vertical { plot.height } else { plot.width },
                vertical,
            );
            let bounds = if vertical {
                SceneRect {
                    x: plot.x + plot.width / 2.0 + 8.0,
                    y: coordinate - 9.0,
                    width: 86.0,
                    height: 18.0,
                }
            } else {
                SceneRect {
                    x: coordinate - 42.0,
                    y: plot.y + plot.height + 4.0,
                    width: 84.0,
                    height: 18.0,
                }
            };
            output.text(&label, bounds, SmartTextRole::Category)?;
        }
    }
    if layout == "lanes" && element_enabled(object, "legend", true) {
        for (index, name) in lane_names.iter().enumerate() {
            let lane_color = color(context, index);
            let bounds = if vertical {
                SceneRect {
                    x: plot.x + index as f64 * lane_band,
                    y: plot.y + plot.height + 8.0,
                    width: lane_band.max(1.0),
                    height: 18.0,
                }
            } else {
                SceneRect {
                    x: context.rect.x,
                    y: plot.y + index as f64 * lane_band,
                    width: 60.0,
                    height: lane_band.max(1.0),
                }
            };
            output.mark(SmartMark::Legend {
                bounds,
                series: SeriesKey::Column(binding.lane.unwrap_or(binding.start)),
                color: lane_color,
            })?;
            output.text(name, bounds, SmartTextRole::Legend)?;
        }
    }

    let sequence_position = |event: &TimelineEvent| -> Option<f64> {
        let start = event.start?;
        sequence_values
            .iter()
            .position(|value| *value == start)
            .map(|index| index as f64)
    };
    let mut placements = Vec::new();
    for (index, event) in events.iter().enumerate() {
        let Some(start) = event.start else {
            continue;
        };
        if outside_events.contains(&event.row) {
            continue;
        }
        let value = if time_scale == "sequence" {
            sequence_position(event).unwrap_or_default()
        } else {
            start
        };
        let coordinate = map_value(
            value,
            minimum,
            maximum,
            if vertical { plot.y } else { plot.x },
            if vertical { plot.height } else { plot.width },
            vertical,
        );
        let lane_center = if vertical {
            plot.x + (event.lane as f64 + 0.5) * lane_band
        } else {
            plot.y + (event.lane as f64 + 0.5) * lane_band
        };
        let baseline = if layout == "lanes" {
            lane_center
        } else if vertical {
            plot.x + plot.width / 2.0
        } else {
            plot.y + plot.height / 2.0
        };
        let side = (layout == "alternating" || layout == "lanes") && index % 2 == 1;
        let center = if vertical {
            [baseline, coordinate]
        } else {
            [coordinate, baseline]
        };
        placements.push(TimelinePlacement {
            event: index,
            lane: event.lane,
            side,
            coordinate,
            baseline,
            center,
        });
    }
    let mut label_order = (0..placements.len()).collect::<Vec<_>>();
    label_order.sort_by(|first, second| {
        let first = placements[*first];
        let second = placements[*second];
        first
            .lane
            .cmp(&second.lane)
            .then_with(|| first.side.cmp(&second.side))
            .then_with(|| first.coordinate.total_cmp(&second.coordinate))
    });
    let mut tier_ends = vec![[f64::NEG_INFINITY; 4]; lanes * 2];
    let mut overflow: std::collections::BTreeMap<(usize, bool, i64), Vec<usize>> =
        std::collections::BTreeMap::new();
    let labels_enabled = element_enabled(object, "labels", true);
    let mut collision_iterations = 0usize;
    for placement_index in label_order {
        if !labels_enabled {
            break;
        }
        let placement = &placements[placement_index];
        output.evaluate()?;
        let event = &events[placement.event];
        let group = placement.lane * 2 + usize::from(placement.side);
        let label_extent = if vertical { 32.0 } else { 48.0 };
        collision_iterations = collision_iterations.saturating_add(4);
        if collision_iterations > output.budget.label_collision_iterations {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        let tier = tier_ends[group]
            .iter()
            .position(|end| placement.coordinate - label_extent >= *end);
        if let Some(tier) = tier {
            tier_ends[group][tier] = placement.coordinate + label_extent;
            let bounds = if vertical {
                SceneRect {
                    x: placement.baseline
                        + if placement.side {
                            100.0 + tier as f64 * 24.0
                        } else {
                            -220.0 - tier as f64 * 24.0
                        },
                    y: placement.coordinate - 9.0,
                    width: 120.0,
                    height: 18.0,
                }
            } else {
                SceneRect {
                    x: placement.coordinate - 48.0,
                    y: placement.baseline
                        + if placement.side {
                            30.0 + tier as f64 * 22.0
                        } else {
                            -50.0 - tier as f64 * 22.0
                        },
                    width: 96.0,
                    height: 18.0,
                }
            };
            output.text(&event.label, bounds, SmartTextRole::DataLabel)?;
        } else {
            let bucket = (placement.coordinate / 48.0).floor() as i64;
            overflow
                .entry((placement.lane, placement.side, bucket))
                .or_default()
                .push(placement.event);
        }
    }

    for placement in &placements {
        let event = &events[placement.event];
        let lane_color = color(context, event.lane);
        let start = event.start.unwrap_or_default();
        let end_coordinate = event.end.map(|end| {
            if time_scale == "sequence" {
                sequence_values
                    .iter()
                    .position(|value| *value == end)
                    .map(|index| index as f64)
                    .unwrap_or(placement.coordinate)
            } else {
                map_value(
                    end,
                    minimum,
                    maximum,
                    if vertical { plot.y } else { plot.x },
                    if vertical { plot.height } else { plot.width },
                    vertical,
                )
            }
        });
        let positive_span = event.end.is_some();
        if time_scale == "proportional" && positive_span && event.marker == "bar" {
            let end_coordinate = end_coordinate.unwrap_or(placement.coordinate);
            let bounds = if vertical {
                SceneRect {
                    x: placement.center[0] - 4.0,
                    y: placement.coordinate.min(end_coordinate),
                    width: 8.0,
                    height: (placement.coordinate - end_coordinate).abs().max(2.0),
                }
            } else {
                SceneRect {
                    x: placement.coordinate.min(end_coordinate),
                    y: placement.center[1] - 4.0,
                    width: (placement.coordinate - end_coordinate).abs().max(2.0),
                    height: 8.0,
                }
            };
            output.mark(SmartMark::Rect {
                bounds,
                fill: lane_color,
                series: axis_key,
                row: Some(event.row),
                value: start,
            })?;
        } else if time_scale == "sequence" && positive_span {
            let end = placement.center;
            let direction = if vertical { [0.0, 7.0] } else { [7.0, 0.0] };
            output.mark(SmartMark::Path {
                points: vec![
                    [end[0] - direction[0], end[1] - direction[1]],
                    [end[0], end[1]],
                    [end[0] + direction[0], end[1] + direction[1]],
                ],
                closed: false,
                fill: None,
                stroke: lane_color,
                series: axis_key,
            })?;
        } else {
            emit_timeline_marker(
                output,
                event,
                placement.center,
                lane_color,
                axis_key,
                start,
                vertical,
            )?;
        }
        if event.error.is_some() {
            let [x, y] = placement.center;
            output.mark(SmartMark::Path {
                points: vec![
                    [x - 5.0, y - 5.0],
                    [x + 5.0, y + 5.0],
                    [x, y],
                    [x + 5.0, y - 5.0],
                    [x - 5.0, y + 5.0],
                ],
                closed: false,
                fill: None,
                stroke: Color::rgb(190, 35, 35),
                series: axis_key,
            })?;
        }
        let mut tooltip = format!(
            "{} · {}",
            event.title,
            timeline_cell_label(
                &table
                    .rows
                    .iter()
                    .find(|row| row.id == event.row)
                    .ok_or_else(|| {
                        BuildFailure::diagnostic(SmartViewDiagnosticCode::UnsupportedSchema)
                    })?
                    .cells[start_index],
                start_kind,
            )
        );
        if let Some(error) = event.error {
            tooltip.push_str(&format!(" · {error}"));
        }
        if !event.description.is_empty() {
            tooltip.push_str(" · ");
            tooltip.push_str(&event.description);
        }
        if time_scale == "sequence" && positive_span {
            tooltip.push_str(" · spacing not proportional to time");
        }
        output.hit(SmartHitRegion {
            bounds: SceneRect {
                x: placement.center[0] - 9.0,
                y: placement.center[1] - 9.0,
                width: 18.0,
                height: 18.0,
            },
            row: Some(event.row),
            column: Some(binding.start),
            series: None,
            tooltip,
            link: event.link.clone(),
            edit_bounds: None,
        })?;
    }
    for ((lane, side, bucket), event_indices) in overflow {
        let event_count = event_indices.len();
        let coordinate = (bucket as f64 + 0.5) * 48.0;
        let lane_center = if vertical {
            plot.x + (lane as f64 + 0.5) * lane_band
        } else {
            plot.y + (lane as f64 + 0.5) * lane_band
        };
        let label_bounds = if vertical {
            SceneRect {
                x: lane_center + if side { 100.0 } else { -46.0 },
                y: coordinate - 9.0,
                width: 40.0,
                height: 18.0,
            }
        } else {
            SceneRect {
                x: coordinate - 20.0,
                y: lane_center + if side { 30.0 } else { -46.0 },
                width: 40.0,
                height: 18.0,
            }
        };
        output.text(
            &format!("+{event_count}"),
            label_bounds,
            SmartTextRole::DataLabel,
        )?;
        output.diagnostics.add(
            SmartViewDiagnosticCode::EventsClustered,
            event_indices.first().map(|index| events[*index].row),
            None,
        );
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::LabelOverflow, None, None);
        let tooltip = event_indices
            .iter()
            .map(|index| {
                let event = &events[*index];
                if event.description.is_empty() {
                    format!("{}: {}", event.event_id, event.title)
                } else {
                    format!(
                        "{}: {} — {}",
                        event.event_id, event.title, event.description
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("; ");
        output.hit(SmartHitRegion {
            bounds: label_bounds,
            row: None,
            column: None,
            series: None,
            tooltip: format!("{event_count} additional events: {tooltip}"),
            link: None,
            edit_bounds: None,
        })?;
    }

    if !outside_events.is_empty() {
        let hidden = events
            .iter()
            .filter(|event| outside_events.contains(&event.row))
            .collect::<Vec<_>>();
        let bounds = SceneRect {
            x: context.rect.x,
            y: context.rect.y + context.rect.height - 44.0,
            width: context.rect.width,
            height: 20.0,
        };
        output.text(
            &format!("{} events outside visible range", hidden.len()),
            bounds,
            SmartTextRole::Subtitle,
        )?;
        output.hit(SmartHitRegion {
            bounds,
            row: None,
            column: Some(binding.start),
            series: None,
            tooltip: hidden
                .iter()
                .map(|event| {
                    if event.description.is_empty() {
                        format!("{}: {}", event.event_id, event.title)
                    } else {
                        format!(
                            "{}: {} — {}",
                            event.event_id, event.title, event.description
                        )
                    }
                })
                .collect::<Vec<_>>()
                .join("; "),
            link: None,
            edit_bounds: None,
        })?;
    }

    if element_enabled(object, "unplaced", true) {
        let unplaced = events
            .iter()
            .filter(|event| event.start.is_none())
            .collect::<Vec<_>>();
        if !unplaced.is_empty() {
            let bounds = SceneRect {
                x: context.rect.x,
                y: context.rect.y + context.rect.height - 22.0,
                width: context.rect.width,
                height: 20.0,
            };
            output.text(
                &format!("Unplaced events ({})", unplaced.len()),
                bounds,
                SmartTextRole::Subtitle,
            )?;
            output.hit(SmartHitRegion {
                bounds,
                row: None,
                column: Some(binding.start),
                series: None,
                tooltip: unplaced
                    .iter()
                    .map(|event| {
                        if event.description.is_empty() {
                            format!("{}: {}", event.event_id, event.title)
                        } else {
                            format!(
                                "{}: {} — {}",
                                event.event_id, event.title, event.description
                            )
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
                link: None,
                edit_bounds: None,
            })?;
        }
    }
    if object
        .options
        .get("todayMarker")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        && let Some(as_of) = context.as_of
    {
        let today = match &start_kind {
            ColumnKind::Date => f64::from(as_of.local.date.ordinal()),
            ColumnKind::DateTime {
                zone_mode: crate::data_table::DateTimeZoneMode::Floating,
            } => {
                f64::from(as_of.local.date.ordinal()) * 86_400.0
                    + f64::from(as_of.local.hour) * 3_600.0
                    + f64::from(as_of.local.minute) * 60.0
                    + f64::from(as_of.local.second)
            }
            ColumnKind::DateTime {
                zone_mode: crate::data_table::DateTimeZoneMode::Offset,
            } => as_of.utc_seconds as f64,
            _ => {
                return Err(BuildFailure::diagnostic(
                    SmartViewDiagnosticCode::InvalidDefinition,
                ));
            }
        };
        let marker_value = if time_scale == "sequence" {
            sequence_values
                .iter()
                .take_while(|value| **value <= today)
                .count() as f64
        } else {
            today
        };
        if marker_value >= minimum && marker_value <= maximum {
            let coordinate = map_value(
                marker_value,
                minimum,
                maximum,
                if vertical { plot.y } else { plot.x },
                if vertical { plot.height } else { plot.width },
                vertical,
            );
            let points = if vertical {
                vec![[plot.x, coordinate], [plot.x + plot.width, coordinate]]
            } else {
                vec![[coordinate, plot.y], [coordinate, plot.y + plot.height]]
            };
            output.mark(SmartMark::Path {
                points,
                closed: false,
                fill: None,
                stroke: Color::rgb(190, 35, 35),
                series: axis_key,
            })?;
            let bounds = if vertical {
                SceneRect {
                    x: plot.x + plot.width / 2.0 + 8.0,
                    y: coordinate - 9.0,
                    width: 72.0,
                    height: 18.0,
                }
            } else {
                SceneRect {
                    x: coordinate - 36.0,
                    y: plot.y + plot.height / 2.0 - 20.0,
                    width: 72.0,
                    height: 18.0,
                }
            };
            output.text("Today", bounds, SmartTextRole::Category)?;
        }
    }

    let mut accessible = Vec::new();
    for event in &events {
        let detail = if event.description.is_empty() {
            format!("{}: {}", event.event_id, event.title)
        } else {
            format!(
                "{}: {} — {}",
                event.event_id, event.title, event.description
            )
        };
        output.text_bytes = output.text_bytes.saturating_add(detail.len());
        if output.text_bytes > output.budget.text_bytes {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::RenderBudgetExceeded,
            ));
        }
        accessible.push(detail);
    }
    let mut details = format!("events: {}", accessible.join("; "));
    if time_scale == "sequence" {
        details.push_str("; spacing not proportional to time");
    }
    output.accessible_details = Some(details);
    Ok(())
}

fn emit_timeline_marker(
    output: &mut OutputBuilder<'_>,
    event: &TimelineEvent,
    center: [f64; 2],
    fill: Color,
    series: SeriesKey,
    value: f64,
    vertical: bool,
) -> Result<(), BuildFailure> {
    let [x, y] = center;
    match event.marker.as_str() {
        "diamond" => output.mark(SmartMark::Path {
            points: vec![[x, y - 6.0], [x + 6.0, y], [x, y + 6.0], [x - 6.0, y]],
            closed: true,
            fill: Some(fill),
            stroke: fill,
            series,
        }),
        "flag" => output.mark(SmartMark::Path {
            points: vec![[x, y + 7.0], [x, y - 7.0], [x + 10.0, y - 4.0], [x, y]],
            closed: false,
            fill: None,
            stroke: fill,
            series,
        }),
        "callout" => output.mark(SmartMark::Path {
            points: vec![
                [x - 7.0, y - 5.0],
                [x + 7.0, y - 5.0],
                [x + 7.0, y + 3.0],
                [x + 2.0, y + 3.0],
                [x, y + 8.0],
                [x - 2.0, y + 3.0],
                [x - 7.0, y + 3.0],
            ],
            closed: true,
            fill: Some(fill),
            stroke: fill,
            series,
        }),
        "bar" => output.mark(SmartMark::Rect {
            bounds: SceneRect {
                x: if vertical { x - 4.0 } else { x - 5.0 },
                y: if vertical { y - 5.0 } else { y - 4.0 },
                width: if vertical { 8.0 } else { 10.0 },
                height: if vertical { 10.0 } else { 8.0 },
            },
            fill,
            series,
            row: Some(event.row),
            value,
        }),
        _ => output.mark(SmartMark::Point {
            center,
            radius: 5.0,
            fill,
            series,
            row: Some(event.row),
            value,
        }),
    }
}

fn tick_unit_seconds(unit: &str) -> f64 {
    match unit {
        "hour" => 3_600.0,
        "day" => 86_400.0,
        "week" => 604_800.0,
        "month" => 2_629_746.0,
        "quarter" => 7_889_238.0,
        "year" => 31_556_952.0,
        "decade" => 315_569_520.0,
        _ => 86_400.0,
    }
}

fn timeline_cell_label(cell: &Cell, kind: ColumnKind) -> String {
    match (cell, kind) {
        (Cell::Date(date), ColumnKind::Date) => date.to_string(),
        (Cell::DateTime(value), ColumnKind::DateTime { zone_mode }) => {
            let mut label = format!(
                "{} {:02}:{:02}:{:02}",
                value.date, value.hour, value.minute, value.second
            );
            if zone_mode == crate::data_table::DateTimeZoneMode::Offset {
                let offset = value.offset_minutes.unwrap_or_default();
                if value.unknown_offset {
                    label.push_str("-00:00");
                } else if offset == 0 {
                    label.push('Z');
                } else {
                    label.push_str(&format!(
                        "{}{:02}:{:02}",
                        if offset < 0 { '-' } else { '+' },
                        offset.unsigned_abs() / 60,
                        offset.unsigned_abs() % 60
                    ));
                }
            }
            label
        }
        _ => String::new(),
    }
}

fn format_timeline_axis(value: f64, kind: ColumnKind) -> String {
    if !value.is_finite() || value < 0.0 {
        return String::new();
    }
    let (day, seconds) = if matches!(kind, ColumnKind::Date) {
        (value.floor() as i32, 0)
    } else {
        let total_seconds = value.floor() as i64;
        (
            (total_seconds / 86_400) as i32,
            total_seconds.rem_euclid(86_400),
        )
    };
    let Ok(date) = LocalDate::MIN.checked_add_days(day) else {
        return String::new();
    };
    if matches!(kind, ColumnKind::Date) {
        date.to_string()
    } else if matches!(
        kind,
        ColumnKind::DateTime {
            zone_mode: crate::data_table::DateTimeZoneMode::Offset
        }
    ) {
        format!(
            "{} {:02}:{:02}Z",
            date,
            seconds / 3_600,
            (seconds % 3_600) / 60
        )
    } else {
        format!(
            "{} {:02}:{:02}",
            date,
            seconds / 3_600,
            (seconds % 3_600) / 60
        )
    }
}

fn build_cartesian(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let data = chart_data(table, object, &context.locale, output)?;
    if data.series.is_empty() {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnboundRole,
        ));
    }
    add_standard_text(object, context, output)?;
    let stacked = option_string(object, "stacking", "none");
    if !matches!(stacked, "none" | "stacked" | "percent") {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnsupportedMark,
        ));
    }
    if !matches!(data_label_mode(object), "off" | "value" | "category") {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::InvalidDefinition,
        ));
    }
    if stacked != "none" && !definition.requires.iter().any(|cap| cap == "stack.signed") {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnsupportedViewCapability,
        ));
    }
    let bar = definition.mark == SmartMarkFamily::Bar;
    let plot = plot_bounds(context.rect);
    let category_count = data.categories.len();
    let mut bottoms = vec![vec![0.0; category_count]; data.series.len()];
    let mut tops = vec![vec![0.0; category_count]; data.series.len()];
    let mut percent_zero_total = vec![false; category_count];
    let mut minimum = 0.0_f64;
    let mut maximum = 0.0_f64;
    for category in 0..category_count {
        let mut positive = 0.0;
        let mut negative = 0.0;
        let denominator = if stacked == "percent" {
            let mut sum = 0.0;
            for series in &data.series {
                output.evaluate()?;
                if let Some(value) = series.values[category] {
                    sum += value.abs();
                    if !sum.is_finite() {
                        return Err(BuildFailure::diagnostic(
                            SmartViewDiagnosticCode::ValueOverflow,
                        ));
                    }
                    if value < 0.0 {
                        output.diagnostics.add(
                            SmartViewDiagnosticCode::PercentStackNegative,
                            data.category_rows[category],
                            series.column,
                        );
                    }
                }
            }
            if sum == 0.0 {
                percent_zero_total[category] = true;
                output.diagnostics.add(
                    SmartViewDiagnosticCode::ZeroTotal,
                    data.category_rows[category],
                    None,
                );
            }
            sum
        } else {
            1.0
        };
        for (series_index, series) in data.series.iter().enumerate() {
            output.evaluate()?;
            let value = series.values[category].unwrap_or(0.0);
            let value = if stacked == "percent" && denominator > 0.0 {
                value / denominator
            } else {
                value
            };
            if stacked == "none" {
                bottoms[series_index][category] = 0.0;
                tops[series_index][category] = value;
            } else if value >= 0.0 {
                bottoms[series_index][category] = positive;
                positive += value;
                if !positive.is_finite() {
                    return Err(BuildFailure::diagnostic(
                        SmartViewDiagnosticCode::ValueOverflow,
                    ));
                }
                tops[series_index][category] = positive;
            } else {
                bottoms[series_index][category] = negative;
                negative += value;
                if !negative.is_finite() {
                    return Err(BuildFailure::diagnostic(
                        SmartViewDiagnosticCode::ValueOverflow,
                    ));
                }
                tops[series_index][category] = negative;
            }
            minimum = minimum
                .min(bottoms[series_index][category])
                .min(tops[series_index][category]);
            maximum = maximum
                .max(bottoms[series_index][category])
                .max(tops[series_index][category]);
        }
    }
    let min = option_number(object, "valueMin").unwrap_or(minimum);
    let max = option_number(object, "valueMax").unwrap_or(maximum);
    let (min, max) = padded_domain(min, max)?;
    for (series_index, series) in data.series.iter().enumerate() {
        for category in 0..category_count {
            if [
                bottoms[series_index][category],
                tops[series_index][category],
            ]
            .into_iter()
            .any(|value| value < min || value > max)
            {
                output.diagnostics.add(
                    SmartViewDiagnosticCode::PointsClipped,
                    data.category_rows[category],
                    series.column,
                );
            }
        }
    }
    let ticks = option_number(object, "tickCount")
        .map(|value| value.max(2.0) as usize)
        .unwrap_or(5);
    if ticks > output.budget.ticks_per_axis {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::RenderBudgetExceeded,
        ));
    }
    output.mark(SmartMark::Axis {
        start: if bar {
            [plot.x, plot.y]
        } else {
            [plot.x, plot.y + plot.height]
        },
        end: if bar {
            [plot.x, plot.y + plot.height]
        } else {
            [plot.x + plot.width, plot.y + plot.height]
        },
        minimum: 0.0,
        maximum: category_count as f64,
        ticks: category_count.min(output.budget.ticks_per_axis),
        horizontal: !bar,
    })?;
    output.mark(SmartMark::Axis {
        start: if bar {
            [plot.x, plot.y + plot.height]
        } else {
            [plot.x, plot.y]
        },
        end: if bar {
            [plot.x + plot.width, plot.y + plot.height]
        } else {
            [plot.x, plot.y + plot.height]
        },
        minimum: min,
        maximum: max,
        ticks,
        horizontal: bar,
    })?;
    if element_enabled(object, "categoryAxis", true) {
        for (index, label) in data.categories.iter().enumerate() {
            let position = if bar {
                plot.y + category_step(plot.height, category_count) * (index as f64 + 0.5)
            } else {
                category_center(plot, index, category_count)
            };
            let bounds = if bar {
                SceneRect {
                    x: context.rect.x,
                    y: position - category_step(plot.height, category_count) * 0.35,
                    width: plot.x - context.rect.x,
                    height: category_step(plot.height, category_count) * 0.7,
                }
            } else {
                SceneRect {
                    x: position - category_step(plot.width, category_count) * 0.48,
                    y: plot.y + plot.height,
                    width: category_step(plot.width, category_count) * 0.96,
                    height: context.rect.y + context.rect.height - (plot.y + plot.height),
                }
            };
            output.text(label, bounds, SmartTextRole::Category)?;
        }
    }
    match definition.mark {
        SmartMarkFamily::Column | SmartMarkFamily::Bar => {
            emit_bars(
                object,
                context,
                output,
                &data,
                plot,
                category_count,
                &bottoms,
                &tops,
                min,
                max,
                stacked != "none",
                bar,
                stacked == "percent",
                &percent_zero_total,
                data_label_mode(object),
            )?;
        }
        SmartMarkFamily::Line | SmartMarkFamily::Area => {
            emit_lines_or_areas(
                definition.mark,
                object,
                context,
                output,
                &data,
                plot,
                category_count,
                &bottoms,
                &tops,
                min,
                max,
                stacked == "percent",
                &percent_zero_total,
                data_label_mode(object),
            )?;
        }
        _ => {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::UnsupportedMark,
            ));
        }
    }
    emit_legend(object, context, output, &data.series)?;
    Ok(())
}

#[derive(Clone, Copy)]
struct PlotBounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn plot_bounds(rect: SceneRect) -> PlotBounds {
    let left = (rect.width * 0.11).clamp(24.0, 64.0);
    let right = (rect.width * 0.04).clamp(8.0, 24.0);
    let top = (rect.height * 0.12).clamp(24.0, 48.0);
    let bottom = (rect.height * 0.14).clamp(28.0, 52.0);
    PlotBounds {
        x: rect.x + left,
        y: rect.y + top,
        width: (rect.width - left - right).max(1.0),
        height: (rect.height - top - bottom).max(1.0),
    }
}

fn category_step(length: f64, count: usize) -> f64 {
    length / count.max(1) as f64
}

fn category_center(plot: PlotBounds, index: usize, count: usize) -> f64 {
    if count == 0 {
        plot.x + plot.width / 2.0
    } else {
        plot.x + category_step(plot.width, count) * (index as f64 + 0.5)
    }
}

fn padded_domain(min: f64, max: f64) -> Result<(f64, f64), BuildFailure> {
    if !min.is_finite() || !max.is_finite() || min > max {
        return Err(BuildFailure::diagnostic(if min > max {
            SmartViewDiagnosticCode::LimitExceeded
        } else {
            SmartViewDiagnosticCode::ValueOverflow
        }));
    }
    if min == max {
        let pad = if min == 0.0 { 1.0 } else { min.abs() * 0.05 };
        let padded = (min - pad, max + pad);
        if padded.0.is_finite() && padded.1.is_finite() {
            Ok(padded)
        } else {
            Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
            ))
        }
    } else {
        if (max - min).is_finite() {
            Ok((min, max))
        } else {
            Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
            ))
        }
    }
}

fn map_value(value: f64, min: f64, max: f64, start: f64, length: f64, inverted: bool) -> f64 {
    let ratio = ((value - min) / (max - min)).clamp(0.0, 1.0);
    start + if inverted { 1.0 - ratio } else { ratio } * length
}

#[allow(clippy::too_many_arguments)]
fn emit_bars(
    object: &SmartObjectRef,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
    data: &PlotData,
    plot: PlotBounds,
    category_count: usize,
    bottoms: &[Vec<f64>],
    tops: &[Vec<f64>],
    min: f64,
    max: f64,
    stacked: bool,
    bar: bool,
    percent: bool,
    percent_zero_total: &[bool],
    labels: &str,
) -> Result<(), BuildFailure> {
    let category_length = if bar { plot.height } else { plot.width };
    let band = category_step(category_length, category_count);
    let sub_band = if stacked {
        band * 0.68
    } else {
        band * 0.78 / data.series.len().max(1) as f64
    };
    for (series_index, series) in data.series.iter().enumerate() {
        for category in 0..category_count {
            output.evaluate()?;
            output.point()?;
            let original = series.values[category];
            if percent && (percent_zero_total[category] || original == Some(0.0)) {
                continue;
            }
            if original.is_none() && option_string(object, "emptyCells", "gap") != "zero" {
                continue;
            }
            let value = tops[series_index][category] - bottoms[series_index][category];
            let mapped_start = map_value(
                bottoms[series_index][category],
                min,
                max,
                if bar { plot.x } else { plot.y + plot.height },
                if bar { plot.width } else { -plot.height },
                false,
            );
            let mapped_end = map_value(
                tops[series_index][category],
                min,
                max,
                if bar { plot.x } else { plot.y + plot.height },
                if bar { plot.width } else { -plot.height },
                false,
            );
            let offset = if stacked {
                0.0
            } else {
                (series_index as f64 - (data.series.len() - 1) as f64 / 2.0) * sub_band
            };
            let position = if bar {
                plot.y + band * (category as f64 + 0.5) + offset
            } else {
                plot.x + band * (category as f64 + 0.5) + offset
            };
            let bounds = if bar {
                SceneRect {
                    x: mapped_start.min(mapped_end),
                    y: position - sub_band * 0.42,
                    width: (mapped_end - mapped_start).abs().max(0.5),
                    height: sub_band * 0.84,
                }
            } else {
                SceneRect {
                    x: position - sub_band * 0.42,
                    y: mapped_start.min(mapped_end),
                    width: sub_band * 0.84,
                    height: (mapped_end - mapped_start).abs().max(0.5),
                }
            };
            if bounds.width.is_finite() && bounds.height.is_finite() && value.is_finite() {
                let row = data.category_rows[category];
                output.mark(SmartMark::Rect {
                    bounds,
                    fill: color(context, series_index),
                    series: series.key,
                    row,
                    value,
                })?;
                let tooltip = format!(
                    "{} · {}: {}",
                    series.name,
                    data.categories[category],
                    format_number(original.unwrap_or(0.0), &context.locale)
                );
                output.hit(SmartHitRegion {
                    bounds,
                    row,
                    column: data.category_columns[category],
                    series: Some(series.key),
                    tooltip,
                    link: None,
                    edit_bounds: None,
                })?;
                let label = match labels {
                    "value" => Some(format_number(original.unwrap_or(0.0), &context.locale)),
                    "category" => Some(data.categories[category].clone()),
                    _ => None,
                };
                if let Some(label) = label {
                    output.text(
                        &label,
                        SceneRect {
                            x: bounds.x + bounds.width / 2.0 - 32.0,
                            y: bounds.y + bounds.height / 2.0 - 8.0,
                            width: 64.0,
                            height: 16.0,
                        },
                        SmartTextRole::DataLabel,
                    )?;
                }
            } else {
                return Err(BuildFailure::diagnostic(
                    SmartViewDiagnosticCode::ValueOverflow,
                ));
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_lines_or_areas(
    mark: SmartMarkFamily,
    object: &SmartObjectRef,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
    data: &PlotData,
    plot: PlotBounds,
    category_count: usize,
    bottoms: &[Vec<f64>],
    tops: &[Vec<f64>],
    min: f64,
    max: f64,
    percent: bool,
    percent_zero_total: &[bool],
    labels: &str,
) -> Result<(), BuildFailure> {
    let markers = object
        .options
        .get("markers")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(mark == SmartMarkFamily::Line);
    for (series_index, series) in data.series.iter().enumerate() {
        let mut segment: Vec<([f64; 2], f64)> = Vec::new();
        for category in 0..category_count {
            output.evaluate()?;
            output.point()?;
            let value = series.values[category];
            let empty_cells = option_string(object, "emptyCells", "gap");
            if value.is_none() && empty_cells == "connect" {
                continue;
            }
            if (value.is_none() && empty_cells != "zero")
                || (percent && (percent_zero_total[category] || value == Some(0.0)))
            {
                emit_line_or_area_segment(
                    mark,
                    output,
                    series.key,
                    &segment,
                    color(context, series_index),
                )?;
                segment.clear();
                continue;
            }
            let x = category_center(plot, category, category_count);
            let top = tops[series_index][category];
            let bottom = bottoms[series_index][category];
            let y = map_value(top, min, max, plot.y + plot.height, -plot.height, false);
            let point = [x, y];
            let baseline = map_value(bottom, min, max, plot.y + plot.height, -plot.height, false);
            segment.push((point, baseline));
            if markers {
                let value = value.unwrap_or(0.0);
                output.mark(SmartMark::Point {
                    center: point,
                    radius: 3.5,
                    fill: color(context, series_index),
                    series: series.key,
                    row: data.category_rows[category],
                    value,
                })?;
                output.hit(SmartHitRegion {
                    bounds: SceneRect {
                        x: x - 5.0,
                        y: y - 5.0,
                        width: 10.0,
                        height: 10.0,
                    },
                    row: data.category_rows[category],
                    column: data.category_columns[category],
                    series: Some(series.key),
                    tooltip: format!(
                        "{} · {}: {}",
                        series.name,
                        data.categories[category],
                        format_number(value, &context.locale)
                    ),
                    link: None,
                    edit_bounds: None,
                })?;
                let label = match labels {
                    "value" => Some(format_number(value, &context.locale)),
                    "category" => Some(data.categories[category].clone()),
                    _ => None,
                };
                if let Some(label) = label {
                    output.text(
                        &label,
                        SceneRect {
                            x: x + 5.0,
                            y: y - 10.0,
                            width: 80.0,
                            height: 18.0,
                        },
                        SmartTextRole::DataLabel,
                    )?;
                }
            }
        }
        emit_line_or_area_segment(
            mark,
            output,
            series.key,
            &segment,
            color(context, series_index),
        )?;
    }
    Ok(())
}

fn emit_line_or_area_segment(
    mark: SmartMarkFamily,
    output: &mut OutputBuilder<'_>,
    series: SeriesKey,
    segment: &[([f64; 2], f64)],
    fill: Color,
) -> Result<(), BuildFailure> {
    if segment.is_empty() {
        return Ok(());
    }
    if mark == SmartMarkFamily::Area {
        let mut points = segment.iter().map(|(point, _)| *point).collect::<Vec<_>>();
        points.extend(
            segment
                .iter()
                .rev()
                .map(|(point, baseline)| [point[0], *baseline]),
        );
        output.mark(SmartMark::Path {
            points,
            closed: true,
            fill: Some(fill),
            stroke: fill,
            series,
        })?;
    } else if segment.len() > 1 {
        output.mark(SmartMark::Path {
            points: segment.iter().map(|(point, _)| *point).collect(),
            closed: false,
            fill: None,
            stroke: fill,
            series,
        })?;
    }
    Ok(())
}

fn emit_legend(
    object: &SmartObjectRef,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
    series: &[PlotSeries],
) -> Result<(), BuildFailure> {
    if !element_enabled(object, "legend", series.len() > 1) {
        return Ok(());
    }
    let line_height = 18.0;
    for (index, item) in series.iter().enumerate() {
        let bounds = SceneRect {
            x: context.rect.x + context.rect.width - 132.0,
            y: context.rect.y + 28.0 + index as f64 * line_height,
            width: 128.0,
            height: line_height,
        };
        output.mark(SmartMark::Legend {
            bounds,
            series: item.key,
            color: color(context, index),
        })?;
        output.text(&item.name, bounds, SmartTextRole::Legend)?;
    }
    Ok(())
}

fn build_part_to_whole(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let data = chart_data(table, object, &context.locale, output)?;
    if data.series.is_empty() {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnboundRole,
        ));
    }
    add_standard_text(object, context, output)?;
    let doughnut = definition.mark == SmartMarkFamily::Doughnut;
    if !doughnut && data.series.len() != 1 {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    if doughnut && data.series.len() > 8 {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    if !matches!(
        data_label_mode(object),
        "off" | "value" | "category" | "percent"
    ) {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::InvalidDefinition,
        ));
    }
    let slice_count = data.categories.len();
    if slice_count > 64 {
        output
            .diagnostics
            .add(SmartViewDiagnosticCode::TooManySlices, None, None);
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    let center = [
        context.rect.x + context.rect.width / 2.0,
        context.rect.y + context.rect.height / 2.0,
    ];
    let radius = context.rect.width.min(context.rect.height) * 0.36;
    let ring_width = radius / data.series.len().max(1) as f64;
    for (ring, series) in data.series.iter().enumerate() {
        let mut total = 0.0;
        for value in &series.values {
            output.evaluate()?;
            if let Some(value) = value.filter(|value| *value > 0.0) {
                total += value;
                if !total.is_finite() {
                    return Err(BuildFailure::diagnostic(
                        SmartViewDiagnosticCode::ValueOverflow,
                    ));
                }
            }
        }
        for (index, value) in series.values.iter().enumerate() {
            output.evaluate()?;
            if value.is_some_and(|value| value < 0.0) {
                output.diagnostics.add(
                    SmartViewDiagnosticCode::NegativeInPartToWhole,
                    data.category_rows[index],
                    series.column,
                );
            }
        }
        if total == 0.0 {
            output
                .diagnostics
                .add(SmartViewDiagnosticCode::ZeroTotal, None, series.column);
            return Err(BuildFailure::diagnostic(SmartViewDiagnosticCode::ZeroTotal));
        }
        let mut angle = -std::f64::consts::FRAC_PI_2;
        for (index, value) in series.values.iter().enumerate() {
            output.evaluate()?;
            output.point()?;
            let Some(value) = value else { continue };
            if *value < 0.0 {
                continue;
            }
            if *value == 0.0 {
                continue;
            }
            let next = angle + (*value / total) * std::f64::consts::TAU;
            let outer = if doughnut {
                radius - ring as f64 * ring_width
            } else {
                radius
            };
            let inner = if doughnut {
                (outer - ring_width * 0.78).max(0.0)
            } else {
                0.0
            };
            let slice_color = color(context, index + ring * 3);
            output.mark(SmartMark::Arc {
                center,
                inner_radius: inner,
                outer_radius: outer,
                start_radians: angle,
                end_radians: next,
                fill: slice_color,
                row: data.category_rows[index],
                series: series.key,
                value: *value,
            })?;
            let hit_size = outer * 2.0;
            output.hit(SmartHitRegion {
                bounds: SceneRect {
                    x: center[0] - outer,
                    y: center[1] - outer,
                    width: hit_size,
                    height: hit_size,
                },
                row: data.category_rows[index],
                column: data.category_columns[index],
                series: Some(series.key),
                tooltip: format!(
                    "{} · {}: {}",
                    series.name,
                    data.categories[index],
                    format_number(*value, &context.locale)
                ),
                link: None,
                edit_bounds: None,
            })?;
            let label = match data_label_mode(object) {
                "value" => Some(format_number(*value, &context.locale)),
                "category" => Some(data.categories[index].clone()),
                "percent" => {
                    let percent = *value / total * 100.0;
                    if !percent.is_finite() {
                        return Err(BuildFailure::diagnostic(
                            SmartViewDiagnosticCode::ValueOverflow,
                        ));
                    }
                    Some(format!("{}%", format_number(percent, &context.locale)))
                }
                _ => None,
            };
            if let Some(label) = label {
                let middle_angle = (angle + next) / 2.0;
                let label_radius = (inner + outer) / 2.0;
                output.text(
                    &label,
                    SceneRect {
                        x: center[0] + middle_angle.cos() * label_radius - 32.0,
                        y: center[1] + middle_angle.sin() * label_radius - 8.0,
                        width: 64.0,
                        height: 16.0,
                    },
                    SmartTextRole::DataLabel,
                )?;
            }
            angle = next;
        }
    }
    if element_enabled(object, "legend", true) {
        let line_height = 18.0;
        let series_key = data.series[0].key;
        for (index, category) in data.categories.iter().enumerate() {
            let bounds = SceneRect {
                x: context.rect.x + context.rect.width - 132.0,
                y: context.rect.y + 28.0 + index as f64 * line_height,
                width: 128.0,
                height: line_height,
            };
            output.mark(SmartMark::Legend {
                bounds,
                series: series_key,
                color: color(context, index),
            })?;
            output.text(category, bounds, SmartTextRole::Legend)?;
        }
    }
    Ok(())
}

fn build_scatter(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if object.series_orientation != SeriesOrientation::Columns {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnsupportedMark,
        ));
    }
    if !matches!(data_label_mode(object), "off" | "value") {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::InvalidDefinition,
        ));
    }
    let x_column = bound_column(table, object, "x", true, output)?.expect("required x binding");
    let y_columns = bound_value_columns(table, object, output)?;
    if y_columns.len() > output.budget.plotted_series {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    if !matches!(
        x_column.kind,
        ColumnKind::Number | ColumnKind::Date | ColumnKind::DateTime { .. }
    ) {
        return Err(BuildFailure::at(
            SmartViewDiagnosticCode::UnboundRole,
            None,
            Some(x_column.id),
        ));
    }
    if matches!(x_column.kind, ColumnKind::DateTime { .. })
        && !definition
            .requires
            .iter()
            .any(|capability| capability == "scale.civil-time")
    {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnsupportedViewCapability,
        ));
    }
    add_standard_text(object, context, output)?;
    let x_index = table
        .columns
        .iter()
        .position(|column| column.id == x_column.id)
        .expect("bound x column exists");
    let mut ys = Vec::with_capacity(y_columns.len());
    for (series_index, column) in y_columns.iter().enumerate() {
        let y_index = table
            .columns
            .iter()
            .position(|candidate| candidate.id == column.id)
            .expect("bound y column exists");
        let mut values = Vec::with_capacity(table.rows.len());
        for row in &table.rows {
            output.evaluate()?;
            let x = axis_number(&row.cells[x_index], &x_column.kind);
            let y = numeric_cell(&row.cells[y_index]);
            if x.is_none() || y.is_none() {
                output.diagnostics.add(
                    SmartViewDiagnosticCode::InvalidCell,
                    Some(row.id),
                    Some(if x.is_none() { x_column.id } else { column.id }),
                );
            }
            values.push((x, y, row.id));
        }
        ys.push((column, series_index, values));
    }
    let mut xs = Vec::new();
    let mut all_y = Vec::new();
    for (_, _, points) in &ys {
        for (x, y, _) in points {
            output.evaluate()?;
            if let (Some(x), Some(y)) = (x, y) {
                xs.push(*x);
                all_y.push(*y);
            }
        }
    }
    if xs.is_empty() {
        return Err(BuildFailure::diagnostic(SmartViewDiagnosticCode::ZeroTotal));
    }
    let (x_min, x_max) = extrema(&xs)?;
    if all_y.is_empty() {
        return Err(BuildFailure::diagnostic(SmartViewDiagnosticCode::ZeroTotal));
    }
    let (all_y_min, all_y_max) = extrema(&all_y)?;
    let (y_min, y_max) = padded_domain(all_y_min.min(0.0), all_y_max.max(0.0))?;
    let (x_min, x_max) = padded_domain(x_min, x_max)?;
    let plot = plot_bounds(context.rect);
    let tick_count = option_number(object, "tickCount")
        .map(|value| value.max(2.0) as usize)
        .unwrap_or(5);
    if tick_count > output.budget.ticks_per_axis {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::RenderBudgetExceeded,
        ));
    }
    output.mark(SmartMark::Axis {
        start: [plot.x, plot.y + plot.height],
        end: [plot.x + plot.width, plot.y + plot.height],
        minimum: x_min,
        maximum: x_max,
        ticks: tick_count,
        horizontal: true,
    })?;
    output.mark(SmartMark::Axis {
        start: [plot.x, plot.y],
        end: [plot.x, plot.y + plot.height],
        minimum: y_min,
        maximum: y_max,
        ticks: tick_count,
        horizontal: false,
    })?;
    for (column, series_index, points) in ys {
        let key = SeriesKey::Column(column.id);
        for (x, y, row) in points {
            output.evaluate()?;
            output.point()?;
            let (Some(x), Some(y)) = (x, y) else { continue };
            let center = [
                map_value(x, x_min, x_max, plot.x, plot.width, false),
                map_value(y, y_min, y_max, plot.y + plot.height, -plot.height, false),
            ];
            if !center.iter().all(|coordinate| coordinate.is_finite()) {
                return Err(BuildFailure::diagnostic(
                    SmartViewDiagnosticCode::ValueOverflow,
                ));
            }
            let fill = color(context, series_index);
            output.mark(SmartMark::Point {
                center,
                radius: 4.0,
                fill,
                series: key,
                row: Some(row),
                value: y,
            })?;
            output.hit(SmartHitRegion {
                bounds: SceneRect {
                    x: center[0] - 5.0,
                    y: center[1] - 5.0,
                    width: 10.0,
                    height: 10.0,
                },
                row: Some(row),
                column: Some(column.id),
                series: Some(key),
                tooltip: format!(
                    "{}: x={}, y={}",
                    column.name,
                    format_number(x, &context.locale),
                    format_number(y, &context.locale)
                ),
                link: None,
                edit_bounds: None,
            })?;
            if data_label_mode(object) == "value" {
                output.text(
                    &format_number(y, &context.locale),
                    SceneRect {
                        x: center[0] + 5.0,
                        y: center[1] - 10.0,
                        width: 72.0,
                        height: 18.0,
                    },
                    SmartTextRole::DataLabel,
                )?;
            }
        }
    }
    Ok(())
}

fn axis_number(cell: &Cell, kind: &ColumnKind) -> Option<f64> {
    match (cell, kind) {
        (Cell::Number(value), ColumnKind::Number) if value.is_finite() => Some(*value),
        (Cell::Date(date), ColumnKind::Date) => Some(f64::from(date.ordinal())),
        (Cell::DateTime(value), ColumnKind::DateTime { zone_mode }) => {
            let seconds = match zone_mode {
                crate::data_table::DateTimeZoneMode::Floating => {
                    i64::from(value.date.ordinal()) * 86_400
                        + i64::from(value.hour) * 3_600
                        + i64::from(value.minute) * 60
                        + i64::from(value.second)
                }
                crate::data_table::DateTimeZoneMode::Offset => value.utc_seconds()?,
            };
            Some(seconds as f64)
        }
        _ => None,
    }
}

/// Computes a high-contrast text color (near-white or near-black) against `fill`,
/// compositing translucent fills over `background` first.
pub(crate) fn contrast_text_color(fill: Color, background: Option<Color>) -> Color {
    let bg = background.unwrap_or(Color::rgb(245, 246, 248));
    let alpha = f64::from(fill.a) / 255.0;
    let r = (f64::from(fill.r) * alpha + f64::from(bg.r) * (1.0 - alpha)) / 255.0;
    let g = (f64::from(fill.g) * alpha + f64::from(bg.g) * (1.0 - alpha)) / 255.0;
    let b = (f64::from(fill.b) * alpha + f64::from(bg.b) * (1.0 - alpha)) / 255.0;
    let linear = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    if luminance > 0.40 {
        Color::rgb(24, 28, 36)
    } else {
        Color::rgb(248, 250, 252)
    }
}

fn build_diagram(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    crate::smart_diagram_layout::build_diagram_scene(table, object, definition, context, output)
}

fn extrema(values: &[f64]) -> Result<(f64, f64), BuildFailure> {
    if values.is_empty() || values.iter().any(|value| !value.is_finite()) {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::ValueOverflow,
        ));
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok((min, max))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_table::{Column, DataTableId, Row, RowId};
    use crate::smart_object::SmartViewRef;
    use std::collections::BTreeMap;

    #[test]
    fn v1_builtin_definition_hashes_remain_locked() {
        let expected = [
            (
                "chart.area",
                "53c1e352bfb02c0ae40c527d8349df2d83124418e212bf95ffccc74ecb469aa1",
            ),
            (
                "chart.bar",
                "3e6184ca76cdbf04366174cbd96be3df73e92d0a31121a42e9d861be2c836a44",
            ),
            (
                "chart.column",
                "8b3c1f7e0a166ea686423765e0d8fe4c5d9ff2d99b5678327e8135ba353fbf81",
            ),
            (
                "chart.doughnut",
                "57b2f369a06d4d4a71cadd0d88ee2138c5745de2c6205d591e609cea990ad4ec",
            ),
            (
                "chart.line",
                "e8fc82862de15147c4e60ec74c4a18c67f1c56ec4f30f260bf664c1e7c121a26",
            ),
            (
                "chart.pie",
                "20dfe9040ff4aed17f2a8c95cad64fd3fac079133a6c43c6f40ea8563056d9cc",
            ),
            (
                "chart.scatter",
                "9a864fc6f1780885ed4b57f27d419f63353d50faeac835a974817f7c17e27df1",
            ),
            (
                "timeline.horizontal",
                "7408f1beedfc3372c0040d0aef6f25001d580eede0777b437f06611824e2ffc4",
            ),
            (
                "timeline.vertical",
                "a3df5d0575e90c75e1d9332130ef596ca196ca2922b6fdbd70209d4f746f5546",
            ),
        ];
        for (id, hash) in expected {
            let def = builtin_smart_view("thinoda.smart", id).expect("v1 builtin must exist");
            assert_eq!(def.dsl_version, 1);
            assert_eq!(def.content_hash(), hash, "v1 hash drifted for {id}");
        }
    }

    #[test]
    fn all_41_builtin_smartart_diagrams_render_deterministically_with_parts_and_reverse() {
        use crate::smart_diagram::{DiagramCategory, starter_diagram_table};
        let diagrams: Vec<_> = builtin_smart_view_definitions()
            .iter()
            .filter(|def| def.mark == SmartMarkFamily::Diagram)
            .collect();
        assert_eq!(diagrams.len(), 41);

        // Every one of the 11 PowerPoint SmartArt categories must be represented.
        let categories: std::collections::BTreeSet<_> =
            diagrams.iter().filter_map(|def| def.category).collect();
        for cat in DiagramCategory::ALL {
            assert!(categories.contains(cat), "missing diagram category {cat:?}");
        }

        for def in &diagrams {
            let spec = def.diagram.as_ref().expect("diagram spec required");
            let mut next_col = 1u64;
            let mut next_row = 100u64;
            let (table, bindings) = starter_diagram_table(
                DataTableId(1),
                spec.starter_preset,
                || {
                    let id = ColumnId(next_col);
                    next_col += 1;
                    id
                },
                || {
                    let id = RowId(next_row);
                    next_row += 1;
                    id
                },
            );
            let mut object = SmartObjectRef {
                table: DataTableId(1),
                view: SmartViewRef {
                    package: def.package.clone(),
                    definition: def.id.clone(),
                    definition_hash: def.content_hash(),
                    package_resource: None,
                },
                edit_revision: 0,
                bindings,
                elements: BTreeMap::new(),
                options: BTreeMap::new(),
                series_orientation: SeriesOrientation::Columns,
            };
            let scene = interpret_smart_view(
                &table,
                &object,
                Some(def),
                &SmartViewContext::default(),
                InterpreterBudget::default(),
            );
            assert!(
                !scene.placeholder,
                "{} rendered placeholder: {:?}",
                def.id, scene.diagnostics
            );
            assert!(!scene.marks.is_empty(), "{} emitted no marks", def.id);
            assert!(
                scene
                    .hit_regions
                    .iter()
                    .any(|hit| hit.row.is_some() && hit.edit_bounds.is_some()),
                "{} emitted no editable part hit regions",
                def.id
            );
            // Determinism check.
            let second = interpret_smart_view(
                &table,
                &object,
                Some(def),
                &SmartViewContext::default(),
                InterpreterBudget::default(),
            );
            assert_eq!(scene, second, "{} is non-deterministic", def.id);

            // Reverse + colorMode options must validate and render cleanly.
            object
                .options
                .insert("reverse".into(), serde_json::json!(true));
            for mode in ["by-node", "by-level", "by-branch", "monochrome"] {
                object
                    .options
                    .insert("colorMode".into(), serde_json::json!(mode));
                let reversed = interpret_smart_view(
                    &table,
                    &object,
                    Some(def),
                    &SmartViewContext::default(),
                    InterpreterBudget::default(),
                );
                assert!(
                    !reversed.placeholder,
                    "{} failed with reverse + colorMode={mode}: {:?}",
                    def.id, reversed.diagnostics
                );
            }
        }
    }

    #[test]
    fn diagram_capacity_overflow_counts_hidden_descendants_and_budget_fails_atomically() {
        use crate::smart_diagram::{AddNodePosition, add_diagram_node, starter_diagram_table};
        let def = builtin_smart_view("thinoda.smart", "diagram.matrix.basic").unwrap();
        let mut next_col = 1u64;
        let mut next_row = 100u64;
        let mut alloc_col = || {
            let id = ColumnId(next_col);
            next_col += 1;
            id
        };
        let mut alloc_row = || {
            let id = RowId(next_row);
            next_row += 1;
            id
        };
        let (mut table, mut bindings) = starter_diagram_table(
            DataTableId(1),
            def.diagram.as_ref().unwrap().starter_preset,
            &mut alloc_col,
            &mut alloc_row,
        );
        // Add 2 more roots (5th & 6th) plus 2 children under the 5th root -> 4 hidden nodes total!
        let r5 = add_diagram_node(
            &mut table,
            &mut bindings,
            None,
            AddNodePosition::After,
            "Extra Root 5",
            &mut alloc_col,
            &mut alloc_row,
        )
        .unwrap();
        add_diagram_node(
            &mut table,
            &mut bindings,
            Some(r5),
            AddNodePosition::Child,
            "Hidden Child 5a",
            &mut alloc_col,
            &mut alloc_row,
        )
        .unwrap();
        add_diagram_node(
            &mut table,
            &mut bindings,
            Some(r5),
            AddNodePosition::Child,
            "Hidden Child 5b",
            &mut alloc_col,
            &mut alloc_row,
        )
        .unwrap();
        add_diagram_node(
            &mut table,
            &mut bindings,
            None,
            AddNodePosition::After,
            "Extra Root 6",
            &mut alloc_col,
            &mut alloc_row,
        )
        .unwrap();

        let object = SmartObjectRef {
            table: DataTableId(1),
            view: SmartViewRef {
                package: def.package.clone(),
                definition: def.id.clone(),
                definition_hash: def.content_hash(),
                package_resource: None,
            },
            edit_revision: 0,
            bindings,
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        };
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(def),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|d| d.code == SmartViewDiagnosticCode::NodesExceedLayoutCapacity)
        );
        assert!(scene.text_runs.iter().any(|run| run.text == "+4"));

        // Budget exhaustion must return an atomic placeholder with zero partial marks.
        let tiny = InterpreterBudget {
            emitted_marks: 1,
            ..InterpreterBudget::default()
        };
        let exhausted = interpret_smart_view(
            &table,
            &object,
            Some(def),
            &SmartViewContext::default(),
            tiny,
        );
        assert!(exhausted.placeholder);
        assert!(exhausted.marks.is_empty());
        assert!(
            exhausted
                .diagnostics
                .iter()
                .any(|d| d.code == SmartViewDiagnosticCode::RenderBudgetExceeded)
        );
    }

    fn sample() -> (DataTable, SmartObjectRef) {
        let mut table = DataTable::new(crate::data_table::DataTableId(1));
        table.columns = vec![
            Column::new(ColumnId(11), "category", ColumnKind::Text),
            Column::new(ColumnId(12), "north", ColumnKind::Number),
            Column::new(ColumnId(13), "south", ColumnKind::Number),
        ];
        table.rows = vec![
            Row::new(
                RowId(21),
                vec![
                    Cell::Text("A".into()),
                    Cell::Number(3.0),
                    Cell::Number(-1.0),
                ],
            ),
            Row::new(
                RowId(22),
                vec![Cell::Text("B".into()), Cell::Number(2.0), Cell::Number(4.0)],
            ),
        ];
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let object = SmartObjectRef {
            table: DataTableId(1),
            view: SmartViewRef {
                package: definition.package.clone(),
                definition: definition.id.clone(),
                definition_hash: definition.content_hash(),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: BTreeMap::from([
                ("category".into(), vec![ColumnId(11)]),
                ("values".into(), vec![ColumnId(12), ColumnId(13)]),
            ]),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        };
        (table, object)
    }

    fn timeline_sample() -> (DataTable, SmartObjectRef) {
        let mut table = DataTable::new(DataTableId(2));
        table.columns = vec![
            Column::new(ColumnId(31), "event id", ColumnKind::Text),
            Column::new(ColumnId(32), "start", ColumnKind::Date),
            Column::new(ColumnId(33), "end", ColumnKind::Date),
            Column::new(ColumnId(34), "title", ColumnKind::Text),
            Column::new(ColumnId(35), "description", ColumnKind::Text),
            Column::new(ColumnId(36), "lane", ColumnKind::Text),
            Column::new(ColumnId(37), "marker", ColumnKind::Text),
        ];
        table.rows = vec![
            Row::new(
                RowId(41),
                vec![
                    Cell::Text("span".into()),
                    Cell::Date(LocalDate::new(2025, 1, 3).unwrap()),
                    Cell::Date(LocalDate::new(2025, 1, 4).unwrap()),
                    Cell::Text("Delivery".into()),
                    Cell::Text("Ship the release".into()),
                    Cell::Text("Operations".into()),
                    Cell::Empty,
                ],
            ),
            Row::new(
                RowId(42),
                vec![
                    Cell::Text("point".into()),
                    Cell::Date(LocalDate::new(2025, 1, 1).unwrap()),
                    Cell::Empty,
                    Cell::Text("Kickoff".into()),
                    Cell::Text("Project starts".into()),
                    Cell::Text("Planning".into()),
                    Cell::Text("diamond".into()),
                ],
            ),
            Row::new(
                RowId(43),
                vec![
                    Cell::Text("unplaced".into()),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Text("Awaiting date".into()),
                    Cell::Text("Schedule this event".into()),
                    Cell::Text("Unassigned".into()),
                    Cell::Text("bad-marker".into()),
                ],
            ),
        ];
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let object = SmartObjectRef {
            table: DataTableId(2),
            view: SmartViewRef {
                package: definition.package.clone(),
                definition: definition.id.clone(),
                definition_hash: definition.content_hash(),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: BTreeMap::from([
                ("event_id".into(), vec![ColumnId(31)]),
                ("start".into(), vec![ColumnId(32)]),
                ("end".into(), vec![ColumnId(33)]),
                ("title".into(), vec![ColumnId(34)]),
                ("description".into(), vec![ColumnId(35)]),
                ("lane".into(), vec![ColumnId(36)]),
                ("marker".into(), vec![ColumnId(37)]),
            ]),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        };
        (table, object)
    }

    #[test]
    fn bundled_definitions_are_versioned_and_hash_stable() {
        let definitions = builtin_smart_view_definitions();
        assert_eq!(definitions.len(), 50);
        for definition in definitions {
            definition.validate().unwrap();
            assert_eq!(definition.content_hash().len(), 64);
            let reparsed =
                SmartViewDefinition::from_json(&serde_json::to_vec(definition).unwrap()).unwrap();
            assert_eq!(&reparsed, definition);
        }
    }

    #[test]
    fn resolves_pinned_definitions_from_embedded_resources() {
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let bytes = serde_json::to_vec(definition).unwrap();
        let mut resources = crate::resources::ResourceStore::default();
        let reference = resources
            .insert(
                crate::resources::Resource::new("view.json", "application/json", bytes).unwrap(),
            )
            .unwrap();
        let smart_reference = SmartViewRef {
            package: definition.package.clone(),
            definition: definition.id.clone(),
            definition_hash: definition.content_hash(),
            package_resource: Some(reference),
        };
        assert_eq!(
            resolve_smart_view_definition(&smart_reference, &resources).unwrap(),
            Some(definition.clone())
        );
    }

    #[test]
    fn interprets_column_chart_to_stable_renderer_neutral_scene() {
        let (table, object) = sample();
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Rect {
                series: SeriesKey::Column(ColumnId(12)),
                row: Some(RowId(21)),
                value: 3.0,
                ..
            }
        )));
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Axis {
                horizontal: false,
                ..
            }
        )));
        assert_eq!(
            scene,
            interpret_smart_view(
                &table,
                &object,
                Some(definition),
                &SmartViewContext::default(),
                InterpreterBudget::default(),
            )
        );
    }

    #[test]
    fn all_built_in_chart_families_interpret_and_rows_keep_row_identity() {
        let (table, base_object) = sample();
        for id in [
            "chart.column",
            "chart.bar",
            "chart.line",
            "chart.area",
            "chart.pie",
            "chart.doughnut",
            "chart.scatter",
        ] {
            let definition = builtin_smart_view("thinoda.smart", id).unwrap();
            let mut object = base_object.clone();
            object.view.definition = id.into();
            object.view.definition_hash = definition.content_hash();
            if id == "chart.pie" {
                object.bindings.insert("values".into(), vec![ColumnId(12)]);
            } else if id == "chart.scatter" {
                object.bindings = BTreeMap::from([
                    ("x".into(), vec![ColumnId(12)]),
                    ("values".into(), vec![ColumnId(13)]),
                ]);
            }
            let scene = interpret_smart_view(
                &table,
                &object,
                Some(definition),
                &SmartViewContext::default(),
                InterpreterBudget::default(),
            );
            assert!(!scene.placeholder, "{id} unexpectedly rejected");
        }

        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let mut object = base_object;
        object.series_orientation = SeriesOrientation::Rows;
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Rect {
                series: SeriesKey::Row(RowId(21)),
                ..
            }
        )));
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Rect {
                series: SeriesKey::Row(RowId(22)),
                ..
            }
        )));
    }

    #[test]
    fn rejects_hash_mismatch_unknown_capability_and_unsupported_schema_with_placeholders() {
        let (table, mut object) = sample();
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        object.view.definition_hash = "0".repeat(64);
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert_eq!(scene.diagnostics[0].code.as_str(), "hash-mismatch");

        object.view.definition_hash = definition.content_hash();
        let mut future = definition.clone();
        future.requires.push("mark.future".into());
        object.view.definition_hash = future.content_hash();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(&future),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert_eq!(
            scene.diagnostics[0].code.as_str(),
            "unsupported-view-capability"
        );

        let mut future_schema = definition.clone();
        future_schema.schema_version += 1;
        object.view.definition_hash = future_schema.content_hash();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(&future_schema),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert_eq!(scene.diagnostics[0].code.as_str(), "unsupported-schema");
    }

    #[test]
    fn work_budget_exhaustion_discards_partial_scene() {
        let (table, object) = sample();
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget {
                expression_evaluations: 1,
                ..InterpreterBudget::default()
            },
        );
        assert!(scene.placeholder);
        assert!(scene.marks.is_empty());
        assert_eq!(scene.diagnostics[0].code.as_str(), "render-budget-exceeded");

        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget {
                label_collision_iterations: 0,
                ..InterpreterBudget::default()
            },
        );
        assert!(scene.placeholder);
        assert_eq!(scene.diagnostics[0].code.as_str(), "render-budget-exceeded");
    }

    #[test]
    fn percent_stack_keeps_negative_side_and_zero_total_diagnostic() {
        let (table, mut object) = sample();
        object.options.insert(
            "stacking".into(),
            serde_json::Value::String("percent".into()),
        );
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        assert!(
            scene
                .marks
                .iter()
                .any(|mark| matches!(mark, SmartMark::Rect { value, .. } if *value < 0.0))
        );
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::PercentStackNegative)
        );
    }

    #[test]
    fn pie_excludes_negative_omits_zero_but_keeps_all_categories_in_legend() {
        let (mut table, mut object) = sample();
        table.columns.truncate(2);
        for row in &mut table.rows {
            row.cells.truncate(2);
        }
        table.rows[0].cells[1] = Cell::Number(-2.0);
        table.rows[1].cells[1] = Cell::Number(0.0);
        object.view.definition = "chart.pie".into();
        let definition = builtin_smart_view("thinoda.smart", "chart.pie").unwrap();
        object.view.definition_hash = definition.content_hash();
        object.bindings.insert("values".into(), vec![ColumnId(12)]);
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::NegativeInPartToWhole)
        );
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::ZeroTotal)
        );

        table.rows[0].cells[1] = Cell::Number(2.0);
        table.rows[1].cells[1] = Cell::Number(0.0);
        object.options.insert(
            "dataLabels".into(),
            serde_json::Value::String("percent".into()),
        );
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        assert_eq!(
            scene
                .marks
                .iter()
                .filter(|mark| matches!(mark, SmartMark::Arc { .. }))
                .count(),
            1
        );
        assert_eq!(
            scene
                .text_runs
                .iter()
                .filter(|run| run.role == SmartTextRole::Legend)
                .count(),
            2
        );
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.role == SmartTextRole::DataLabel && run.full_text == "100%")
        );
    }

    #[test]
    fn finite_stacked_values_that_overflow_produce_placeholder() {
        let (mut table, mut object) = sample();
        table.rows[0].cells[1] = Cell::Number(f64::MAX);
        table.rows[0].cells[2] = Cell::Number(f64::MAX);
        object.options.insert(
            "stacking".into(),
            serde_json::Value::String("stacked".into()),
        );
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert!(scene.marks.is_empty());
        assert_eq!(
            scene.diagnostics[0].code,
            SmartViewDiagnosticCode::ValueOverflow
        );
    }

    #[test]
    fn scatter_date_axis_spaces_unequal_intervals_proportionally() {
        let mut table = DataTable::new(DataTableId(2));
        table.columns = vec![
            Column::new(ColumnId(31), "date", ColumnKind::Date),
            Column::new(ColumnId(32), "value", ColumnKind::Number),
        ];
        let dates = [
            LocalDate::new(2024, 1, 1).unwrap(),
            LocalDate::new(2024, 1, 2).unwrap(),
            LocalDate::new(2024, 1, 4).unwrap(),
        ];
        table.rows = dates
            .into_iter()
            .enumerate()
            .map(|(index, date)| {
                Row::new(
                    RowId(index as u64 + 40),
                    vec![Cell::Date(date), Cell::Number(index as f64)],
                )
            })
            .collect();
        let definition = builtin_smart_view("thinoda.smart", "chart.scatter").unwrap();
        let object = SmartObjectRef {
            table: DataTableId(2),
            view: SmartViewRef {
                package: definition.package.clone(),
                definition: definition.id.clone(),
                definition_hash: definition.content_hash(),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: BTreeMap::from([
                ("x".into(), vec![ColumnId(31)]),
                ("values".into(), vec![ColumnId(32)]),
            ]),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        };
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        let xs = scene
            .marks
            .iter()
            .filter_map(|mark| match mark {
                SmartMark::Point { center, .. } => Some(center[0]),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(xs.len(), 3);
        assert!((xs[2] - xs[0]) > (xs[1] - xs[0]) * 2.9);
    }

    #[test]
    fn line_connect_skips_missing_points_without_inserting_zeroes() {
        let (mut table, mut object) = sample();
        table
            .set_cell(RowId(21), ColumnId(12), Cell::Number(1.0))
            .unwrap();
        table
            .set_cell(RowId(22), ColumnId(12), Cell::Empty)
            .unwrap();
        table
            .try_add_row(Row::new(
                RowId(23),
                vec![Cell::Text("C".into()), Cell::Number(3.0), Cell::Empty],
            ))
            .unwrap();
        object.bindings.insert("values".into(), vec![ColumnId(12)]);
        object.view.definition = "chart.line".into();
        object.options.insert(
            "emptyCells".into(),
            serde_json::Value::String("connect".into()),
        );
        object
            .options
            .insert("markers".into(), serde_json::Value::Bool(false));
        let definition = builtin_smart_view("thinoda.smart", "chart.line").unwrap();
        object.view.definition_hash = definition.content_hash();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        let path = scene.marks.iter().find_map(|mark| match mark {
            SmartMark::Path {
                points,
                closed: false,
                ..
            } => Some(points),
            _ => None,
        });
        assert_eq!(path.map(Vec::len), Some(2));
    }

    #[test]
    fn stacked_bars_share_the_category_band_and_summary_includes_data_range() {
        let (table, mut object) = sample();
        object.view.definition = "chart.bar".into();
        object.options.insert(
            "stacking".into(),
            serde_json::Value::String("stacked".into()),
        );
        let definition = builtin_smart_view("thinoda.smart", "chart.bar").unwrap();
        object.view.definition_hash = definition.content_hash();
        let context = SmartViewContext::default();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &context,
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        let first = scene.marks.iter().find_map(|mark| match mark {
            SmartMark::Rect {
                row: Some(RowId(21)),
                bounds,
                ..
            } => Some(bounds),
            _ => None,
        });
        let first = first.unwrap();
        let expected =
            plot_bounds(context.rect).y + category_step(plot_bounds(context.rect).height, 2) / 2.0;
        assert!((first.y + first.height / 2.0 - expected).abs() < 1e-9);
        assert!(scene.accessible_summary.contains("2 series, 2 categories"));
        assert!(scene.accessible_summary.contains("values -1 to 4"));
    }

    #[test]
    fn malformed_known_options_return_a_placeholder_instead_of_silent_defaults() {
        let (table, mut object) = sample();
        let definition = builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        object
            .options
            .insert("markers".into(), serde_json::Value::String("yes".into()));
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert_eq!(
            scene.diagnostics[0].code,
            SmartViewDiagnosticCode::InvalidDefinition
        );
    }

    #[test]
    fn timeline_horizontal_layout_is_stable_and_orders_events_by_start() {
        let (table, object) = timeline_sample();
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let context = SmartViewContext::default();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &context,
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Axis {
                horizontal: true,
                ticks: 5,
                ..
            }
        )));
        let kickoff = scene
            .hit_regions
            .iter()
            .find(|hit| hit.row == Some(RowId(42)))
            .map(|hit| [hit.bounds.x + hit.bounds.width / 2.0, hit.bounds.y]);
        let delivery = scene.marks.iter().find_map(|mark| match mark {
            SmartMark::Rect {
                row: Some(RowId(41)),
                bounds,
                ..
            } => Some(*bounds),
            _ => None,
        });
        let plot = plot_bounds(context.rect);
        assert_eq!(kickoff.map(|center| center[0]), Some(plot.x));
        assert!(delivery.is_some_and(|bounds| bounds.x > plot.x));
        let axis_y = plot.y + plot.height / 2.0;
        let event_label_y = scene
            .text_runs
            .iter()
            .filter(|run| run.role == SmartTextRole::DataLabel)
            .map(|run| run.bounds.y)
            .collect::<Vec<_>>();
        assert!(event_label_y.iter().any(|y| *y < axis_y));
        assert!(event_label_y.iter().any(|y| *y > axis_y));
        let event_order = scene
            .hit_regions
            .iter()
            .filter_map(|hit| hit.row)
            .collect::<Vec<_>>();
        assert_eq!(event_order, vec![RowId(42), RowId(41)]);
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.full_text == "2025-01-01")
        );
        assert!(
            scene
                .hit_regions
                .iter()
                .any(|hit| hit.tooltip.contains("Ship the release"))
        );
        assert!(scene.accessible_summary.contains("span: Delivery"));
        assert!(scene.accessible_summary.contains("Ship the release"));
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.full_text == "Unplaced events (1)")
        );
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.code == SmartViewDiagnosticCode::MissingStart })
        );
    }

    #[test]
    fn timeline_hit_details_expose_only_validated_event_links() {
        let (mut table, mut object) = timeline_sample();
        let link_column = ColumnId(38);
        table
            .columns
            .push(Column::new(link_column, "link", ColumnKind::Link));
        table.rows[0]
            .cells
            .push(Cell::Link("https://example.com/release".into()));
        table.rows[1].cells.push(Cell::Invalid {
            raw: "javascript:alert(1)".into(),
            reason: crate::data_table::InvalidReason::InvalidLink,
        });
        table.rows[2].cells.push(Cell::Empty);
        object.bindings.insert("link".into(), vec![link_column]);
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(
            scene
                .hit_regions
                .iter()
                .any(|hit| hit.row == Some(RowId(41))
                    && hit.link.as_deref() == Some("https://example.com/release"))
        );
        assert!(
            scene
                .hit_regions
                .iter()
                .any(|hit| hit.row == Some(RowId(42)) && hit.link.is_none())
        );
    }

    #[test]
    fn timeline_vertical_lanes_and_today_marker_use_renderer_neutral_marks() {
        let (table, mut object) = timeline_sample();
        let definition = builtin_smart_view("thinoda.smart", "timeline.vertical").unwrap();
        object.view.definition = definition.id.clone();
        object.view.definition_hash = definition.content_hash();
        object
            .options
            .insert("layout".into(), serde_json::Value::String("lanes".into()));
        object
            .options
            .insert("todayMarker".into(), serde_json::Value::Bool(true));
        let context = SmartViewContext {
            as_of: Some(SmartViewAsOf {
                local: DateTimeValue::floating(LocalDate::new(2025, 1, 2).unwrap(), 0, 0, 0),
                utc_seconds: i64::from(LocalDate::new(2025, 1, 2).unwrap().ordinal()) * 86_400,
            }),
            ..SmartViewContext::default()
        };
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &context,
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Axis {
                horizontal: false,
                ..
            }
        )));
        assert_eq!(
            scene
                .marks
                .iter()
                .filter(|mark| matches!(mark, SmartMark::Legend { .. }))
                .count(),
            3
        );
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.full_text == "Planning")
        );
        assert!(scene.marks.iter().any(|mark| matches!(
            mark,
            SmartMark::Path {
                stroke: Color {
                    r: 190,
                    g: 35,
                    b: 35,
                    ..
                },
                ..
            }
        )));
    }

    #[test]
    fn timeline_today_marker_uses_local_civil_time_and_utc_for_offset_columns() {
        fn marker_position(
            table: &DataTable,
            object: &SmartObjectRef,
            as_of: SmartViewAsOf,
        ) -> f64 {
            let definition =
                builtin_smart_view(&object.view.package, &object.view.definition).unwrap();
            let scene = interpret_smart_view(
                table,
                object,
                Some(definition),
                &SmartViewContext {
                    as_of: Some(as_of),
                    ..SmartViewContext::default()
                },
                InterpreterBudget::default(),
            );
            assert!(!scene.placeholder, "{:?}", scene.diagnostics);
            scene
                .marks
                .iter()
                .find_map(|mark| match mark {
                    SmartMark::Path { points, stroke, .. }
                        if *stroke == Color::rgb(190, 35, 35) =>
                    {
                        points.first().map(|point| point[0])
                    }
                    _ => None,
                })
                .expect("today marker")
        }

        fn set_datetime_mode(
            table: &mut DataTable,
            zone_mode: crate::data_table::DateTimeZoneMode,
        ) {
            for index in [1, 2] {
                table.columns[index].kind = ColumnKind::DateTime { zone_mode };
            }
            for row in &mut table.rows {
                for index in [1, 2] {
                    if let Cell::Date(date) = &row.cells[index] {
                        let converted = match zone_mode {
                            crate::data_table::DateTimeZoneMode::Floating => {
                                Cell::DateTime(DateTimeValue::floating(*date, 0, 0, 0))
                            }
                            crate::data_table::DateTimeZoneMode::Offset => {
                                Cell::DateTime(DateTimeValue::offset(*date, 0, 0, 0, 0, false))
                            }
                        };
                        row.cells[index] = converted;
                    }
                }
            }
        }

        let date = LocalDate::new(2025, 1, 2).unwrap();
        let date_seconds = i64::from(date.ordinal()) * 86_400;
        let (mut floating_table, mut object) = timeline_sample();
        set_datetime_mode(
            &mut floating_table,
            crate::data_table::DateTimeZoneMode::Floating,
        );
        object
            .options
            .insert("todayMarker".into(), serde_json::Value::Bool(true));
        object.options.insert(
            "timeScale".into(),
            serde_json::Value::String("proportional".into()),
        );
        let local_morning = SmartViewAsOf {
            local: DateTimeValue::floating(date, 6, 0, 0),
            utc_seconds: date_seconds + 12 * 3_600,
        };
        let local_evening = SmartViewAsOf {
            local: DateTimeValue::floating(date, 18, 0, 0),
            utc_seconds: date_seconds + 12 * 3_600,
        };
        assert_ne!(
            marker_position(&floating_table, &object, local_morning),
            marker_position(&floating_table, &object, local_evening)
        );

        let (mut offset_table, _) = timeline_sample();
        set_datetime_mode(
            &mut offset_table,
            crate::data_table::DateTimeZoneMode::Offset,
        );
        let utc_morning = SmartViewAsOf {
            local: DateTimeValue::floating(date, 18, 0, 0),
            utc_seconds: date_seconds + 6 * 3_600,
        };
        let utc_evening = SmartViewAsOf {
            local: DateTimeValue::floating(date, 6, 0, 0),
            utc_seconds: date_seconds + 18 * 3_600,
        };
        assert_ne!(
            marker_position(&offset_table, &object, utc_morning),
            marker_position(&offset_table, &object, utc_evening)
        );
        let same_utc = SmartViewAsOf {
            local: DateTimeValue::floating(date, 23, 0, 0),
            utc_seconds: date_seconds + 12 * 3_600,
        };
        let other_local_same_utc = SmartViewAsOf {
            local: DateTimeValue::floating(date, 1, 0, 0),
            utc_seconds: date_seconds + 12 * 3_600,
        };
        assert_eq!(
            marker_position(&offset_table, &object, same_utc),
            marker_position(&offset_table, &object, other_local_same_utc)
        );
    }

    #[test]
    fn timeline_sequence_spans_never_become_proportional_bars() {
        let (table, mut object) = timeline_sample();
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        object.options.insert(
            "timeScale".into(),
            serde_json::Value::String("sequence".into()),
        );
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        assert!(
            !scene
                .marks
                .iter()
                .any(|mark| matches!(mark, SmartMark::Rect { row: Some(_), .. }))
        );
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.full_text.contains("→ 2025-01-04"))
        );
        assert!(
            scene
                .accessible_summary
                .contains("spacing not proportional to time")
        );
    }

    #[test]
    fn timeline_datetime_axis_orders_offset_instants_and_labels_civil_time() {
        let (mut table, object) = timeline_sample();
        let offset_mode = crate::data_table::DateTimeZoneMode::Offset;
        table.columns[1].kind = ColumnKind::DateTime {
            zone_mode: offset_mode,
        };
        table.columns[2].kind = ColumnKind::DateTime {
            zone_mode: offset_mode,
        };
        table.rows[0].cells[1] = Cell::DateTime(DateTimeValue::offset(
            LocalDate::new(2025, 1, 3).unwrap(),
            10,
            0,
            0,
            120,
            false,
        ));
        table.rows[0].cells[2] = Cell::DateTime(DateTimeValue::offset(
            LocalDate::new(2025, 1, 3).unwrap(),
            12,
            0,
            0,
            120,
            false,
        ));
        table.rows[1].cells[1] = Cell::DateTime(DateTimeValue::offset(
            LocalDate::new(2025, 1, 3).unwrap(),
            8,
            0,
            0,
            0,
            false,
        ));
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        assert_eq!(
            scene
                .hit_regions
                .iter()
                .filter_map(|hit| hit.row)
                .collect::<Vec<_>>(),
            vec![RowId(42), RowId(41)]
        );
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| run.full_text.contains("08:00"))
        );
        assert!(
            scene
                .hit_regions
                .iter()
                .any(|hit| hit.row == Some(RowId(41)) && hit.tooltip.contains("+02:00"))
        );
    }

    #[test]
    fn timeline_fixed_visible_range_counts_and_exposes_outside_events() {
        let (table, mut object) = timeline_sample();
        object.options.insert(
            "valueMin".into(),
            serde_json::Value::Number(LocalDate::new(2025, 1, 2).unwrap().ordinal().into()),
        );
        object.options.insert(
            "valueMax".into(),
            serde_json::Value::Number(LocalDate::new(2025, 1, 3).unwrap().ordinal().into()),
        );
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| { item.code == SmartViewDiagnosticCode::EventsOutsideRange })
        );
        assert!(
            scene
                .text_runs
                .iter()
                .any(|run| { run.full_text == "1 events outside visible range" })
        );
        assert!(scene.hit_regions.iter().any(|hit| {
            hit.row.is_none()
                && hit.tooltip.contains("point: Kickoff")
                && hit.tooltip.contains("Project starts")
        }));
        assert!(
            !scene
                .hit_regions
                .iter()
                .any(|hit| hit.row == Some(RowId(42)))
        );
    }

    #[test]
    fn timeline_overflow_always_has_visible_cluster_and_accessible_event_details() {
        let (mut table, object) = timeline_sample();
        let start = Cell::Date(LocalDate::new(2025, 1, 1).unwrap());
        table.rows = (0..10)
            .map(|index| {
                Row::new(
                    RowId(100 + index),
                    vec![
                        Cell::Text(format!("E{index}")),
                        start.clone(),
                        Cell::Empty,
                        Cell::Text(format!("Event {index}")),
                        Cell::Text(format!("Description {index}")),
                        Cell::Text("Planning".into()),
                        Cell::Empty,
                    ],
                )
            })
            .collect();
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder, "{:?}", scene.diagnostics);
        let clusters = scene
            .text_runs
            .iter()
            .filter(|run| run.text.starts_with('+'))
            .collect::<Vec<_>>();
        assert!(!clusters.is_empty());
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == SmartViewDiagnosticCode::EventsClustered)
        );
        assert!(
            scene
                .hit_regions
                .iter()
                .any(|hit| hit.row.is_none() && hit.tooltip.contains("additional events"))
        );
        for index in 0..10 {
            assert!(
                scene
                    .accessible_summary
                    .contains(&format!("E{index}: Event {index}"))
            );
            assert!(
                scene
                    .accessible_summary
                    .contains(&format!("Description {index}"))
            );
        }
        assert_eq!(
            scene
                .hit_regions
                .iter()
                .filter(|hit| hit.row.is_some())
                .count(),
            10
        );
    }

    #[test]
    fn timeline_diagnostics_cover_bad_rows_and_tick_budget_is_rejected() {
        let (mut table, mut object) = timeline_sample();
        table.rows[0].cells[0] = Cell::Text("point".into());
        table.rows[0].cells[2] = Cell::Date(LocalDate::new(2025, 1, 2).unwrap());
        table.rows[2].cells[3] = Cell::Text(String::new());
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(!scene.placeholder);
        for code in [
            SmartViewDiagnosticCode::DuplicateEventId,
            SmartViewDiagnosticCode::EndBeforeStart,
            SmartViewDiagnosticCode::MissingStart,
            SmartViewDiagnosticCode::MissingTitle,
            SmartViewDiagnosticCode::InvalidMarker,
        ] {
            assert!(
                scene.diagnostics.iter().any(|item| item.code == code),
                "{code:?}"
            );
        }

        table.rows[0].cells[2] = Cell::Invalid {
            raw: "not a date".into(),
            reason: crate::data_table::InvalidReason::Parse,
        };
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::InvalidEnd)
        );

        table.rows[0].cells[1] = Cell::Date(LocalDate::MIN);
        table.rows[0].cells[2] = Cell::Date(LocalDate::MAX);
        object
            .options
            .insert("tickUnit".into(), serde_json::Value::String("hour".into()));
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::TickBudgetExceeded)
        );
    }

    #[test]
    fn timeline_rejects_event_lane_and_requested_tick_overages() {
        let (mut table, mut object) = timeline_sample();
        let definition = builtin_smart_view("thinoda.smart", "timeline.horizontal").unwrap();
        object.options.insert(
            "tickCount".into(),
            serde_json::Value::Number(serde_json::Number::from(3)),
        );
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget {
                ticks_per_axis: 2,
                ..InterpreterBudget::default()
            },
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::TickBudgetExceeded)
        );

        object.options.clear();
        object
            .options
            .insert("layout".into(), serde_json::Value::String("lanes".into()));
        table.rows = (0..33)
            .map(|index| {
                let mut row = table.rows[index % 3].clone();
                row.id = RowId(500 + index as u64);
                row.cells[0] = Cell::Text(format!("lane-event-{index}"));
                row.cells[5] = Cell::Text(format!("lane-{index}"));
                row
            })
            .collect();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::LimitExceeded)
        );

        object.options.clear();
        table.rows = (0..=MAX_TIMELINE_EVENTS)
            .map(|index| {
                let mut row = timeline_sample().0.rows[0].clone();
                row.id = RowId(1_000 + index as u64);
                row.cells[0] = Cell::Text(format!("cap-event-{index}"));
                row
            })
            .collect();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget::default(),
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::LimitExceeded)
        );

        let (table, object) = timeline_sample();
        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget {
                hit_regions: 0,
                ..InterpreterBudget::default()
            },
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::RenderBudgetExceeded)
        );

        let scene = interpret_smart_view(
            &table,
            &object,
            Some(definition),
            &SmartViewContext::default(),
            InterpreterBudget {
                label_collision_iterations: 0,
                ..InterpreterBudget::default()
            },
        );
        assert!(scene.placeholder);
        assert!(
            scene
                .diagnostics
                .iter()
                .any(|item| item.code == SmartViewDiagnosticCode::RenderBudgetExceeded)
        );
    }
}
