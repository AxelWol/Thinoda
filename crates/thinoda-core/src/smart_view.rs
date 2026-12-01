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
const MAX_DIAGNOSTICS: usize = 200;
const MAX_LABEL_CHARS: usize = 256;

const BUILTIN_DEFINITIONS: [&str; 7] = [
    include_str!("../../../assets/smart-views/chart.column.json"),
    include_str!("../../../assets/smart-views/chart.bar.json"),
    include_str!("../../../assets/smart-views/chart.line.json"),
    include_str!("../../../assets/smart-views/chart.area.json"),
    include_str!("../../../assets/smart-views/chart.pie.json"),
    include_str!("../../../assets/smart-views/chart.doughnut.json"),
    include_str!("../../../assets/smart-views/chart.scatter.json"),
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
            || self.dsl_version != SMART_VIEW_DSL_VERSION
        {
            return Err("unsupported-view-schema".into());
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
        let required_roles: &[&str] = if self.mark == SmartMarkFamily::Scatter {
            &["x", "values"]
        } else {
            &["category", "values"]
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
        };
        if mandatory_capabilities
            .iter()
            .any(|capability| !self.requires.iter().any(|required| required == capability))
        {
            return Err("smart view definition omits a required capability".into());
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
    pub as_of: Option<LocalDate>,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartTextRole {
    Title,
    Subtitle,
    Category,
    Legend,
    DataLabel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmartHitRegion {
    pub bounds: SceneRect,
    pub row: Option<RowId>,
    pub column: Option<ColumnId>,
    pub series: Option<SeriesKey>,
    pub tooltip: String,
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
struct DiagnosticSet {
    items: Vec<SmartViewDiagnostic>,
    overflow: usize,
}

impl DiagnosticSet {
    fn add(&mut self, code: SmartViewDiagnosticCode, row: Option<RowId>, column: Option<ColumnId>) {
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
            _ => value
                .as_str()
                .is_some_and(|value| matches!(value, "off" | "value" | "category")),
        };
        if !allowed {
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
struct BuildFailure {
    code: SmartViewDiagnosticCode,
    row: Option<RowId>,
    column: Option<ColumnId>,
}

impl BuildFailure {
    fn diagnostic(code: SmartViewDiagnosticCode) -> Self {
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

struct OutputBuilder<'a> {
    budget: InterpreterBudget,
    marks: Vec<SmartMark>,
    text_runs: Vec<SmartTextRun>,
    hit_regions: Vec<SmartHitRegion>,
    text_bytes: usize,
    point_count: usize,
    evaluations: usize,
    diagnostics: &'a mut DiagnosticSet,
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
            diagnostics,
        }
    }

    fn evaluate(&mut self) -> Result<(), BuildFailure> {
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

    fn mark(&mut self, mark: SmartMark) -> Result<(), BuildFailure> {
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
        });
        Ok(())
    }

    fn hit(&mut self, hit: SmartHitRegion) -> Result<(), BuildFailure> {
        if !finite_rect(hit.bounds) {
            return Err(BuildFailure::diagnostic(
                SmartViewDiagnosticCode::ValueOverflow,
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
        if element_enabled(object, "title", true)
            && let Some(title) = object
                .options
                .get("titleText")
                .and_then(|value| value.as_str())
            && !title.is_empty()
        {
            summary.push_str(&format!(", titled {title}"));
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

    #[test]
    fn bundled_definitions_are_versioned_and_hash_stable() {
        let definitions = builtin_smart_view_definitions();
        assert_eq!(definitions.len(), 7);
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
}
