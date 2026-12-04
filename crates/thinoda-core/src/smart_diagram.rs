//! Declarative SmartArt diagram model, canonical table bindings, deterministic
//! tree builder, and bidirectional structural mutators.
//!
//! Every SmartArt diagram variant is a versioned JSON `SmartViewDefinition`
//! (`dslVersion: 2`, `mark: "diagram"`) declaring a [`DiagramSpec`]. All
//! variants share one canonical `DataTable` v1 role profile so users can switch
//! layouts without losing data and edit either the canvas parts or the table.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::data_table::{Cell, Column, ColumnId, ColumnKind, DataTable, Row, RowId};
use crate::geometry::Color;
use crate::link_policy::parse_link;
use crate::smart_object::SmartObjectRef;

pub const NODE_ID_ROLE: &str = "node_id";
pub const PARENT_ID_ROLE: &str = "parent_id";
pub const TITLE_ROLE: &str = "title";
pub const DESCRIPTION_ROLE: &str = "description";
pub const NODE_TYPE_ROLE: &str = "node_type";
pub const BADGE_ROLE: &str = "badge";
pub const VALUE_ROLE: &str = "value";
pub const LINK_ROLE: &str = "link";
pub const COLOR_ROLE: &str = "color";

pub const DIAGRAM_ROLES: &[&str] = &[
    NODE_ID_ROLE,
    PARENT_ID_ROLE,
    TITLE_ROLE,
    DESCRIPTION_ROLE,
    NODE_TYPE_ROLE,
    BADGE_ROLE,
    VALUE_ROLE,
    LINK_ROLE,
    COLOR_ROLE,
];

pub const MAX_NODE_ID_CHARS: usize = 128;
pub const MAX_DIAGRAM_NODES: usize = 200;
pub const MAX_DIAGRAM_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramCategory {
    List,
    Process,
    Cycle,
    Hierarchy,
    Relationship,
    Matrix,
    Pyramid,
    Picture,
    Sequence,
    Team,
    Card,
}

impl DiagramCategory {
    pub const ALL: &'static [Self] = &[
        Self::List,
        Self::Process,
        Self::Cycle,
        Self::Hierarchy,
        Self::Relationship,
        Self::Matrix,
        Self::Pyramid,
        Self::Picture,
        Self::Sequence,
        Self::Team,
        Self::Card,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Process => "Process",
            Self::Cycle => "Cycle",
            Self::Hierarchy => "Hierarchy",
            Self::Relationship => "Relationship",
            Self::Matrix => "Matrix",
            Self::Pyramid => "Pyramid",
            Self::Picture => "Picture",
            Self::Sequence => "Sequence",
            Self::Team => "Meet the team",
            Self::Card => "Text card",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramAlgorithm {
    Grid,
    Flow,
    Cycle,
    Tree,
    Radial,
    Venn,
    Target,
    Matrix,
    Pyramid,
    Funnel,
    Balance,
}

impl DiagramAlgorithm {
    pub fn capability(self) -> &'static str {
        match self {
            Self::Grid => "diagram.grid",
            Self::Flow => "diagram.flow",
            Self::Cycle => "diagram.cycle",
            Self::Tree => "diagram.tree",
            Self::Radial => "diagram.radial",
            Self::Venn => "diagram.venn",
            Self::Target => "diagram.target",
            Self::Matrix => "diagram.matrix",
            Self::Pyramid => "diagram.pyramid",
            Self::Funnel => "diagram.funnel",
            Self::Balance => "diagram.balance",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramDirection {
    #[default]
    Horizontal,
    Vertical,
    Snake,
    TopDown,
    LeftRight,
    Indented,
    Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramNodeShape {
    #[default]
    RoundedRect,
    Rect,
    Pill,
    Circle,
    Ellipse,
    Chevron,
    Arrow,
    Hexagon,
    Trapezoid,
    Diamond,
    Card,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramConnector {
    #[default]
    None,
    Arrow,
    Line,
    ArcArrow,
    BiArrow,
    Ring,
    Spokes,
    OutwardArrow,
    InwardArrow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramAccent {
    #[default]
    None,
    LeftBar,
    TopBar,
    CircleBadge,
    SquareBadge,
    AvatarCircle,
    AvatarOval,
    QuoteBar,
    NumberBadge,
    ImageSlot,
    ShortLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramChildStyle {
    #[default]
    None,
    Bullets,
    Subtitle,
    BelowPanel,
    StackedPanel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramColorMode {
    #[default]
    ByNode,
    ByLevel,
    ByBranch,
    Monochrome,
}

impl DiagramColorMode {
    pub fn from_option(value: &str) -> Option<Self> {
        match value {
            "by-node" => Some(Self::ByNode),
            "by-level" => Some(Self::ByLevel),
            "by-branch" => Some(Self::ByBranch),
            "monochrome" => Some(Self::Monochrome),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ByNode => "by-node",
            Self::ByLevel => "by-level",
            Self::ByBranch => "by-branch",
            Self::Monochrome => "monochrome",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramProgression {
    #[default]
    Flat,
    StepUp,
    StepDown,
    IncreasingScale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiagramStarterPreset {
    #[default]
    List,
    GroupedList,
    Process,
    DetailedProcess,
    Cycle,
    Hierarchy,
    Venn,
    Radial,
    Target,
    Funnel,
    Balance,
    Equation,
    Matrix,
    TitledMatrix,
    Pyramid,
    Picture,
    Sequence,
    Team,
    Card,
}

/// Declarative JSON layout specification for a SmartArt diagram definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagramSpec {
    pub algorithm: DiagramAlgorithm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default)]
    pub direction: DiagramDirection,
    #[serde(default)]
    pub node_shape: DiagramNodeShape,
    #[serde(default)]
    pub connector: DiagramConnector,
    #[serde(default)]
    pub accent: DiagramAccent,
    #[serde(default)]
    pub child_style: DiagramChildStyle,
    #[serde(default)]
    pub progression: DiagramProgression,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_visible_roots: Option<usize>,
    #[serde(default)]
    pub alternating: bool,
    #[serde(default)]
    pub numbering: bool,
    #[serde(default)]
    pub assistants: bool,
    #[serde(default)]
    pub has_hub: bool,
    #[serde(default)]
    pub color_mode: DiagramColorMode,
    #[serde(default)]
    pub starter_preset: DiagramStarterPreset,
}

impl DiagramSpec {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(cols) = self.columns
            && !(1..=12).contains(&cols)
        {
            return Err("diagram columns must be between 1 and 12".into());
        }
        if let Some(depth) = self.max_depth
            && !(1..=MAX_DIAGRAM_DEPTH).contains(&depth)
        {
            return Err(format!(
                "diagram maxDepth must be between 1 and {MAX_DIAGRAM_DEPTH}"
            ));
        }
        if let Some(max_visible) = self.max_visible_roots
            && !(1..=MAX_DIAGRAM_NODES).contains(&max_visible)
        {
            return Err(format!(
                "diagram maxVisibleRoots must be between 1 and {MAX_DIAGRAM_NODES}"
            ));
        }
        if let Some(variant) = &self.variant
            && (variant.is_empty()
                || variant.len() > 64
                || !variant
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        {
            return Err("invalid diagram variant name".into());
        }
        Ok(())
    }
}

/// Stable column-ID bindings for a SmartArt diagram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramBinding {
    pub node_id: ColumnId,
    pub parent_id: Option<ColumnId>,
    pub title: ColumnId,
    pub description: Option<ColumnId>,
    pub node_type: Option<ColumnId>,
    pub badge: Option<ColumnId>,
    pub value: Option<ColumnId>,
    pub link: Option<ColumnId>,
    pub color: Option<ColumnId>,
}

impl DiagramBinding {
    pub fn from_smart_object(object: &SmartObjectRef) -> Result<Self, String> {
        fn role(
            bindings: &BTreeMap<String, Vec<ColumnId>>,
            name: &str,
            required: bool,
        ) -> Result<Option<ColumnId>, String> {
            match bindings.get(name) {
                Some(columns) if columns.len() == 1 => Ok(Some(columns[0])),
                Some(_) => Err(format!("diagram role {name} must bind exactly one column")),
                None if required => Err(format!("diagram role {name} is required")),
                None => Ok(None),
            }
        }

        let binding = Self {
            node_id: role(&object.bindings, NODE_ID_ROLE, true)?.expect("required role"),
            parent_id: role(&object.bindings, PARENT_ID_ROLE, false)?,
            title: role(&object.bindings, TITLE_ROLE, true)?.expect("required role"),
            description: role(&object.bindings, DESCRIPTION_ROLE, false)?,
            node_type: role(&object.bindings, NODE_TYPE_ROLE, false)?,
            badge: role(&object.bindings, BADGE_ROLE, false)?,
            value: role(&object.bindings, VALUE_ROLE, false)?,
            link: role(&object.bindings, LINK_ROLE, false)?,
            color: role(&object.bindings, COLOR_ROLE, false)?,
        };
        let mut seen = HashSet::new();
        for column in [
            Some(binding.node_id),
            binding.parent_id,
            Some(binding.title),
            binding.description,
            binding.node_type,
            binding.badge,
            binding.value,
            binding.link,
            binding.color,
        ]
        .into_iter()
        .flatten()
        {
            if !seen.insert(column) {
                return Err("diagram roles must bind distinct columns".into());
            }
        }
        Ok(binding)
    }

    pub fn validate(&self, table: &DataTable) -> Result<(), String> {
        let column = |id: ColumnId, role: &str| {
            table
                .columns
                .iter()
                .find(|column| column.id == id)
                .ok_or_else(|| format!("diagram role {role} references missing column {id}"))
        };
        require_kind(
            column(self.node_id, NODE_ID_ROLE)?,
            ColumnKind::Text,
            NODE_ID_ROLE,
        )?;
        if let Some(id) = self.parent_id {
            require_kind(
                column(id, PARENT_ID_ROLE)?,
                ColumnKind::Text,
                PARENT_ID_ROLE,
            )?;
        }
        require_kind(
            column(self.title, TITLE_ROLE)?,
            ColumnKind::Text,
            TITLE_ROLE,
        )?;
        if let Some(id) = self.description {
            require_kind(
                column(id, DESCRIPTION_ROLE)?,
                ColumnKind::Text,
                DESCRIPTION_ROLE,
            )?;
        }
        if let Some(id) = self.node_type {
            require_kind(
                column(id, NODE_TYPE_ROLE)?,
                ColumnKind::Text,
                NODE_TYPE_ROLE,
            )?;
        }
        if let Some(id) = self.badge {
            require_kind(column(id, BADGE_ROLE)?, ColumnKind::Text, BADGE_ROLE)?;
        }
        if let Some(id) = self.value {
            require_kind(column(id, VALUE_ROLE)?, ColumnKind::Number, VALUE_ROLE)?;
        }
        if let Some(id) = self.link {
            require_kind(column(id, LINK_ROLE)?, ColumnKind::Link, LINK_ROLE)?;
        }
        if let Some(id) = self.color {
            require_kind(column(id, COLOR_ROLE)?, ColumnKind::Text, COLOR_ROLE)?;
        }
        Ok(())
    }
}

fn require_kind(column: &Column, kind: ColumnKind, role: &str) -> Result<(), String> {
    if column.kind == kind {
        Ok(())
    } else {
        Err(format!("diagram role {role} must use {kind:?}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagramNodeKind {
    #[default]
    Item,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramDiagnosticKind {
    EmptyNodeId,
    DuplicateNodeId,
    MissingParent,
    CycleInHierarchy,
    MaxDepthExceeded,
    MissingTitle,
    InvalidNodeType,
    InvalidColor,
    InvalidCell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramDiagnostic {
    pub kind: DiagramDiagnosticKind,
    pub row: Option<RowId>,
    pub column: Option<ColumnId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiagramNode {
    pub index: usize,
    pub row_id: RowId,
    pub node_id: String,
    pub parent_id: Option<String>,
    pub parent_index: Option<usize>,
    pub children: Vec<usize>,
    pub depth: usize,
    pub title: String,
    pub description: String,
    pub kind: DiagramNodeKind,
    pub badge: String,
    pub value: Option<f64>,
    pub link: Option<String>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiagramTree {
    pub nodes: Vec<DiagramNode>,
    pub roots: Vec<usize>,
    pub diagnostics: Vec<DiagramDiagnostic>,
    pub has_structural_errors: bool,
}

impl DiagramTree {
    pub fn subtree_count(&self, index: usize) -> usize {
        let mut count = 1usize;
        for &child in &self.nodes[index].children {
            count = count.saturating_add(self.subtree_count(child));
        }
        count
    }

    pub fn index_of_row(&self, row_id: RowId) -> Option<usize> {
        self.nodes.iter().position(|node| node.row_id == row_id)
    }

    pub fn descendants_of(&self, root_index: usize) -> HashSet<RowId> {
        let mut set = HashSet::new();
        let mut stack = vec![root_index];
        while let Some(idx) = stack.pop() {
            let row_id = self.nodes[idx].row_id;
            if set.insert(row_id) {
                for &child in &self.nodes[idx].children {
                    stack.push(child);
                }
            }
        }
        set
    }
}

/// Deterministic, non-mutating tree assembly from a validated `DataTable`.
pub fn build_diagram_tree(table: &DataTable, binding: &DiagramBinding) -> DiagramTree {
    let col_idx = |id: ColumnId| table.columns.iter().position(|c| c.id == id);
    let node_id_col = col_idx(binding.node_id);
    let parent_id_col = binding.parent_id.and_then(col_idx);
    let title_col = col_idx(binding.title);
    let desc_col = binding.description.and_then(col_idx);
    let type_col = binding.node_type.and_then(col_idx);
    let badge_col = binding.badge.and_then(col_idx);
    let value_col = binding.value.and_then(col_idx);
    let link_col = binding.link.and_then(col_idx);
    let color_col = binding.color.and_then(col_idx);

    let mut diagnostics = Vec::new();
    let mut has_structural_errors = false;
    let mut nodes = Vec::with_capacity(table.rows.len());
    let mut id_to_first_index: HashMap<String, usize> = HashMap::new();

    for (index, row) in table.rows.iter().enumerate() {
        let raw_id = node_id_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .unwrap_or("")
            .trim()
            .to_owned();
        if raw_id.is_empty() || raw_id.chars().count() > MAX_NODE_ID_CHARS {
            diagnostics.push(DiagramDiagnostic {
                kind: DiagramDiagnosticKind::EmptyNodeId,
                row: Some(row.id),
                column: Some(binding.node_id),
            });
            has_structural_errors = true;
        } else if id_to_first_index.contains_key(&raw_id) {
            diagnostics.push(DiagramDiagnostic {
                kind: DiagramDiagnosticKind::DuplicateNodeId,
                row: Some(row.id),
                column: Some(binding.node_id),
            });
            has_structural_errors = true;
        } else {
            id_to_first_index.insert(raw_id.clone(), index);
        }

        let parent_id = parent_id_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let raw_title = title_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .unwrap_or("")
            .trim();
        let title = if raw_title.is_empty() {
            diagnostics.push(DiagramDiagnostic {
                kind: DiagramDiagnosticKind::MissingTitle,
                row: Some(row.id),
                column: Some(binding.title),
            });
            "(untitled)".to_owned()
        } else {
            raw_title.to_owned()
        };

        let description = desc_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .map(str::trim)
            .unwrap_or("")
            .to_owned();

        let kind = match type_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .map(str::trim)
        {
            None | Some("") => DiagramNodeKind::Item,
            Some(s) if s.eq_ignore_ascii_case("item") || s.eq_ignore_ascii_case("default") => {
                DiagramNodeKind::Item
            }
            Some(s) if s.eq_ignore_ascii_case("assistant") || s.eq_ignore_ascii_case("asst") => {
                DiagramNodeKind::Assistant
            }
            Some(_) => {
                diagnostics.push(DiagramDiagnostic {
                    kind: DiagramDiagnosticKind::InvalidNodeType,
                    row: Some(row.id),
                    column: binding.node_type,
                });
                DiagramNodeKind::Item
            }
        };

        let badge = badge_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .map(str::trim)
            .unwrap_or("")
            .to_owned();

        let value = match value_col.map(|c| &row.cells[c]) {
            Some(Cell::Number(v)) if v.is_finite() => Some(*v),
            Some(Cell::Empty) | None => None,
            Some(_) => {
                diagnostics.push(DiagramDiagnostic {
                    kind: DiagramDiagnosticKind::InvalidCell,
                    row: Some(row.id),
                    column: binding.value,
                });
                None
            }
        };

        let link = match link_col.map(|c| &row.cells[c]) {
            Some(Cell::Link(url)) => match parse_link(url) {
                Ok(_) => Some(url.clone()),
                Err(_) => {
                    diagnostics.push(DiagramDiagnostic {
                        kind: DiagramDiagnosticKind::InvalidCell,
                        row: Some(row.id),
                        column: binding.link,
                    });
                    None
                }
            },
            Some(Cell::Empty) | None => None,
            Some(_) => {
                diagnostics.push(DiagramDiagnostic {
                    kind: DiagramDiagnosticKind::InvalidCell,
                    row: Some(row.id),
                    column: binding.link,
                });
                None
            }
        };

        let color = match color_col
            .and_then(|c| cell_text_str(&row.cells[c]))
            .map(str::trim)
        {
            None | Some("") => None,
            Some(hex) => match parse_hex_color(hex) {
                Some(parsed) => Some(parsed),
                None => {
                    diagnostics.push(DiagramDiagnostic {
                        kind: DiagramDiagnosticKind::InvalidColor,
                        row: Some(row.id),
                        column: binding.color,
                    });
                    None
                }
            },
        };

        nodes.push(DiagramNode {
            index,
            row_id: row.id,
            node_id: raw_id,
            parent_id,
            parent_index: None,
            children: Vec::new(),
            depth: 0,
            title,
            description,
            kind,
            badge,
            value,
            link,
            color,
        });
    }

    // Resolve parent links in table order.
    let mut raw_parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(pid) = &node.parent_id {
            if let Some(&target) = id_to_first_index.get(pid) {
                if target == idx {
                    diagnostics.push(DiagramDiagnostic {
                        kind: DiagramDiagnosticKind::CycleInHierarchy,
                        row: Some(node.row_id),
                        column: binding.parent_id,
                    });
                    has_structural_errors = true;
                } else {
                    raw_parent[idx] = Some(target);
                }
            } else {
                diagnostics.push(DiagramDiagnostic {
                    kind: DiagramDiagnosticKind::MissingParent,
                    row: Some(node.row_id),
                    column: binding.parent_id,
                });
            }
        }
    }

    // Detect and break cycles deterministically (first-in-table-order member promoted to root).
    let mut state = vec![0u8; nodes.len()]; // 0=unvisited, 1=visiting, 2=done
    for start in 0..nodes.len() {
        if state[start] != 0 {
            continue;
        }
        let mut chain: Vec<usize> = Vec::new();
        let mut cursor = Some(start);
        while let Some(curr) = cursor {
            if state[curr] == 2 {
                break;
            }
            if state[curr] == 1 {
                if let Some(pos) = chain.iter().position(|&n| n == curr) {
                    let cycle = &chain[pos..];
                    let break_node = *cycle.iter().min().expect("non-empty cycle");
                    raw_parent[break_node] = None;
                    diagnostics.push(DiagramDiagnostic {
                        kind: DiagramDiagnosticKind::CycleInHierarchy,
                        row: Some(nodes[break_node].row_id),
                        column: binding.parent_id,
                    });
                    has_structural_errors = true;
                }
                break;
            }
            state[curr] = 1;
            chain.push(curr);
            cursor = raw_parent[curr];
        }
        for n in chain {
            state[n] = 2;
        }
    }

    // Wire children preserving table order.
    let mut roots = Vec::new();
    for idx in 0..nodes.len() {
        if let Some(parent) = raw_parent[idx] {
            nodes[idx].parent_index = Some(parent);
            nodes[parent].children.push(idx);
        } else {
            roots.push(idx);
        }
    }

    // Compute depths and diagnose excessive depth.
    let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|&r| (r, 0)).collect();
    while let Some((idx, depth)) = stack.pop() {
        let clamped = depth.min(MAX_DIAGRAM_DEPTH);
        if depth >= MAX_DIAGRAM_DEPTH {
            diagnostics.push(DiagramDiagnostic {
                kind: DiagramDiagnosticKind::MaxDepthExceeded,
                row: Some(nodes[idx].row_id),
                column: binding.parent_id,
            });
        }
        nodes[idx].depth = clamped;
        for &child in nodes[idx].children.iter().rev() {
            stack.push((child, depth + 1));
        }
    }

    DiagramTree {
        nodes,
        roots,
        diagnostics,
        has_structural_errors,
    }
}

fn cell_text_str(cell: &Cell) -> Option<&str> {
    match cell {
        Cell::Text(s) => Some(s.as_str()),
        _ => None,
    }
}

pub fn parse_hex_color(input: &str) -> Option<Color> {
    let hex = input.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color::rgba(r, g, b, a))
        }
        _ => None,
    }
}

/// Validates that the diagram graph has unambiguous IDs and no cycles so
/// hierarchy-mutating operations cannot corrupt relationships.
pub fn validate_mutable_tree(
    table: &DataTable,
    binding: &DiagramBinding,
) -> Result<DiagramTree, String> {
    binding.validate(table)?;
    let tree = build_diagram_tree(table, binding);
    if tree.has_structural_errors {
        return Err(
            "Fix duplicate or empty Node IDs and hierarchy cycles in Edit data… before restructuring"
                .into(),
        );
    }
    Ok(tree)
}

/// Generates a fresh unique `N{k}` node ID not present in the bound `node_id` column.
pub fn next_unique_node_id(table: &DataTable, node_id_col: ColumnId) -> String {
    let existing: HashSet<String> = table
        .columns
        .iter()
        .position(|c| c.id == node_id_col)
        .map(|col_idx| {
            table
                .rows
                .iter()
                .filter_map(|row| cell_text_str(&row.cells[col_idx]))
                .map(|s| s.trim().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let mut n = table.rows.len().saturating_add(1);
    loop {
        let candidate = format!("N{n}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// Ensures an optional Text role column exists and is bound (creating it atomically if absent).
fn ensure_optional_text_column(
    table: &mut DataTable,
    bindings: &mut BTreeMap<String, Vec<ColumnId>>,
    role: &str,
    default_name: &str,
    alloc_column_id: &mut impl FnMut() -> ColumnId,
) -> Result<ColumnId, String> {
    if let Some(cols) = bindings.get(role) {
        if cols.len() != 1 {
            return Err(format!("diagram role {role} must bind exactly one column"));
        }
        let col_id = cols[0];
        let col = table
            .columns
            .iter()
            .find(|c| c.id == col_id)
            .ok_or_else(|| format!("diagram role {role} references missing column {col_id}"))?;
        if col.kind != ColumnKind::Text {
            return Err(format!("diagram role {role} must use Text"));
        }
        return Ok(col_id);
    }
    let col_id = alloc_column_id();
    let insert_at = table.columns.len();
    table.insert_column(
        insert_at,
        Column::new(col_id, default_name, ColumnKind::Text),
        Cell::Empty,
    )?;
    bindings.insert(role.into(), vec![col_id]);
    Ok(col_id)
}

/// Updates one field of a diagram part (row) by role name. Works even if hierarchy has diagnostics.
pub fn set_part_field(
    table: &mut DataTable,
    bindings: &mut BTreeMap<String, Vec<ColumnId>>,
    row_id: RowId,
    role: &str,
    value: Cell,
    alloc_column_id: &mut impl FnMut() -> ColumnId,
) -> Result<(), String> {
    if role == NODE_ID_ROLE {
        let Cell::Text(new_id) = value else {
            return Err("node_id must be text".into());
        };
        let binding = DiagramBinding::from_smart_object(&SmartObjectRef {
            table: table.id,
            view: crate::smart_object::SmartViewRef {
                package: "thinoda.smart".into(),
                definition: "diagram.temp".into(),
                definition_hash: "0".repeat(64),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: bindings.clone(),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: crate::smart_object::SeriesOrientation::Columns,
        })?;
        return rename_node_id(table, &binding, row_id, &new_id);
    }
    let col_id = match role {
        TITLE_ROLE => bindings
            .get(TITLE_ROLE)
            .and_then(|c| c.first().copied())
            .ok_or_else(|| "diagram role title is not bound".to_owned())?,
        DESCRIPTION_ROLE => ensure_optional_text_column(
            table,
            bindings,
            DESCRIPTION_ROLE,
            "Description",
            alloc_column_id,
        )?,
        NODE_TYPE_ROLE => {
            ensure_optional_text_column(table, bindings, NODE_TYPE_ROLE, "Type", alloc_column_id)?
        }
        BADGE_ROLE => {
            ensure_optional_text_column(table, bindings, BADGE_ROLE, "Badge", alloc_column_id)?
        }
        COLOR_ROLE => {
            ensure_optional_text_column(table, bindings, COLOR_ROLE, "Color", alloc_column_id)?
        }
        PARENT_ID_ROLE => ensure_optional_text_column(
            table,
            bindings,
            PARENT_ID_ROLE,
            "Parent ID",
            alloc_column_id,
        )?,
        VALUE_ROLE | LINK_ROLE => bindings
            .get(role)
            .and_then(|c| c.first().copied())
            .ok_or_else(|| format!("diagram role {role} is not bound"))?,
        _ => return Err(format!("unknown diagram role {role}")),
    };
    table.set_cell(row_id, col_id, value)
}

/// Atomically renames a node's `node_id` and updates every `parent_id` referencing it.
pub fn rename_node_id(
    table: &mut DataTable,
    binding: &DiagramBinding,
    row_id: RowId,
    new_id_raw: &str,
) -> Result<(), String> {
    binding.validate(table)?;
    let new_id = new_id_raw.trim();
    if new_id.is_empty() || new_id.chars().count() > MAX_NODE_ID_CHARS {
        return Err(format!(
            "Node ID must be 1 to {MAX_NODE_ID_CHARS} characters"
        ));
    }
    let node_col = table
        .columns
        .iter()
        .position(|c| c.id == binding.node_id)
        .ok_or("node_id column missing")?;
    let parent_col = binding
        .parent_id
        .and_then(|id| table.columns.iter().position(|c| c.id == id));

    let target_idx = table
        .rows
        .iter()
        .position(|r| r.id == row_id)
        .ok_or("target node row not found")?;
    let old_id = cell_text_str(&table.rows[target_idx].cells[node_col])
        .unwrap_or("")
        .trim()
        .to_owned();
    if old_id == new_id {
        return Ok(());
    }
    // Reject if new_id already exists on another row.
    if table.rows.iter().enumerate().any(|(idx, r)| {
        idx != target_idx && cell_text_str(&r.cells[node_col]).is_some_and(|s| s.trim() == new_id)
    }) {
        return Err(format!("duplicate Node ID '{new_id}'"));
    }
    // Cascade parent_id references only when old_id was non-empty and unique.
    let old_id_unique = !old_id.is_empty()
        && table
            .rows
            .iter()
            .filter(|r| cell_text_str(&r.cells[node_col]).is_some_and(|s| s.trim() == old_id))
            .count()
            == 1;

    let mut candidate = table.clone();
    candidate.rows[target_idx].cells[node_col] = Cell::Text(new_id.to_owned());
    if old_id_unique && let Some(pcol) = parent_col {
        for row in &mut candidate.rows {
            if cell_text_str(&row.cells[pcol]).is_some_and(|s| s.trim() == old_id) {
                row.cells[pcol] = Cell::Text(new_id.to_owned());
            }
        }
    }
    candidate.revision = candidate
        .revision
        .checked_add(1)
        .ok_or("data table revision is exhausted")?;
    candidate.validate()?;
    *table = candidate;
    Ok(())
}

/// Pure helper used by Data Dialog draft edits: when a user edits a `node_id` cell
/// directly in the table, cascade-update `parent_id` cells if the old ID was unique.
pub fn cascade_parent_id_rename(
    table: &mut DataTable,
    binding: &DiagramBinding,
    old_id: &str,
    new_id: &str,
) {
    let old_trimmed = old_id.trim();
    let new_trimmed = new_id.trim();
    if old_trimmed.is_empty() || new_trimmed.is_empty() || old_trimmed == new_trimmed {
        return;
    }
    let Some(node_col) = table.columns.iter().position(|c| c.id == binding.node_id) else {
        return;
    };
    let Some(parent_col) = binding
        .parent_id
        .and_then(|id| table.columns.iter().position(|c| c.id == id))
    else {
        return;
    };
    // Only cascade if no other row still holds `old_trimmed` (so it was uniquely owned).
    let still_owned = table
        .rows
        .iter()
        .any(|r| cell_text_str(&r.cells[node_col]).is_some_and(|s| s.trim() == old_trimmed));
    if still_owned {
        return;
    }
    for row in &mut table.rows {
        if cell_text_str(&row.cells[parent_col]).is_some_and(|s| s.trim() == old_trimmed) {
            row.cells[parent_col] = Cell::Text(new_trimmed.to_owned());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddNodePosition {
    After,
    Before,
    Child,
    Assistant,
}

/// Inserts a new diagram node relative to `anchor_row` (or appends a root if `anchor_row` is None).
/// Returns the newly created `RowId`.
pub fn add_diagram_node(
    table: &mut DataTable,
    bindings: &mut BTreeMap<String, Vec<ColumnId>>,
    anchor_row: Option<RowId>,
    position: AddNodePosition,
    default_title: &str,
    alloc_column_id: &mut impl FnMut() -> ColumnId,
    alloc_row_id: &mut impl FnMut() -> RowId,
) -> Result<RowId, String> {
    if table.rows.len() >= MAX_DIAGRAM_NODES {
        return Err(format!(
            "SmartArt diagram exceeds the {MAX_DIAGRAM_NODES}-item limit"
        ));
    }
    if matches!(
        position,
        AddNodePosition::Child | AddNodePosition::Assistant
    ) {
        ensure_optional_text_column(
            table,
            bindings,
            PARENT_ID_ROLE,
            "Parent ID",
            alloc_column_id,
        )?;
    }
    if position == AddNodePosition::Assistant {
        ensure_optional_text_column(table, bindings, NODE_TYPE_ROLE, "Type", alloc_column_id)?;
    }
    let binding = binding_from_map(table.id, bindings)?;
    let tree = validate_mutable_tree(table, &binding)?;

    let (insert_at, parent_id_value, node_type_value) = match anchor_row {
        None => (table.rows.len(), None, None),
        Some(row_id) => {
            let idx = tree
                .index_of_row(row_id)
                .ok_or("selected diagram part no longer exists")?;
            let node = &tree.nodes[idx];
            match position {
                AddNodePosition::Before => (idx, node.parent_id.clone(), None),
                AddNodePosition::After => {
                    let descendants = tree.descendants_of(idx);
                    let last_idx = table
                        .rows
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(_, r)| descendants.contains(&r.id))
                        .map_or(idx, |(i, _)| i);
                    (last_idx + 1, node.parent_id.clone(), None)
                }
                AddNodePosition::Child => {
                    if node.depth + 1 >= MAX_DIAGRAM_DEPTH {
                        return Err(format!(
                            "SmartArt hierarchy cannot exceed depth {MAX_DIAGRAM_DEPTH}"
                        ));
                    }
                    let descendants = tree.descendants_of(idx);
                    let last_idx = table
                        .rows
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(_, r)| descendants.contains(&r.id))
                        .map_or(idx, |(i, _)| i);
                    (last_idx + 1, Some(node.node_id.clone()), None)
                }
                AddNodePosition::Assistant => {
                    if node.depth + 1 >= MAX_DIAGRAM_DEPTH {
                        return Err(format!(
                            "SmartArt hierarchy cannot exceed depth {MAX_DIAGRAM_DEPTH}"
                        ));
                    }
                    let descendants = tree.descendants_of(idx);
                    let last_idx = table
                        .rows
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(_, r)| descendants.contains(&r.id))
                        .map_or(idx, |(i, _)| i);
                    (
                        last_idx + 1,
                        Some(node.node_id.clone()),
                        Some("assistant".to_owned()),
                    )
                }
            }
        }
    };

    let new_node_id = next_unique_node_id(table, binding.node_id);
    let new_row_id = alloc_row_id();
    let mut cells = vec![Cell::Empty; table.columns.len()];
    for (col_idx, col) in table.columns.iter().enumerate() {
        if col.id == binding.node_id {
            cells[col_idx] = Cell::Text(new_node_id.clone());
        } else if Some(col.id) == binding.parent_id {
            if let Some(pid) = &parent_id_value {
                cells[col_idx] = Cell::Text(pid.clone());
            }
        } else if col.id == binding.title {
            cells[col_idx] = Cell::Text(default_title.to_owned());
        } else if Some(col.id) == binding.node_type {
            if let Some(kind) = &node_type_value {
                cells[col_idx] = Cell::Text(kind.clone());
            } else {
                cells[col_idx] = Cell::Text("item".into());
            }
        }
    }
    table.insert_row(insert_at, Row::new(new_row_id, cells))?;
    Ok(new_row_id)
}

/// Deletes `row_id` and reparents its direct children to the deleted node's parent
/// (matching PowerPoint SmartArt's Delete behavior). Returns the suggested next active `RowId`.
pub fn delete_diagram_node(
    table: &mut DataTable,
    bindings: &BTreeMap<String, Vec<ColumnId>>,
    row_id: RowId,
) -> Result<Option<RowId>, String> {
    let binding = binding_from_map(table.id, bindings)?;
    let tree = validate_mutable_tree(table, &binding)?;
    let idx = tree
        .index_of_row(row_id)
        .ok_or("selected diagram part no longer exists")?;
    let target = &tree.nodes[idx];
    let replacement_parent = target.parent_id.clone();
    let target_children = target.children.clone();

    let next_selection = if let Some(&first_child) = target_children.first() {
        Some(tree.nodes[first_child].row_id)
    } else if idx + 1 < table.rows.len() {
        Some(table.rows[idx + 1].id)
    } else if idx > 0 {
        Some(table.rows[idx - 1].id)
    } else {
        None
    };

    let mut candidate = table.clone();
    if !target_children.is_empty() {
        let pcol = binding
            .parent_id
            .and_then(|id| candidate.columns.iter().position(|c| c.id == id))
            .ok_or("parent_id column missing")?;
        for child_idx in target_children {
            let child_row_id = tree.nodes[child_idx].row_id;
            if let Some(row) = candidate.rows.iter_mut().find(|r| r.id == child_row_id) {
                row.cells[pcol] = match &replacement_parent {
                    Some(pid) => Cell::Text(pid.clone()),
                    None => Cell::Empty,
                };
            }
        }
    }
    candidate.rows.remove(idx);
    candidate.revision = candidate
        .revision
        .checked_add(1)
        .ok_or("data table revision is exhausted")?;
    candidate.validate()?;
    *table = candidate;
    Ok(next_selection)
}

/// Promotes `row_id` one level up (sets its `parent_id` to its grandparent's `node_id`
/// and places its subtree after its former parent's subtree).
pub fn promote_diagram_node(
    table: &mut DataTable,
    bindings: &mut BTreeMap<String, Vec<ColumnId>>,
    row_id: RowId,
) -> Result<bool, String> {
    let binding = binding_from_map(table.id, bindings)?;
    let tree = validate_mutable_tree(table, &binding)?;
    let idx = tree
        .index_of_row(row_id)
        .ok_or("selected diagram part no longer exists")?;
    let Some(parent_idx) = tree.nodes[idx].parent_index else {
        return Ok(false); // Already root.
    };
    let grandparent_id = tree.nodes[parent_idx].parent_id.clone();
    let pcol = binding
        .parent_id
        .and_then(|id| table.columns.iter().position(|c| c.id == id))
        .ok_or("parent_id column missing")?;

    let moving = tree.descendants_of(idx);
    let parent_subtree = tree.descendants_of(parent_idx);

    let mut candidate = table.clone();
    candidate.rows[idx].cells[pcol] = match grandparent_id {
        Some(pid) => Cell::Text(pid),
        None => Cell::Empty,
    };

    // Reorder so the promoted subtree sits immediately after its former parent's remaining subtree.
    let moving_rows: Vec<RowId> = candidate
        .rows
        .iter()
        .filter(|r| moving.contains(&r.id))
        .map(|r| r.id)
        .collect();
    let remaining_rows: Vec<RowId> = candidate
        .rows
        .iter()
        .filter(|r| !moving.contains(&r.id))
        .map(|r| r.id)
        .collect();
    let insert_after = remaining_rows
        .iter()
        .rposition(|id| parent_subtree.contains(id))
        .map_or(remaining_rows.len(), |pos| pos + 1);
    let mut permutation = Vec::with_capacity(candidate.rows.len());
    permutation.extend_from_slice(&remaining_rows[..insert_after]);
    permutation.extend_from_slice(&moving_rows);
    permutation.extend_from_slice(&remaining_rows[insert_after..]);

    candidate.reorder_rows(&permutation)?;
    if candidate.revision == table.revision {
        candidate.revision = candidate
            .revision
            .checked_add(1)
            .ok_or("data table revision is exhausted")?;
    }
    candidate.validate()?;
    *table = candidate;
    Ok(true)
}

/// Demotes `row_id` to become the last child of its immediately preceding sibling.
pub fn demote_diagram_node(
    table: &mut DataTable,
    bindings: &mut BTreeMap<String, Vec<ColumnId>>,
    row_id: RowId,
    alloc_column_id: &mut impl FnMut() -> ColumnId,
) -> Result<bool, String> {
    let pcol_id = ensure_optional_text_column(
        table,
        bindings,
        PARENT_ID_ROLE,
        "Parent ID",
        alloc_column_id,
    )?;
    let binding = binding_from_map(table.id, bindings)?;
    let tree = validate_mutable_tree(table, &binding)?;
    let idx = tree
        .index_of_row(row_id)
        .ok_or("selected diagram part no longer exists")?;
    let siblings: &[usize] = match tree.nodes[idx].parent_index {
        Some(p) => &tree.nodes[p].children,
        None => &tree.roots,
    };
    let pos = siblings
        .iter()
        .position(|&s| s == idx)
        .ok_or("node not found in sibling list")?;
    if pos == 0 {
        return Ok(false); // First sibling cannot be demoted.
    }
    let prev_sibling = siblings[pos - 1];
    // Verify depth cap for deepest descendant of `idx`.
    let max_sub_depth = subtree_max_relative_depth(&tree, idx);
    if tree.nodes[prev_sibling].depth + 1 + max_sub_depth >= MAX_DIAGRAM_DEPTH {
        return Err(format!(
            "SmartArt hierarchy cannot exceed depth {MAX_DIAGRAM_DEPTH}"
        ));
    }
    let new_parent_id = tree.nodes[prev_sibling].node_id.clone();
    let pcol = table
        .columns
        .iter()
        .position(|c| c.id == pcol_id)
        .ok_or("parent_id column missing")?;

    let mut candidate = table.clone();
    candidate.rows[idx].cells[pcol] = Cell::Text(new_parent_id);
    candidate.revision = candidate
        .revision
        .checked_add(1)
        .ok_or("data table revision is exhausted")?;
    candidate.validate()?;
    *table = candidate;
    Ok(true)
}

fn subtree_max_relative_depth(tree: &DiagramTree, idx: usize) -> usize {
    tree.nodes[idx]
        .children
        .iter()
        .map(|&child| 1 + subtree_max_relative_depth(tree, child))
        .max()
        .unwrap_or(0)
}

/// Moves `row_id` (along with all its descendants, even when non-contiguous in table order)
/// earlier (`delta = -1`) or later (`delta = 1`) among its siblings.
pub fn move_diagram_sibling(
    table: &mut DataTable,
    bindings: &BTreeMap<String, Vec<ColumnId>>,
    row_id: RowId,
    earlier: bool,
) -> Result<bool, String> {
    let binding = binding_from_map(table.id, bindings)?;
    let tree = validate_mutable_tree(table, &binding)?;
    let idx = tree
        .index_of_row(row_id)
        .ok_or("selected diagram part no longer exists")?;
    let siblings: &[usize] = match tree.nodes[idx].parent_index {
        Some(p) => &tree.nodes[p].children,
        None => &tree.roots,
    };
    let pos = siblings
        .iter()
        .position(|&s| s == idx)
        .ok_or("node not found in sibling list")?;
    let neighbor_idx = if earlier {
        if pos == 0 {
            return Ok(false);
        }
        siblings[pos - 1]
    } else {
        if pos + 1 >= siblings.len() {
            return Ok(false);
        }
        siblings[pos + 1]
    };

    let moving = tree.descendants_of(idx);
    let neighbor = tree.descendants_of(neighbor_idx);
    let moving_rows: Vec<RowId> = table
        .rows
        .iter()
        .filter(|r| moving.contains(&r.id))
        .map(|r| r.id)
        .collect();
    let remaining_rows: Vec<RowId> = table
        .rows
        .iter()
        .filter(|r| !moving.contains(&r.id))
        .map(|r| r.id)
        .collect();
    let insert_pos = if earlier {
        remaining_rows
            .iter()
            .position(|id| neighbor.contains(id))
            .unwrap_or(0)
    } else {
        // Place after the neighbor and its contiguous descendant prefix so interleaved
        // descendants placed after later siblings never cause the moved node to leapfrog them.
        let neighbor_root_id = tree.nodes[neighbor_idx].row_id;
        let start = remaining_rows
            .iter()
            .position(|id| *id == neighbor_root_id)
            .unwrap_or(remaining_rows.len());
        let mut pos = (start + 1).min(remaining_rows.len());
        while pos < remaining_rows.len() && neighbor.contains(&remaining_rows[pos]) {
            pos += 1;
        }
        pos
    };
    let mut permutation = Vec::with_capacity(table.rows.len());
    permutation.extend_from_slice(&remaining_rows[..insert_pos]);
    permutation.extend_from_slice(&moving_rows);
    permutation.extend_from_slice(&remaining_rows[insert_pos..]);

    table.reorder_rows(&permutation)?;
    Ok(true)
}

fn binding_from_map(
    table_id: crate::data_table::DataTableId,
    bindings: &BTreeMap<String, Vec<ColumnId>>,
) -> Result<DiagramBinding, String> {
    DiagramBinding::from_smart_object(&SmartObjectRef {
        table: table_id,
        view: crate::smart_object::SmartViewRef {
            package: "thinoda.smart".into(),
            definition: "diagram.temp".into(),
            definition_hash: "0".repeat(64),
            package_resource: None,
        },
        edit_revision: 0,
        bindings: bindings.clone(),
        elements: BTreeMap::new(),
        options: BTreeMap::new(),
        series_orientation: crate::smart_object::SeriesOrientation::Columns,
    })
}

/// Builds a starter `DataTable` + canonical `bindings` for a given `DiagramStarterPreset`.
pub fn starter_diagram_table(
    table_id: crate::data_table::DataTableId,
    preset: DiagramStarterPreset,
    mut alloc_column_id: impl FnMut() -> ColumnId,
    mut alloc_row_id: impl FnMut() -> RowId,
) -> (DataTable, BTreeMap<String, Vec<ColumnId>>) {
    let mut table = DataTable::new(table_id);
    let node_id = alloc_column_id();
    let parent_id = alloc_column_id();
    let title = alloc_column_id();
    let description = alloc_column_id();
    let node_type = alloc_column_id();
    let badge = alloc_column_id();
    let value = alloc_column_id();
    let link = alloc_column_id();
    let color = alloc_column_id();

    table.columns = vec![
        Column::new(node_id, "Node ID", ColumnKind::Text),
        Column::new(parent_id, "Parent ID", ColumnKind::Text),
        Column::new(title, "Title", ColumnKind::Text),
        Column::new(description, "Description", ColumnKind::Text),
        Column::new(node_type, "Type", ColumnKind::Text),
        Column::new(badge, "Badge", ColumnKind::Text),
        Column::new(value, "Value", ColumnKind::Number),
        Column::new(link, "Link", ColumnKind::Link),
        Column::new(color, "Color", ColumnKind::Text),
    ];

    type SeedRow = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        Option<f64>,
    );
    // (id, parent, title, description, type, badge, value)
    let seed: Vec<SeedRow> = match preset {
        DiagramStarterPreset::List => vec![
            (
                "N1",
                "",
                "Research",
                "Gather user insights",
                "item",
                "01",
                None,
            ),
            ("N2", "", "Design", "Sketch key flows", "item", "02", None),
            (
                "N3",
                "",
                "Build",
                "Implement core features",
                "item",
                "03",
                None,
            ),
            (
                "N4",
                "",
                "Launch",
                "Ship and measure impact",
                "item",
                "04",
                None,
            ),
        ],
        DiagramStarterPreset::GroupedList => vec![
            ("N1", "", "Goals", "Primary objectives", "item", "01", None),
            ("N2", "N1", "Clarity", "Shared vision", "item", "", None),
            ("N3", "N1", "Speed", "Fast feedback loops", "item", "", None),
            (
                "N4",
                "",
                "Execution",
                "Delivery milestones",
                "item",
                "02",
                None,
            ),
            ("N5", "N4", "Scope", "Focused releases", "item", "", None),
            ("N6", "N4", "Quality", "Automated checks", "item", "", None),
            (
                "N7",
                "",
                "Outcomes",
                "Measurable results",
                "item",
                "03",
                None,
            ),
            ("N8", "N7", "Adoption", "Active teams", "item", "", None),
        ],
        DiagramStarterPreset::Process => vec![
            (
                "N1",
                "",
                "Discover",
                "Identify the problem",
                "item",
                "1",
                None,
            ),
            ("N2", "", "Define", "Scope requirements", "item", "2", None),
            ("N3", "", "Develop", "Build and iterate", "item", "3", None),
            ("N4", "", "Deliver", "Release and review", "item", "4", None),
        ],
        DiagramStarterPreset::DetailedProcess => vec![
            ("N1", "", "Phase 1", "Discovery", "item", "1", None),
            (
                "N2",
                "N1",
                "Interviews",
                "Talk with users",
                "item",
                "",
                None,
            ),
            (
                "N3",
                "N1",
                "Audit",
                "Review current workflow",
                "item",
                "",
                None,
            ),
            ("N4", "", "Phase 2", "Prototype", "item", "2", None),
            (
                "N5",
                "N4",
                "Wireframes",
                "Explore options",
                "item",
                "",
                None,
            ),
            (
                "N6",
                "N4",
                "Validation",
                "Test with peers",
                "item",
                "",
                None,
            ),
            ("N7", "", "Phase 3", "Release", "item", "3", None),
            ("N8", "N7", "Rollout", "Monitor telemetry", "item", "", None),
        ],
        DiagramStarterPreset::Cycle => vec![
            ("N1", "", "Plan", "Set clear targets", "item", "1", None),
            ("N2", "", "Do", "Execute the change", "item", "2", None),
            ("N3", "", "Check", "Measure outcomes", "item", "3", None),
            ("N4", "", "Act", "Standardize and refine", "item", "4", None),
        ],
        DiagramStarterPreset::Hierarchy => vec![
            (
                "N1",
                "",
                "Alex Rivera",
                "Chief Executive",
                "item",
                "AR",
                None,
            ),
            (
                "N2",
                "N1",
                "Samira Chen",
                "Chief of Staff",
                "assistant",
                "SC",
                None,
            ),
            (
                "N3",
                "N1",
                "Jordan Patel",
                "VP Engineering",
                "item",
                "JP",
                None,
            ),
            ("N4", "N1", "Taylor Brooks", "VP Design", "item", "TB", None),
            (
                "N5",
                "N3",
                "Platform",
                "Core infrastructure",
                "item",
                "PL",
                None,
            ),
            ("N6", "N3", "Product", "User features", "item", "PR", None),
        ],
        DiagramStarterPreset::Venn => vec![
            (
                "N1",
                "",
                "Desirability",
                "What users need",
                "item",
                "A",
                None,
            ),
            (
                "N2",
                "",
                "Feasibility",
                "What tech enables",
                "item",
                "B",
                None,
            ),
            (
                "N3",
                "",
                "Viability",
                "What sustains growth",
                "item",
                "C",
                None,
            ),
        ],
        DiagramStarterPreset::Radial => vec![
            (
                "N1",
                "",
                "Core Strategy",
                "Central focus",
                "item",
                "★",
                None,
            ),
            (
                "N2",
                "N1",
                "Customers",
                "Retention and trust",
                "item",
                "1",
                None,
            ),
            ("N3", "N1", "Product", "Reliable craft", "item", "2", None),
            ("N4", "N1", "Partners", "Ecosystem reach", "item", "3", None),
            (
                "N5",
                "N1",
                "Operations",
                "Efficient scale",
                "item",
                "4",
                None,
            ),
        ],
        DiagramStarterPreset::Target => vec![
            ("N1", "", "Core", "Essential capability", "item", "1", None),
            (
                "N2",
                "",
                "Workflow",
                "Daily collaboration",
                "item",
                "2",
                None,
            ),
            (
                "N3",
                "",
                "Ecosystem",
                "External integrations",
                "item",
                "3",
                None,
            ),
        ],
        DiagramStarterPreset::Funnel => vec![
            (
                "N1",
                "",
                "Awareness",
                "Initial visitors",
                "item",
                "1",
                Some(1000.0),
            ),
            (
                "N2",
                "",
                "Consideration",
                "Active evaluators",
                "item",
                "2",
                Some(420.0),
            ),
            (
                "N3",
                "",
                "Trial",
                "Hands-on teams",
                "item",
                "3",
                Some(180.0),
            ),
            (
                "N4",
                "",
                "Adoption",
                "Long-term customers",
                "item",
                "4",
                Some(75.0),
            ),
        ],
        DiagramStarterPreset::Balance => vec![
            (
                "N1",
                "",
                "Benefits",
                "High impact gains",
                "item",
                "+",
                Some(70.0),
            ),
            (
                "N2",
                "N1",
                "Faster workflow",
                "Saves hours weekly",
                "item",
                "",
                None,
            ),
            (
                "N3",
                "N1",
                "Higher clarity",
                "Shared visual model",
                "item",
                "",
                None,
            ),
            (
                "N4",
                "",
                "Costs",
                "Effort and risk",
                "item",
                "−",
                Some(45.0),
            ),
            (
                "N5",
                "N4",
                "Onboarding",
                "Short learning curve",
                "item",
                "",
                None,
            ),
            ("N6", "N4", "Migration", "One-time setup", "item", "", None),
        ],
        DiagramStarterPreset::Equation => vec![
            ("N1", "", "Data", "Structured source", "item", "+", None),
            ("N2", "", "Layout", "Visual clarity", "item", "=", None),
            ("N3", "", "Insight", "Faster decisions", "item", "★", None),
        ],
        DiagramStarterPreset::Matrix => vec![
            (
                "N1",
                "",
                "Quick Wins",
                "High impact, low effort",
                "item",
                "Q1",
                None,
            ),
            (
                "N2",
                "",
                "Major Projects",
                "High impact, high effort",
                "item",
                "Q2",
                None,
            ),
            (
                "N3",
                "",
                "Fill-Ins",
                "Low impact, low effort",
                "item",
                "Q3",
                None,
            ),
            (
                "N4",
                "",
                "Reconsider",
                "Low impact, high effort",
                "item",
                "Q4",
                None,
            ),
        ],
        DiagramStarterPreset::TitledMatrix => vec![
            (
                "N1",
                "",
                "Priorities",
                "Impact vs. effort",
                "item",
                "★",
                None,
            ),
            (
                "N2",
                "",
                "Quick Wins",
                "High impact, low effort",
                "item",
                "Q1",
                None,
            ),
            (
                "N3",
                "",
                "Major Projects",
                "High impact, high effort",
                "item",
                "Q2",
                None,
            ),
            (
                "N4",
                "",
                "Fill-Ins",
                "Low impact, low effort",
                "item",
                "Q3",
                None,
            ),
            (
                "N5",
                "",
                "Reconsider",
                "Low impact, high effort",
                "item",
                "Q4",
                None,
            ),
        ],
        DiagramStarterPreset::Pyramid => vec![
            ("N1", "", "Vision", "Long-term purpose", "item", "1", None),
            (
                "N2",
                "",
                "Strategy",
                "Key bets and priorities",
                "item",
                "2",
                None,
            ),
            (
                "N3",
                "",
                "Execution",
                "Quarterly milestones",
                "item",
                "3",
                None,
            ),
            (
                "N4",
                "",
                "Foundation",
                "Team, culture, tooling",
                "item",
                "4",
                None,
            ),
        ],
        DiagramStarterPreset::Picture => vec![
            (
                "N1",
                "",
                "Concept",
                "Visual storytelling block",
                "item",
                "IMG",
                None,
            ),
            (
                "N2",
                "",
                "Design",
                "Structured media caption",
                "item",
                "IMG",
                None,
            ),
            (
                "N3",
                "",
                "Showcase",
                "Clean highlighted card",
                "item",
                "IMG",
                None,
            ),
        ],
        DiagramStarterPreset::Sequence => vec![
            (
                "N1",
                "",
                "Kickoff",
                "Align goals and team",
                "item",
                "01",
                None,
            ),
            (
                "N2",
                "",
                "Milestone",
                "Complete first draft",
                "item",
                "02",
                None,
            ),
            ("N3", "", "Review", "Collect feedback", "item", "03", None),
            ("N4", "", "Launch", "Go live smoothly", "item", "04", None),
        ],
        DiagramStarterPreset::Team => vec![
            ("N1", "", "Alex Rivera", "Product Lead", "item", "AR", None),
            (
                "N2",
                "",
                "Samira Chen",
                "Design Systems",
                "item",
                "SC",
                None,
            ),
            (
                "N3",
                "",
                "Jordan Patel",
                "Staff Engineer",
                "item",
                "JP",
                None,
            ),
            (
                "N4",
                "",
                "Taylor Brooks",
                "User Research",
                "item",
                "TB",
                None,
            ),
        ],
        DiagramStarterPreset::Card => vec![
            (
                "N1",
                "",
                "Key Takeaway",
                "Clear action oriented summary.",
                "item",
                "01",
                None,
            ),
            (
                "N2",
                "",
                "Core Evidence",
                "Backed by live structured data.",
                "item",
                "02",
                None,
            ),
            (
                "N3",
                "",
                "Next Step",
                "Review and iterate together.",
                "item",
                "03",
                None,
            ),
        ],
    };

    table.rows = seed
        .into_iter()
        .map(|(nid, pid, ttl, desc, kind, bdg, val)| {
            Row::new(
                alloc_row_id(),
                vec![
                    Cell::Text(nid.into()),
                    if pid.is_empty() {
                        Cell::Empty
                    } else {
                        Cell::Text(pid.into())
                    },
                    Cell::Text(ttl.into()),
                    if desc.is_empty() {
                        Cell::Empty
                    } else {
                        Cell::Text(desc.into())
                    },
                    Cell::Text(kind.into()),
                    if bdg.is_empty() {
                        Cell::Empty
                    } else {
                        Cell::Text(bdg.into())
                    },
                    val.map_or(Cell::Empty, Cell::Number),
                    Cell::Empty,
                    Cell::Empty,
                ],
            )
        })
        .collect();

    let mut bindings = BTreeMap::new();
    for (role, col) in [
        (NODE_ID_ROLE, node_id),
        (PARENT_ID_ROLE, parent_id),
        (TITLE_ROLE, title),
        (DESCRIPTION_ROLE, description),
        (NODE_TYPE_ROLE, node_type),
        (BADGE_ROLE, badge),
        (VALUE_ROLE, value),
        (LINK_ROLE, link),
        (COLOR_ROLE, color),
    ] {
        bindings.insert(role.into(), vec![col]);
    }
    (table, bindings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_table::DataTableId;

    fn make_ids() -> (impl FnMut() -> ColumnId, impl FnMut() -> RowId) {
        let mut next_col = 1u64;
        let mut next_row = 100u64;
        (
            move || {
                let id = ColumnId(next_col);
                next_col += 1;
                id
            },
            move || {
                let id = RowId(next_row);
                next_row += 1;
                id
            },
        )
    }

    #[test]
    fn tree_handles_cycles_duplicates_and_missing_parents_deterministically() {
        let (mut alloc_col, mut alloc_row) = make_ids();
        let (mut table, bindings) = starter_diagram_table(
            DataTableId(1),
            DiagramStarterPreset::List,
            &mut alloc_col,
            &mut alloc_row,
        );
        let binding = binding_from_map(table.id, &bindings).unwrap();
        // Create a 2-node cycle N1 <-> N2, a missing parent on N3, and duplicate N4 == N1.
        table
            .set_cell(
                table.rows[0].id,
                binding.parent_id.unwrap(),
                Cell::Text("N2".into()),
            )
            .unwrap();
        table
            .set_cell(
                table.rows[1].id,
                binding.parent_id.unwrap(),
                Cell::Text("N1".into()),
            )
            .unwrap();
        table
            .set_cell(
                table.rows[2].id,
                binding.parent_id.unwrap(),
                Cell::Text("NOPE".into()),
            )
            .unwrap();
        table
            .set_cell(table.rows[3].id, binding.node_id, Cell::Text("N1".into()))
            .unwrap();

        let tree = build_diagram_tree(&table, &binding);
        assert!(tree.has_structural_errors);
        assert!(
            tree.diagnostics
                .iter()
                .any(|d| d.kind == DiagramDiagnosticKind::CycleInHierarchy)
        );
        assert!(
            tree.diagnostics
                .iter()
                .any(|d| d.kind == DiagramDiagnosticKind::MissingParent)
        );
        assert!(
            tree.diagnostics
                .iter()
                .any(|d| d.kind == DiagramDiagnosticKind::DuplicateNodeId)
        );
        // Cycle broken deterministically: N1 (index 0) becomes root, N2 is its child.
        assert!(tree.roots.contains(&0));
        assert_eq!(tree.nodes[1].parent_index, Some(0));
        // Structural mutation must be gated and rejected safely.
        assert!(validate_mutable_tree(&table, &binding).is_err());
    }

    #[test]
    fn delete_node_reparents_children_like_powerpoint() {
        let (mut alloc_col, mut alloc_row) = make_ids();
        let (mut table, bindings) = starter_diagram_table(
            DataTableId(1),
            DiagramStarterPreset::Hierarchy,
            &mut alloc_col,
            &mut alloc_row,
        );
        // Row 2 is N3 ("Jordan Patel", parent N1), with children N5 and N6.
        let n3_row = table.rows[2].id;
        let n5_row = table.rows[4].id;
        let n6_row = table.rows[5].id;
        let next = delete_diagram_node(&mut table, &bindings, n3_row).unwrap();
        assert_eq!(next, Some(n5_row));
        assert_eq!(table.rows.len(), 5);
        let binding = binding_from_map(table.id, &bindings).unwrap();
        let tree = build_diagram_tree(&table, &binding);
        assert!(!tree.has_structural_errors);
        let n5 = &tree.nodes[tree.index_of_row(n5_row).unwrap()];
        let n6 = &tree.nodes[tree.index_of_row(n6_row).unwrap()];
        assert_eq!(n5.parent_id.as_deref(), Some("N1"));
        assert_eq!(n6.parent_id.as_deref(), Some("N1"));
    }

    #[test]
    fn move_sibling_preserves_interleaved_non_contiguous_descendants() {
        let (mut alloc_col, mut alloc_row) = make_ids();
        let (mut table, bindings) = starter_diagram_table(
            DataTableId(1),
            DiagramStarterPreset::GroupedList,
            &mut alloc_col,
            &mut alloc_row,
        );
        // GroupedList starts: [N1, N2(->N1), N3(->N1), N4, N5(->N4), N6(->N4), N7, N8(->N7)]
        // Manually interleave N2 after N4: [N1, N3, N4, N2, N5, N6, N7, N8]
        let ids: Vec<RowId> = table.rows.iter().map(|r| r.id).collect();
        table
            .reorder_rows(&[
                ids[0], ids[2], ids[3], ids[1], ids[4], ids[5], ids[6], ids[7],
            ])
            .unwrap();
        // Move N1 later (past N4): N1 and BOTH of its children (N3, N2) must move cleanly after N4's subtree.
        assert!(move_diagram_sibling(&mut table, &bindings, ids[0], false).unwrap());
        let after: Vec<RowId> = table.rows.iter().map(|r| r.id).collect();
        assert_eq!(
            after,
            vec![
                ids[3], ids[4], ids[5], ids[0], ids[2], ids[1], ids[6], ids[7]
            ]
        );
    }

    #[test]
    fn promote_demote_and_rename_node_id_keep_hierarchy_valid() {
        let (mut alloc_col, mut alloc_row) = make_ids();
        let (mut table, mut bindings) = starter_diagram_table(
            DataTableId(1),
            DiagramStarterPreset::Process,
            &mut alloc_col,
            &mut alloc_row,
        );
        let r0 = table.rows[0].id;
        let r1 = table.rows[1].id;
        // Demote N2 under N1
        assert!(demote_diagram_node(&mut table, &mut bindings, r1, &mut alloc_col).unwrap());
        let binding = binding_from_map(table.id, &bindings).unwrap();
        let tree = build_diagram_tree(&table, &binding);
        assert_eq!(
            tree.nodes[tree.index_of_row(r1).unwrap()]
                .parent_id
                .as_deref(),
            Some("N1")
        );
        // Rename N1 -> STEP_1; child N2's parent_id must cascade!
        rename_node_id(&mut table, &binding, r0, "STEP_1").unwrap();
        let tree = build_diagram_tree(&table, &binding);
        assert_eq!(
            tree.nodes[tree.index_of_row(r1).unwrap()]
                .parent_id
                .as_deref(),
            Some("STEP_1")
        );
        // Promote N2 back to root
        assert!(promote_diagram_node(&mut table, &mut bindings, r1).unwrap());
        let tree = build_diagram_tree(&table, &binding);
        assert_eq!(tree.nodes[tree.index_of_row(r1).unwrap()].parent_id, None);
    }

    #[test]
    fn add_child_auto_creates_parent_id_column_when_unbound() {
        let (mut alloc_col, mut alloc_row) = make_ids();
        let (mut table, mut bindings) = starter_diagram_table(
            DataTableId(1),
            DiagramStarterPreset::List,
            &mut alloc_col,
            &mut alloc_row,
        );
        let old_parent = bindings.remove(PARENT_ID_ROLE).unwrap()[0];
        table.delete_column(old_parent).unwrap();
        let anchor = table.rows[0].id;
        let child = add_diagram_node(
            &mut table,
            &mut bindings,
            Some(anchor),
            AddNodePosition::Child,
            "Sub-item",
            &mut alloc_col,
            &mut alloc_row,
        )
        .unwrap();
        assert!(bindings.contains_key(PARENT_ID_ROLE));
        let binding = binding_from_map(table.id, &bindings).unwrap();
        let tree = build_diagram_tree(&table, &binding);
        let child_node = &tree.nodes[tree.index_of_row(child).unwrap()];
        assert_eq!(child_node.parent_id.as_deref(), Some("N1"));
        assert_eq!(child_node.title, "Sub-item");
    }

    fn sample_diagram_def(
        id: &str,
        algorithm: DiagramAlgorithm,
    ) -> crate::smart_view::SmartViewDefinition {
        let def = crate::smart_view::SmartViewDefinition {
            schema: crate::smart_view::SMART_VIEW_SCHEMA.into(),
            schema_version: 1,
            dsl_version: 2,
            package: "thinoda.smart".into(),
            id: id.into(),
            title: id.into(),
            revision: 1,
            requires: vec![algorithm.capability().into(), "mark.text".into()],
            roles: DIAGRAM_ROLES.iter().map(|s| (*s).into()).collect(),
            mark: crate::smart_view::SmartMarkFamily::Diagram,
            category: Some(DiagramCategory::List),
            description: Some("Test diagram".into()),
            diagram: Some(DiagramSpec {
                algorithm,
                variant: None,
                direction: DiagramDirection::Horizontal,
                node_shape: DiagramNodeShape::RoundedRect,
                connector: DiagramConnector::None,
                accent: DiagramAccent::None,
                child_style: DiagramChildStyle::None,
                progression: DiagramProgression::Flat,
                columns: Some(2),
                max_depth: None,
                max_visible_roots: None,
                alternating: false,
                numbering: false,
                assistants: false,
                has_hub: false,
                color_mode: DiagramColorMode::ByNode,
                starter_preset: DiagramStarterPreset::List,
            }),
        };
        def.validate().unwrap();
        def
    }

    #[test]
    fn switch_smart_object_view_reclaims_unreferenced_resources_and_preserves_shared() {
        use crate::board::{CanvasObject, ShapeKind};
        use crate::geometry::Rect;
        use crate::model::Sheet;
        use crate::smart_object::{SeriesOrientation, SmartObjectRef, SmartViewRef};

        let mut sheet = Sheet::new("Board", "Root");
        let def_a = sample_diagram_def("diagram.test.a", DiagramAlgorithm::Grid);
        let def_b = sample_diagram_def("diagram.test.b", DiagramAlgorithm::Flow);
        let def_c = sample_diagram_def("diagram.test.c", DiagramAlgorithm::Cycle);

        let add_one = |sheet: &mut Sheet, def: &crate::smart_view::SmartViewDefinition| {
            let table_id = sheet.alloc_data_table_id();
            let col_ids: Vec<ColumnId> = (0..9).map(|_| sheet.alloc_data_column_id()).collect();
            let row_ids: Vec<RowId> = (0..16).map(|_| sheet.alloc_data_row_id()).collect();
            let mut c_iter = col_ids.into_iter();
            let mut r_iter = row_ids.into_iter();
            let (table, bindings) = starter_diagram_table(
                table_id,
                DiagramStarterPreset::List,
                || c_iter.next().unwrap(),
                || r_iter.next().unwrap(),
            );
            let bytes = serde_json::to_vec(def).unwrap();
            let res = crate::resources::Resource::new("smart-view.json", "application/json", bytes)
                .unwrap();
            let res_ref = sheet.resources.insert(res).unwrap();
            let mut obj = CanvasObject::shape(
                ShapeKind::Rectangle,
                Rect::from_min_size(
                    crate::geometry::Vec2::ZERO,
                    crate::geometry::Vec2::new(320.0, 200.0),
                ),
            );
            obj.smart = Some(SmartObjectRef {
                table: table_id,
                view: SmartViewRef {
                    package: def.package.clone(),
                    definition: def.id.clone(),
                    definition_hash: def.content_hash(),
                    package_resource: Some(res_ref),
                },
                edit_revision: 0,
                bindings,
                elements: BTreeMap::new(),
                options: BTreeMap::from([("stacking".into(), serde_json::json!("stacked"))]),
                series_orientation: SeriesOrientation::Columns,
            });
            sheet.add_smart_object(obj, table).unwrap()
        };

        let obj1 = add_one(&mut sheet, &def_a);
        let obj2 = add_one(&mut sheet, &def_a);
        assert_eq!(sheet.resources.entries.len(), 1);
        assert!(sheet.has_v2_smart_views());

        // Switching obj1 to def_b must keep def_a because obj2 still references it.
        sheet.switch_smart_object_view(obj1, &def_b).unwrap();
        assert_eq!(sheet.resources.entries.len(), 2);
        // Incompatible option "stacking" must be stripped on switch.
        assert!(
            !sheet
                .canvas
                .object(obj1)
                .unwrap()
                .smart
                .as_ref()
                .unwrap()
                .options
                .contains_key("stacking")
        );

        // Switching obj1 repeatedly between def_b and def_c must reclaim the unreferenced one every time!
        for _ in 0..10 {
            sheet.switch_smart_object_view(obj1, &def_c).unwrap();
            assert_eq!(sheet.resources.entries.len(), 2);
            sheet.switch_smart_object_view(obj1, &def_b).unwrap();
            assert_eq!(sheet.resources.entries.len(), 2);
        }
        // Switching obj2 away from def_a finally reclaims def_a.
        sheet.switch_smart_object_view(obj2, &def_b).unwrap();
        assert_eq!(sheet.resources.entries.len(), 1);
    }

    #[test]
    fn revision_hash_catches_undo_redo_aba_mutation() {
        use crate::board::{CanvasObject, ShapeKind};
        use crate::document::Document;
        use crate::geometry::{Rect, Vec2};
        use crate::model::{Sheet, Workbook};
        use crate::smart_object::{SeriesOrientation, SmartObjectRef, SmartViewRef};

        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let def = sample_diagram_def("diagram.test.aba", DiagramAlgorithm::Grid);
        let obj_id = doc
            .edit_sheet("Add diagram", |sheet| {
                let table_id = sheet.alloc_data_table_id();
                let mut c = 1u64;
                let mut r = 1u64;
                let (table, bindings) = starter_diagram_table(
                    table_id,
                    DiagramStarterPreset::List,
                    || {
                        let id = ColumnId(c);
                        c += 1;
                        id
                    },
                    || {
                        let id = RowId(r);
                        r += 1;
                        id
                    },
                );
                let bytes = serde_json::to_vec(&def).unwrap();
                let res =
                    crate::resources::Resource::new("smart-view.json", "application/json", bytes)
                        .map_err(crate::edit::EditError::Invalid)?;
                let res_ref = sheet
                    .resources
                    .insert(res)
                    .map_err(crate::edit::EditError::Invalid)?;
                let mut obj = CanvasObject::shape(
                    ShapeKind::Rectangle,
                    Rect::from_min_size(Vec2::ZERO, Vec2::new(320.0, 200.0)),
                );
                obj.smart = Some(SmartObjectRef {
                    table: table_id,
                    view: SmartViewRef {
                        package: def.package.clone(),
                        definition: def.id.clone(),
                        definition_hash: def.content_hash(),
                        package_resource: Some(res_ref),
                    },
                    edit_revision: 0,
                    bindings,
                    elements: BTreeMap::new(),
                    options: BTreeMap::new(),
                    series_orientation: SeriesOrientation::Columns,
                });
                sheet
                    .add_smart_object(obj, table)
                    .map_err(crate::edit::EditError::Invalid)
            })
            .unwrap();

        let first_row = match doc.sheet().data_tables.values().next().unwrap() {
            crate::data_table::DataTableRecord::Typed(t) => t.rows[0].id,
            _ => unreachable!(),
        };
        // Edit A -> revision 1
        doc.edit_sheet("Edit A", |sheet| {
            sheet
                .edit_smart_diagram(obj_id, |smart, table, alloc_col, _| {
                    set_part_field(
                        table,
                        &mut smart.bindings,
                        first_row,
                        TITLE_ROLE,
                        Cell::Text("Alpha".into()),
                        &mut || alloc_col(),
                    )
                })
                .map_err(crate::edit::EditError::Invalid)
        })
        .unwrap();
        let rev_a = doc.sheet().smart_object_revision(obj_id).unwrap();
        assert_eq!(rev_a.data_table_revision, Some(1));

        // Undo back to revision 0, then Edit B -> revision 1 again!
        assert!(doc.undo());
        doc.edit_sheet("Edit B", |sheet| {
            sheet
                .edit_smart_diagram(obj_id, |smart, table, alloc_col, _| {
                    set_part_field(
                        table,
                        &mut smart.bindings,
                        first_row,
                        TITLE_ROLE,
                        Cell::Text("Beta".into()),
                        &mut || alloc_col(),
                    )
                })
                .map_err(crate::edit::EditError::Invalid)
        })
        .unwrap();
        let rev_b = doc.sheet().smart_object_revision(obj_id).unwrap();
        assert_eq!(rev_b.data_table_revision, Some(1));
        assert_ne!(rev_a, rev_b, "ABA revision must differ via data_table_hash");
    }

    #[test]
    fn clipboard_v48_gates_v2_smart_views_and_rejects_downgrade() {
        use crate::board::{CanvasObject, ShapeKind};
        use crate::clipboard::{
            copy_board_selection, decode_board_payload, encode_board_payload, paste_board_selection,
        };
        use crate::geometry::{Rect, Vec2};
        use crate::model::Sheet;
        use crate::smart_object::{SeriesOrientation, SmartObjectRef, SmartViewRef};

        let mut sheet = Sheet::new("Board", "Root");
        let def = sample_diagram_def("diagram.test.clip", DiagramAlgorithm::Flow);
        let table_id = sheet.alloc_data_table_id();
        let mut c = 1u64;
        let mut r = 1u64;
        let (table, bindings) = starter_diagram_table(
            table_id,
            DiagramStarterPreset::Process,
            || {
                let id = ColumnId(c);
                c += 1;
                id
            },
            || {
                let id = RowId(r);
                r += 1;
                id
            },
        );
        let bytes = serde_json::to_vec(&def).unwrap();
        let res =
            crate::resources::Resource::new("smart-view.json", "application/json", bytes).unwrap();
        let res_ref = sheet.resources.insert(res).unwrap();
        let mut obj = CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(320.0, 200.0)),
        );
        obj.smart = Some(SmartObjectRef {
            table: table_id,
            view: SmartViewRef {
                package: def.package.clone(),
                definition: def.id.clone(),
                definition_hash: def.content_hash(),
                package_resource: Some(res_ref),
            },
            edit_revision: 0,
            bindings,
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: SeriesOrientation::Columns,
        });
        let obj_id = sheet.add_smart_object(obj, table).unwrap();

        let layout = crate::layout::layout_sheet(&sheet, &crate::layout::ApproxMeasure, false);
        let payload = copy_board_selection(&sheet, &layout, &[], &[obj_id])
            .unwrap()
            .unwrap();
        let encoded = encode_board_payload(&payload).unwrap();
        assert!(encoded.starts_with("THINODA-BOARD-CLIPBOARD-48\n"));

        // Downgrading the prefix to 47 must be rejected!
        let downgraded = encoded.replacen(
            "THINODA-BOARD-CLIPBOARD-48\n",
            "THINODA-BOARD-CLIPBOARD-47\n",
            1,
        );
        assert!(decode_board_payload(&downgraded).is_err());

        // Round-trip paste into a fresh sheet succeeds with remapped IDs.
        let decoded = decode_board_payload(&encoded).unwrap();
        let mut dest = Sheet::new("Dest", "Root");
        paste_board_selection(&mut dest, &decoded, Vec2::ZERO).unwrap();
        assert!(dest.has_v2_smart_views());
    }
}
