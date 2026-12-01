//! Typed, bounded edit proposals (issue #180).
//!
//! A model reply is untrusted data. [`parse_proposal`] accepts exactly one JSON
//! envelope (`{"version":1,"summary":…,"ops":[…]}`), enforces the size and text
//! bounds, and authorizes every operation against an immutable [`RequestPolicy`]
//! frozen by the app before sending. Any violation rejects the whole proposal;
//! nothing here mutates a document. Handles are opaque, request-local strings: the
//! app keeps the handle → internal id map and never sends internal ids.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Deserialize;

use crate::outline::strip_reasoning;

/// Envelope version accepted by this build.
pub const PROPOSAL_VERSION: u32 = 1;
/// Raw reply bytes after reasoning stripping.
pub const MAX_REPLY_BYTES: usize = 65_536;
pub const MAX_OPS: usize = 200;
/// New cards, shapes and topics in one proposal.
pub const MAX_NEW_OBJECTS: usize = 100;
pub const MAX_NEW_CONNECTORS: usize = 100;
/// Topic titles, relationship/boundary/summary labels and the summary line.
pub const MAX_TITLE_BYTES: usize = 1024;
/// Card text, shape/connector/container labels, table cells and alt text.
pub const MAX_LABEL_BYTES: usize = 4096;
pub const MAX_NOTE_BYTES: usize = 16_384;
pub const MAX_TOPIC_DEPTH: usize = 6;
/// Minimum completion budget for proposal requests. A bounded reply can hold
/// [`MAX_OPS`] operations, and reasoning models spend part of the budget thinking
/// before they answer; the generic default would cut the JSON off.
pub const PROPOSAL_MIN_TOKENS: u32 = 8192;

/// One validated proposal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub version: u32,
    #[serde(default)]
    pub summary: String,
    pub ops: Vec<Op>,
}

/// Allow-listed operations (decisions D1/D2: no delete, move, style or geometry).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    SetText {
        target: String,
        text: String,
    },
    SetCell {
        table: String,
        row: usize,
        col: usize,
        text: String,
    },
    SetAltText {
        target: String,
        text: String,
    },
    AddTopics {
        parent: String,
        items: Vec<TopicItem>,
    },
    SetTodo {
        target: String,
        todo: bool,
    },
    AppendNote {
        target: String,
        text: String,
    },
    AddCard {
        id: String,
        kind: CardKind,
        text: String,
        #[serde(default)]
        near: Option<String>,
    },
    AddShape {
        id: String,
        #[serde(default)]
        shape: Option<String>,
        #[serde(default)]
        stencil: Option<String>,
        #[serde(default)]
        label: String,
        #[serde(default)]
        near: Option<String>,
        #[serde(default)]
        into: Option<String>,
    },
    AddConnector {
        id: String,
        from: String,
        to: String,
        #[serde(default)]
        label: Option<String>,
    },
    AddRelationship {
        from: String,
        to: String,
        #[serde(default)]
        label: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    Sticky,
    Text,
}

/// A nested topic title; a bare string is a leaf.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum TopicItem {
    Leaf(String),
    Node {
        title: String,
        #[serde(default)]
        children: Vec<TopicItem>,
    },
}

impl TopicItem {
    pub fn title(&self) -> &str {
        match self {
            TopicItem::Leaf(t) | TopicItem::Node { title: t, .. } => t,
        }
    }

    pub fn children(&self) -> &[TopicItem] {
        match self {
            TopicItem::Leaf(_) => &[],
            TopicItem::Node { children, .. } => children,
        }
    }

    fn count(&self) -> usize {
        1 + self.children().iter().map(TopicItem::count).sum::<usize>()
    }

    fn depth(&self) -> usize {
        1 + self
            .children()
            .iter()
            .map(TopicItem::depth)
            .max()
            .unwrap_or(0)
    }
}

/// Operation kinds, for authorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OpKind {
    SetText,
    SetCell,
    SetAltText,
    AddTopics,
    SetTodo,
    AppendNote,
    AddCard,
    AddShape,
    AddConnector,
    AddRelationship,
}

impl OpKind {
    pub const ALL: [OpKind; 10] = [
        OpKind::SetText,
        OpKind::SetCell,
        OpKind::SetAltText,
        OpKind::AddTopics,
        OpKind::SetTodo,
        OpKind::AppendNote,
        OpKind::AddCard,
        OpKind::AddShape,
        OpKind::AddConnector,
        OpKind::AddRelationship,
    ];

    pub fn name(self) -> &'static str {
        match self {
            OpKind::SetText => "set_text",
            OpKind::SetCell => "set_cell",
            OpKind::SetAltText => "set_alt_text",
            OpKind::AddTopics => "add_topics",
            OpKind::SetTodo => "set_todo",
            OpKind::AppendNote => "append_note",
            OpKind::AddCard => "add_card",
            OpKind::AddShape => "add_shape",
            OpKind::AddConnector => "add_connector",
            OpKind::AddRelationship => "add_relationship",
        }
    }

    fn schema(self) -> &'static str {
        match self {
            OpKind::SetText => r#"{"op":"set_text","target":H,"text":S}"#,
            OpKind::SetCell => r#"{"op":"set_cell","table":H,"row":N,"col":N,"text":S}"#,
            OpKind::SetAltText => r#"{"op":"set_alt_text","target":H,"text":S}"#,
            OpKind::AddTopics => {
                r#"{"op":"add_topics","parent":H,"items":[S | {"title":S,"children":[…]}]}"#
            }
            OpKind::SetTodo => r#"{"op":"set_todo","target":H,"todo":true}"#,
            OpKind::AppendNote => r#"{"op":"append_note","target":H,"text":S}"#,
            OpKind::AddCard => {
                r#"{"op":"add_card","id":"n1","kind":"sticky"|"text","text":S,"near":H?}"#
            }
            OpKind::AddShape => {
                r#"{"op":"add_shape","id":"n2","shape":SHAPE,"label":S,"near":H?,"into":H?}"#
            }
            OpKind::AddConnector => {
                r#"{"op":"add_connector","id":"n3","from":H,"to":H,"label":S?}"#
            }
            OpKind::AddRelationship => r#"{"op":"add_relationship","from":H,"to":H,"label":S?}"#,
        }
    }
}

impl Op {
    pub fn kind(&self) -> OpKind {
        match self {
            Op::SetText { .. } => OpKind::SetText,
            Op::SetCell { .. } => OpKind::SetCell,
            Op::SetAltText { .. } => OpKind::SetAltText,
            Op::AddTopics { .. } => OpKind::AddTopics,
            Op::SetTodo { .. } => OpKind::SetTodo,
            Op::AppendNote { .. } => OpKind::AppendNote,
            Op::AddCard { .. } => OpKind::AddCard,
            Op::AddShape { .. } => OpKind::AddShape,
            Op::AddConnector { .. } => OpKind::AddConnector,
            Op::AddRelationship { .. } => OpKind::AddRelationship,
        }
    }

    /// The new handle this op introduces, if any.
    pub fn new_handle(&self) -> Option<&str> {
        match self {
            Op::AddCard { id, .. } | Op::AddShape { id, .. } | Op::AddConnector { id, .. } => {
                Some(id)
            }
            _ => None,
        }
    }

    /// Handles of earlier new objects this op depends on.
    pub fn new_dependencies<'a>(&'a self, new: &BTreeSet<String>) -> Vec<&'a str> {
        let refs: Vec<&str> = match self {
            Op::AddCard { near, .. } => near.iter().map(String::as_str).collect(),
            Op::AddShape { near, into, .. } => {
                near.iter().chain(into.iter()).map(String::as_str).collect()
            }
            Op::AddConnector { from, to, .. } => vec![from, to],
            _ => Vec::new(),
        };
        refs.into_iter().filter(|h| new.contains(*h)).collect()
    }
}

/// What a handle refers to (the app keeps the internal id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HandleKind {
    Topic,
    /// Floating sticky/text card (a topic with card presentation).
    Card,
    /// Shape or stencil object.
    Shape,
    Connector,
    /// Scene container (frame, group, stack, …).
    Container,
    Table {
        rows: usize,
        columns: usize,
    },
    Relationship,
    Boundary,
    Summary,
}

impl HandleKind {
    fn is_topic_like(self) -> bool {
        matches!(self, HandleKind::Topic | HandleKind::Card)
    }

    fn is_object(self) -> bool {
        matches!(
            self,
            HandleKind::Shape
                | HandleKind::Connector
                | HandleKind::Container
                | HandleKind::Table { .. }
        )
    }

    /// Title rules (single line, 1 KiB) or label rules (multi-line, 4 KiB).
    fn text_rule(self) -> TextRule {
        match self {
            HandleKind::Topic
            | HandleKind::Relationship
            | HandleKind::Boundary
            | HandleKind::Summary => TextRule::TITLE,
            _ => TextRule::LABEL,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            HandleKind::Topic => "topic",
            HandleKind::Card => "card",
            HandleKind::Shape => "shape",
            HandleKind::Connector => "connector",
            HandleKind::Container => "container",
            HandleKind::Table { .. } => "table",
            HandleKind::Relationship => "relationship",
            HandleKind::Boundary => "boundary",
            HandleKind::Summary => "summary",
        }
    }
}

/// A writable field of an existing handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Text,
    AltText,
    Todo,
    Note,
    /// Any cell text of a table handle.
    Cells,
    /// New child topics.
    Children,
}

/// Authorization frozen before sending (doc §3.1.1). Handles identify; only the
/// policy authorizes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestPolicy {
    pub ops: BTreeSet<OpKind>,
    pub handles: BTreeMap<String, HandleKind>,
    pub writable: BTreeSet<(String, Field)>,
    /// Existing handles new cards/shapes may be placed near.
    pub anchors: BTreeSet<String>,
    /// Existing container handles new shapes may be inserted into.
    pub containers: BTreeSet<String>,
    /// Existing handles connectors and relationships may attach to.
    pub endpoints: BTreeSet<String>,
    /// Shape names accepted by `add_shape`.
    pub shapes: BTreeSet<String>,
    /// Built-in stencil ids (`package/definition`) accepted by `add_shape`.
    pub stencils: BTreeSet<String>,
    /// Creation budget for new topics, cards and shapes (≤ [`MAX_NEW_OBJECTS`]).
    pub max_new: usize,
}

impl RequestPolicy {
    pub fn allow(&mut self, ops: impl IntoIterator<Item = OpKind>) -> &mut Self {
        self.ops.extend(ops);
        self
    }

    pub fn handle(&mut self, handle: impl Into<String>, kind: HandleKind) -> &mut Self {
        self.handles.insert(handle.into(), kind);
        self
    }

    pub fn write(&mut self, handle: impl Into<String>, field: Field) -> &mut Self {
        self.writable.insert((handle.into(), field));
        self
    }

    fn can_write(&self, handle: &str, field: Field) -> bool {
        self.writable.contains(&(handle.to_string(), field))
    }

    /// Instructions describing the reply schema and what this request may do.
    pub fn schema_prompt(&self) -> String {
        let mut s = String::from(
            "Reply ONLY with one JSON object, no prose: \
             {\"version\":1,\"summary\":\"one short sentence\",\"ops\":[…]}. \
             H is a handle from the supplied context; S is plain text (no Markdown, HTML or links). \
             Never invent handles of existing items. Name each new item, connectors included, \"n1\", \"n2\", … in order; \
             a later op may refer to an earlier new item. Never give positions or sizes. \
             Allowed ops:\n",
        );
        for op in &self.ops {
            let _ = writeln!(s, "{}", op.schema());
        }
        let mut writable: BTreeMap<Field, Vec<&str>> = BTreeMap::new();
        for (h, f) in &self.writable {
            writable.entry(*f).or_default().push(h);
        }
        for (field, handles) in writable {
            let label = match field {
                Field::Text => "set_text targets",
                Field::AltText => "set_alt_text targets",
                Field::Todo => "set_todo targets",
                Field::Note => "append_note targets",
                Field::Cells => "set_cell tables",
                Field::Children => "add_topics parents",
            };
            let _ = writeln!(s, "{label}: {}", handles.join(", "));
        }
        for (label, set) in [
            ("near anchors", &self.anchors),
            ("into containers", &self.containers),
            ("connection endpoints", &self.endpoints),
        ] {
            if !set.is_empty() {
                let list: Vec<&str> = set.iter().map(String::as_str).collect();
                let _ = writeln!(s, "{label}: {}", list.join(", "));
            }
        }
        if self.ops.contains(&OpKind::AddShape) {
            let list: Vec<&str> = self.shapes.iter().map(String::as_str).collect();
            let _ = writeln!(s, "SHAPE values: {}", list.join(", "));
        }
        let _ = write!(
            s,
            "At most {} new items and {MAX_NEW_CONNECTORS} connectors; titles at most {MAX_TITLE_BYTES} bytes.",
            self.max_new.min(MAX_NEW_OBJECTS)
        );
        s
    }
}

/// Why a proposal was rejected. Rejection is always whole-proposal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProposalError {
    #[error("the reply exceeds 64 KiB")]
    TooLarge,
    #[error("the reply is not a single JSON proposal: {0}")]
    Syntax(String),
    #[error("unsupported proposal version {0}")]
    Version(u32),
    #[error("the proposal contains no operations")]
    Empty,
    #[error("the proposal exceeds {0}")]
    Limit(&'static str),
    #[error("unknown handle \"{0}\"")]
    UnknownHandle(String),
    #[error("operation {op} is not allowed on \"{target}\"")]
    Unauthorized { op: &'static str, target: String },
    #[error("\"{0}\" is changed twice")]
    Duplicate(String),
    #[error("invalid new handle \"{0}\"")]
    NewHandle(String),
    #[error("invalid text in {op}: {reason}")]
    Text {
        op: &'static str,
        reason: &'static str,
    },
    #[error("invalid {op}: {reason}")]
    Invalid {
        op: &'static str,
        reason: &'static str,
    },
}

#[derive(Clone, Copy)]
struct TextRule {
    max: usize,
    multiline: bool,
    allow_empty: bool,
}

impl TextRule {
    const TITLE: TextRule = TextRule {
        max: MAX_TITLE_BYTES,
        multiline: false,
        allow_empty: false,
    };
    const LABEL: TextRule = TextRule {
        max: MAX_LABEL_BYTES,
        multiline: true,
        allow_empty: true,
    };
    const NOTE: TextRule = TextRule {
        max: MAX_NOTE_BYTES,
        multiline: true,
        allow_empty: false,
    };

    fn non_empty(self) -> Self {
        Self {
            allow_empty: false,
            ..self
        }
    }
}

/// Normalizes line endings and checks bytes, emptiness and control characters.
fn clean_text(op: &'static str, text: &mut String, rule: TextRule) -> Result<(), ProposalError> {
    if text.contains('\r') {
        *text = text.replace("\r\n", "\n").replace('\r', "\n");
    }
    let trimmed = text.trim();
    if trimmed.len() != text.len() {
        *text = trimmed.to_string();
    }
    let err = |reason| Err(ProposalError::Text { op, reason });
    if text.is_empty() && !rule.allow_empty {
        return err("empty text");
    }
    if text.len() > rule.max {
        return err("text too long");
    }
    for c in text.chars() {
        if c == '\n' {
            if !rule.multiline {
                return err("line break in a single-line field");
            }
        } else if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202E}') {
            return err("control character");
        }
    }
    Ok(())
}

fn clean_items(items: &mut [TopicItem]) -> Result<(), ProposalError> {
    for item in items {
        match item {
            TopicItem::Leaf(t) => clean_text("add_topics", t, TextRule::TITLE)?,
            TopicItem::Node { title, children } => {
                clean_text("add_topics", title, TextRule::TITLE)?;
                clean_items(children)?;
            }
        }
    }
    Ok(())
}

/// Removes an optional surrounding Markdown code fence.
fn unfence(text: &str) -> &str {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return t;
    };
    let Some(body) = rest.trim_end().strip_suffix("```") else {
        return t;
    };
    match body.split_once('\n') {
        Some((lang, inner)) if !lang.contains('{') => inner.trim(),
        _ => body.trim(),
    }
}

fn is_new_handle(h: &str) -> bool {
    h.len() <= 8
        && h.strip_prefix('n').is_some_and(|d| {
            !d.is_empty() && !d.starts_with('0') && d.bytes().all(|b| b.is_ascii_digit())
        })
}

/// Parses, bounds and authorizes a model reply against `policy`.
pub fn parse_proposal(reply: &str, policy: &RequestPolicy) -> Result<Proposal, ProposalError> {
    let stripped = strip_reasoning(reply);
    if stripped.len() > MAX_REPLY_BYTES {
        return Err(ProposalError::TooLarge);
    }
    let body = unfence(&stripped);
    if !body.starts_with('{') {
        return Err(ProposalError::Syntax("expected a JSON object".into()));
    }
    let mut proposal: Proposal =
        serde_json::from_str(body).map_err(|e| ProposalError::Syntax(e.to_string()))?;
    if proposal.version != PROPOSAL_VERSION {
        return Err(ProposalError::Version(proposal.version));
    }
    if proposal.ops.is_empty() {
        return Err(ProposalError::Empty);
    }
    if proposal.ops.len() > MAX_OPS {
        return Err(ProposalError::Limit("200 operations"));
    }
    if proposal.summary.contains('\n') {
        proposal.summary = proposal.summary.replace(['\r', '\n'], " ");
    }
    clean_text(
        "summary",
        &mut proposal.summary,
        TextRule {
            allow_empty: true,
            ..TextRule::TITLE
        },
    )?;
    authorize(&mut proposal.ops, policy)?;
    Ok(proposal)
}

fn authorize(ops: &mut [Op], policy: &RequestPolicy) -> Result<(), ProposalError> {
    let mut new: BTreeMap<String, OpKind> = BTreeMap::new();
    let mut written: BTreeSet<(String, Field, usize, usize)> = BTreeSet::new();
    let mut relationships: BTreeSet<(String, String)> = BTreeSet::new();
    let mut created = 0usize;
    let mut connectors = 0usize;
    let budget = policy.max_new.min(MAX_NEW_OBJECTS);

    let known = |h: &str| -> Result<HandleKind, ProposalError> {
        policy
            .handles
            .get(h)
            .copied()
            .ok_or_else(|| ProposalError::UnknownHandle(h.to_string()))
    };
    let unauthorized = |op: OpKind, target: &str| ProposalError::Unauthorized {
        op: op.name(),
        target: target.to_string(),
    };

    for op in ops.iter_mut() {
        let kind = op.kind();
        let name = kind.name();
        if !policy.ops.contains(&kind) {
            return Err(ProposalError::Unauthorized {
                op: name,
                target: "this request".into(),
            });
        }
        let mut write = |target: &str, field: Field, row: usize, col: usize| {
            if written.insert((target.to_string(), field, row, col)) {
                Ok(())
            } else {
                Err(ProposalError::Duplicate(target.to_string()))
            }
        };
        match op {
            Op::SetText { target, text } => {
                let k = known(target)?;
                if !policy.can_write(target, Field::Text) {
                    return Err(unauthorized(kind, target));
                }
                write(target, Field::Text, 0, 0)?;
                clean_text(name, text, k.text_rule())?;
            }
            Op::SetCell {
                table,
                row,
                col,
                text,
            } => {
                let HandleKind::Table { rows, columns } = known(table)? else {
                    return Err(unauthorized(kind, table));
                };
                if !policy.can_write(table, Field::Cells) {
                    return Err(unauthorized(kind, table));
                }
                if *row >= rows || *col >= columns {
                    return Err(ProposalError::Invalid {
                        op: name,
                        reason: "cell outside the table",
                    });
                }
                write(table, Field::Cells, *row, *col)?;
                clean_text(name, text, TextRule::LABEL)?;
            }
            Op::SetAltText { target, text } => {
                if !known(target)?.is_object() || !policy.can_write(target, Field::AltText) {
                    return Err(unauthorized(kind, target));
                }
                write(target, Field::AltText, 0, 0)?;
                clean_text(name, text, TextRule::LABEL)?;
            }
            Op::SetTodo { target, .. } => {
                if !known(target)?.is_topic_like() || !policy.can_write(target, Field::Todo) {
                    return Err(unauthorized(kind, target));
                }
                write(target, Field::Todo, 0, 0)?;
            }
            Op::AppendNote { target, text } => {
                if !known(target)?.is_topic_like() || !policy.can_write(target, Field::Note) {
                    return Err(unauthorized(kind, target));
                }
                write(target, Field::Note, 0, 0)?;
                clean_text(name, text, TextRule::NOTE)?;
            }
            Op::AddTopics { parent, items } => {
                if !known(parent)?.is_topic_like() || !policy.can_write(parent, Field::Children) {
                    return Err(unauthorized(kind, parent));
                }
                if items.is_empty() {
                    return Err(ProposalError::Invalid {
                        op: name,
                        reason: "no items",
                    });
                }
                if items.iter().map(TopicItem::depth).max().unwrap_or(0) > MAX_TOPIC_DEPTH {
                    return Err(ProposalError::Limit("6 topic levels"));
                }
                created += items.iter().map(TopicItem::count).sum::<usize>();
                clean_items(items)?;
            }
            Op::AddCard { id, text, near, .. } => {
                check_near(near.as_deref(), policy, &new, kind)?;
                clean_text(name, text, TextRule::LABEL.non_empty())?;
                introduce(id, kind, policy, &mut new)?;
                created += 1;
            }
            Op::AddShape {
                id,
                shape,
                stencil,
                label,
                near,
                into,
            } => {
                match (shape.as_deref(), stencil.as_deref()) {
                    (Some(s), None) if policy.shapes.contains(s) => {}
                    (None, Some(s)) if policy.stencils.contains(s) => {}
                    _ => {
                        return Err(ProposalError::Invalid {
                            op: name,
                            reason: "unknown shape",
                        });
                    }
                }
                check_near(near.as_deref(), policy, &new, kind)?;
                if let Some(c) = into.as_deref()
                    && !policy.containers.contains(c)
                {
                    known(c)?;
                    return Err(unauthorized(kind, c));
                }
                clean_text(name, label, TextRule::LABEL)?;
                introduce(id, kind, policy, &mut new)?;
                created += 1;
            }
            Op::AddConnector {
                id,
                from,
                to,
                label,
            } => {
                for end in [&*from, &*to] {
                    match new.get(end) {
                        Some(OpKind::AddCard | OpKind::AddShape) => {}
                        Some(_) => return Err(unauthorized(kind, end)),
                        None => {
                            known(end)?;
                            if !policy.endpoints.contains(end) {
                                return Err(unauthorized(kind, end));
                            }
                        }
                    }
                }
                if from == to {
                    return Err(ProposalError::Invalid {
                        op: name,
                        reason: "connector to itself",
                    });
                }
                if let Some(label) = label {
                    clean_text(name, label, TextRule::LABEL)?;
                }
                introduce(id, kind, policy, &mut new)?;
                connectors += 1;
            }
            Op::AddRelationship { from, to, label } => {
                for end in [&*from, &*to] {
                    if !known(end)?.is_topic_like() || !policy.endpoints.contains(end) {
                        return Err(unauthorized(kind, end));
                    }
                }
                if from == to {
                    return Err(ProposalError::Invalid {
                        op: name,
                        reason: "relationship to itself",
                    });
                }
                if !relationships.insert((from.clone(), to.clone())) {
                    return Err(ProposalError::Duplicate(format!("{from} → {to}")));
                }
                if let Some(label) = label {
                    clean_text(
                        name,
                        label,
                        TextRule {
                            allow_empty: true,
                            ..TextRule::TITLE
                        },
                    )?;
                }
            }
        }
        if created > budget {
            return Err(ProposalError::Limit("the new item budget"));
        }
        if connectors > MAX_NEW_CONNECTORS {
            return Err(ProposalError::Limit("100 connectors"));
        }
    }
    Ok(())
}

fn check_near(
    near: Option<&str>,
    policy: &RequestPolicy,
    new: &BTreeMap<String, OpKind>,
    kind: OpKind,
) -> Result<(), ProposalError> {
    let Some(h) = near else { return Ok(()) };
    match new.get(h) {
        Some(OpKind::AddCard | OpKind::AddShape) => Ok(()),
        Some(_) => Err(ProposalError::Unauthorized {
            op: kind.name(),
            target: h.to_string(),
        }),
        None if policy.anchors.contains(h) => Ok(()),
        None if policy.handles.contains_key(h) => Err(ProposalError::Unauthorized {
            op: kind.name(),
            target: h.to_string(),
        }),
        None => Err(ProposalError::UnknownHandle(h.to_string())),
    }
}

fn introduce(
    id: &str,
    kind: OpKind,
    policy: &RequestPolicy,
    new: &mut BTreeMap<String, OpKind>,
) -> Result<(), ProposalError> {
    if !is_new_handle(id) || policy.handles.contains_key(id) || new.contains_key(id) {
        return Err(ProposalError::NewHandle(id.to_string()));
    }
    new.insert(id.to_string(), kind);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_policy() -> RequestPolicy {
        let mut p = RequestPolicy {
            max_new: 10,
            ..RequestPolicy::default()
        };
        p.allow([
            OpKind::SetText,
            OpKind::SetCell,
            OpKind::SetAltText,
            OpKind::AddCard,
            OpKind::AddShape,
            OpKind::AddConnector,
        ])
        .handle("o1", HandleKind::Shape)
        .handle("o2", HandleKind::Shape)
        .handle(
            "o3",
            HandleKind::Table {
                rows: 2,
                columns: 2,
            },
        )
        .handle("o4", HandleKind::Container)
        .handle("o5", HandleKind::Shape)
        .write("o1", Field::Text)
        .write("o1", Field::AltText)
        .write("o3", Field::Cells);
        p.anchors.insert("o1".into());
        p.containers.insert("o4".into());
        p.endpoints.extend(["o1".to_string(), "o2".to_string()]);
        p.shapes
            .extend(["rectangle".to_string(), "ellipse".to_string()]);
        p.stencils.insert("thinoda.general/cloud".into());
        p
    }

    fn topic_policy() -> RequestPolicy {
        let mut p = RequestPolicy {
            max_new: 20,
            ..RequestPolicy::default()
        };
        p.allow([
            OpKind::AddTopics,
            OpKind::SetTodo,
            OpKind::AppendNote,
            OpKind::AddRelationship,
            OpKind::SetText,
        ])
        .handle("t1", HandleKind::Topic)
        .handle("t2", HandleKind::Topic)
        .handle("t3", HandleKind::Topic)
        .write("t1", Field::Children)
        .write("t1", Field::Note)
        .write("t1", Field::Todo)
        .write("t1", Field::Text);
        p.endpoints.extend(["t1".to_string(), "t2".to_string()]);
        p
    }

    fn parse(json: &str, p: &RequestPolicy) -> Result<Proposal, ProposalError> {
        parse_proposal(json, p)
    }

    #[test]
    fn accepts_a_valid_board_proposal_with_fences_and_reasoning() {
        let reply = "<think>plan</think>\n```json\n{\"version\":1,\"summary\":\"Add a flow\",\"ops\":[\
            {\"op\":\"set_text\",\"target\":\"o1\",\"text\":\"Start\\r\\n\"},\
            {\"op\":\"add_shape\",\"id\":\"n1\",\"shape\":\"ellipse\",\"label\":\"Next\",\"near\":\"o1\"},\
            {\"op\":\"add_shape\",\"id\":\"n2\",\"stencil\":\"thinoda.general/cloud\",\"into\":\"o4\"},\
            {\"op\":\"add_card\",\"id\":\"n3\",\"kind\":\"sticky\",\"text\":\"Idea\",\"near\":\"n1\"},\
            {\"op\":\"add_connector\",\"id\":\"n4\",\"from\":\"o1\",\"to\":\"n1\",\"label\":\"then\"},\
            {\"op\":\"set_cell\",\"table\":\"o3\",\"row\":1,\"col\":0,\"text\":\"A\\nB\"},\
            {\"op\":\"set_alt_text\",\"target\":\"o1\",\"text\":\"Start node\"}]}\n```";
        let p = parse(reply, &board_policy()).unwrap();
        assert_eq!(p.summary, "Add a flow");
        assert_eq!(p.ops.len(), 7);
        assert_eq!(
            p.ops[0],
            Op::SetText {
                target: "o1".into(),
                text: "Start".into()
            }
        );
        let new: BTreeSet<String> = ["n1".to_string()].into();
        assert_eq!(p.ops[4].new_dependencies(&new), ["n1"]);
    }

    #[test]
    fn accepts_topic_operations_and_nested_items() {
        let reply = r#"{"version":1,"ops":[
            {"op":"add_topics","parent":"t1","items":["A",{"title":"B","children":["C"]}]},
            {"op":"set_todo","target":"t1","todo":true},
            {"op":"append_note","target":"t1","text":"Line 1\nLine 2"},
            {"op":"add_relationship","from":"t1","to":"t2","label":"uses"}]}"#;
        let p = parse(reply, &topic_policy()).unwrap();
        let Op::AddTopics { items, .. } = &p.ops[0] else {
            panic!()
        };
        assert_eq!(items[1].title(), "B");
        assert_eq!(items[1].children()[0].title(), "C");
    }

    #[test]
    fn rejects_malformed_envelopes() {
        let p = board_policy();
        let ok_op = r#"{"op":"set_text","target":"o1","text":"x"}"#;
        for bad in [
            "Sure! Here is the JSON: {}".to_string(),
            format!(r#"{{"version":2,"ops":[{ok_op}]}}"#),
            r#"{"version":1,"ops":[]}"#.to_string(),
            format!(r#"{{"version":1,"ops":[{ok_op}]}} trailing"#),
            format!(r#"{{"version":1,"ops":[{ok_op}],"extra":1}}"#),
            r#"{"version":1,"ops":[{"op":"set_text","target":"o1","text":"x","x":1}]}"#.into(),
            r#"{"version":1,"ops":[{"op":"delete","target":"o1"}]}"#.into(),
            r#"{"version":1,"ops":[{"op":"set_text","target":"o1","text":"x","x":1.0,"y":2.0}]}"#
                .into(),
            format!(
                "{{\"version\":1,\"summary\":\"{}\",\"ops\":[{ok_op}]}}",
                "x".repeat(70_000)
            ),
        ] {
            assert!(parse(&bad, &p).is_err(), "{bad:.120}");
        }
        let many = vec![ok_op; MAX_OPS + 1].join(",");
        assert_eq!(
            parse(&format!(r#"{{"version":1,"ops":[{many}]}}"#), &p),
            Err(ProposalError::Limit("200 operations"))
        );
    }

    #[test]
    fn rejects_unknown_unauthorized_and_duplicate_targets() {
        let p = board_policy();
        let one = |op: &str| parse(&format!(r#"{{"version":1,"ops":[{op}]}}"#), &p);
        assert_eq!(
            one(r#"{"op":"set_text","target":"o9","text":"x"}"#),
            Err(ProposalError::UnknownHandle("o9".into()))
        );
        // Context neighbour: known but not writable.
        assert!(matches!(
            one(r#"{"op":"set_text","target":"o2","text":"x"}"#),
            Err(ProposalError::Unauthorized { .. })
        ));
        // Op kind not allowed by this request.
        assert!(matches!(
            one(r#"{"op":"append_note","target":"o1","text":"x"}"#),
            Err(ProposalError::Unauthorized { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"set_cell","table":"o3","row":2,"col":0,"text":"x"}"#),
            Err(ProposalError::Invalid { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_shape","id":"n1","shape":"unicorn"}"#),
            Err(ProposalError::Invalid { .. })
        ));
        assert!(matches!(
            one(
                r#"{"op":"add_shape","id":"n1","shape":"ellipse","stencil":"thinoda.general/cloud"}"#
            ),
            Err(ProposalError::Invalid { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_shape","id":"n1","shape":"ellipse","into":"o1"}"#),
            Err(ProposalError::Unauthorized { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_shape","id":"n1","shape":"ellipse","near":"o5"}"#),
            Err(ProposalError::Unauthorized { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_connector","id":"n1","from":"o1","to":"o5"}"#),
            Err(ProposalError::Unauthorized { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_connector","id":"n1","from":"o1","to":"o1"}"#),
            Err(ProposalError::Invalid { .. })
        ));
        let dup = r#"{"version":1,"ops":[{"op":"set_text","target":"o1","text":"a"},{"op":"set_text","target":"o1","text":"b"}]}"#;
        assert_eq!(parse(dup, &p), Err(ProposalError::Duplicate("o1".into())));
        let cells = r#"{"version":1,"ops":[{"op":"set_cell","table":"o3","row":0,"col":1,"text":"a"},{"op":"set_cell","table":"o3","row":0,"col":1,"text":"b"}]}"#;
        assert!(matches!(parse(cells, &p), Err(ProposalError::Duplicate(_))));
    }

    #[test]
    fn rejects_bad_new_handles_and_forward_references() {
        let p = board_policy();
        for bad in [
            r#"{"op":"add_shape","id":"o1","shape":"ellipse"}"#,
            r#"{"op":"add_shape","id":"n01","shape":"ellipse"}"#,
            r#"{"op":"add_shape","id":"x1","shape":"ellipse"}"#,
        ] {
            assert!(matches!(
                parse(&format!(r#"{{"version":1,"ops":[{bad}]}}"#), &p),
                Err(ProposalError::NewHandle(_))
            ));
        }
        let twice = r#"{"version":1,"ops":[{"op":"add_shape","id":"n1","shape":"ellipse"},{"op":"add_card","id":"n1","kind":"text","text":"x"}]}"#;
        assert!(matches!(parse(twice, &p), Err(ProposalError::NewHandle(_))));
        let forward = r#"{"version":1,"ops":[{"op":"add_connector","id":"n1","from":"o1","to":"n2"},{"op":"add_shape","id":"n2","shape":"ellipse"}]}"#;
        assert_eq!(
            parse(forward, &p),
            Err(ProposalError::UnknownHandle("n2".into()))
        );
        let to_connector = r#"{"version":1,"ops":[{"op":"add_connector","id":"n1","from":"o1","to":"o2"},{"op":"add_connector","id":"n2","from":"o1","to":"n1"}]}"#;
        assert!(matches!(
            parse(to_connector, &p),
            Err(ProposalError::Unauthorized { .. })
        ));
    }

    #[test]
    fn enforces_text_rules_and_budgets() {
        let p = topic_policy();
        let one = |op: String| parse(&format!(r#"{{"version":1,"ops":[{op}]}}"#), &p);
        assert!(
            one(format!(
                r#"{{"op":"set_text","target":"t1","text":"{}"}}"#,
                "x".repeat(1024)
            ))
            .is_ok()
        );
        assert!(
            one(format!(
                r#"{{"op":"set_text","target":"t1","text":"{}"}}"#,
                "é".repeat(513)
            ))
            .is_err()
        );
        assert!(one(r#"{"op":"set_text","target":"t1","text":"a\nb"}"#.into()).is_err());
        assert!(one(r#"{"op":"set_text","target":"t1","text":"  "}"#.into()).is_err());
        assert!(one(r#"{"op":"set_text","target":"t1","text":"a\u0007"}"#.into()).is_err());
        assert!(one(r#"{"op":"set_text","target":"t1","text":"a\u202eb"}"#.into()).is_err());
        assert!(
            one(format!(
                r#"{{"op":"append_note","target":"t1","text":"{}"}}"#,
                "x".repeat(MAX_NOTE_BYTES + 1)
            ))
            .is_err()
        );
        let deep = (0..7).fold(r#""leaf""#.to_string(), |acc, i| {
            format!(r#"{{"title":"L{i}","children":[{acc}]}}"#)
        });
        assert_eq!(
            one(format!(
                r#"{{"op":"add_topics","parent":"t1","items":[{deep}]}}"#
            )),
            Err(ProposalError::Limit("6 topic levels"))
        );
        let many = vec![r#""x""#; 21].join(",");
        assert_eq!(
            one(format!(
                r#"{{"op":"add_topics","parent":"t1","items":[{many}]}}"#
            )),
            Err(ProposalError::Limit("the new item budget"))
        );
        assert!(matches!(
            one(r#"{"op":"add_topics","parent":"t2","items":["x"]}"#.into()),
            Err(ProposalError::Unauthorized { .. })
        ));
        assert!(matches!(
            one(r#"{"op":"add_relationship","from":"t1","to":"t3"}"#.into()),
            Err(ProposalError::Unauthorized { .. })
        ));
        let rel = r#"{"op":"add_relationship","from":"t1","to":"t2"}"#;
        assert!(matches!(
            parse(&format!(r#"{{"version":1,"ops":[{rel},{rel}]}}"#), &p),
            Err(ProposalError::Duplicate(_))
        ));
    }

    #[test]
    fn schema_prompt_lists_only_authorized_surface() {
        let s = board_policy().schema_prompt();
        assert!(s.contains("\"op\":\"add_shape\""));
        assert!(!s.contains("append_note"));
        assert!(s.contains("set_text targets: o1"));
        assert!(s.contains("SHAPE values: ellipse, rectangle"));
        assert!(s.contains("Never give positions"));
        assert!(!s.contains("o5"));
    }
}
