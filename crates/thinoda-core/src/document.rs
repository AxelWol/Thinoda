//! [`Document`]: a workbook plus snapshot based undo/redo and dirty tracking.

use crate::board::{
    Band, BoardMember, BoardSettings, CanvasConnector, CanvasGroupId, CanvasObject, CanvasObjectId,
    CanvasObjectKind, Card, Endpoint, ZOrder,
};
use crate::edit::{EditError, EditResult};
use crate::model::TopicId;
use crate::scene_layout::ContainerLayoutPolicy;
use crate::schedule::{Task, WorkCalendar};
use crate::{
    geometry::{Rect, Vec2},
    model::{Presentation, PresentationSource, Sheet, SlideFrame, SlideId, Workbook, ZoneId},
};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const MAX_HISTORY: usize = 300;
/// Approximate memory budget for retained undo and redo snapshots. Shared ink,
/// connector points and embedded resources are counted once across both stacks.
pub const MAX_HISTORY_BYTES: usize = 256 * 1024 * 1024;

/// Read-only final candidate, after structural validation and reconciliation.
#[derive(Debug, Clone, Copy)]
pub enum DocumentEditContext<'a> {
    Sheet {
        label: &'a str,
        index: usize,
        before: &'a Sheet,
        after: &'a Sheet,
    },
    Workbook {
        label: &'a str,
        before: &'a Workbook,
        after: &'a Workbook,
    },
}

/// Runtime policy shared by all document commands, including generic edits.
/// Rejection rolls back the complete transaction before history is recorded.
pub trait DocumentEditValidator: std::fmt::Debug + Send + Sync {
    fn validate(&self, context: DocumentEditContext<'_>) -> EditResult<()>;
}

#[derive(Debug, Clone)]
enum Snapshot {
    Sheet { index: usize, sheet: Box<Sheet> },
    Workbook(Box<Workbook>),
}

#[derive(Debug, Clone)]
struct Entry {
    label: String,
    snapshot: Snapshot,
    state: u64,
    bytes: usize,
}

impl Entry {
    fn new(label: String, snapshot: Snapshot, state: u64) -> Self {
        let bytes = std::mem::size_of::<Self>() + label.len() + snapshot.approx_bytes();
        Self {
            label,
            snapshot,
            state,
            bytes,
        }
    }
}

impl Snapshot {
    fn approx_bytes(&self) -> usize {
        match self {
            Snapshot::Sheet { sheet, .. } => approx_sheet_bytes(sheet),
            Snapshot::Workbook(workbook) => approx_workbook_bytes(workbook),
        }
    }

    fn visit_shared_buffers(&self, visit: &mut impl FnMut(usize, usize)) {
        fn visit_sheet(sheet: &Sheet, visit: &mut impl FnMut(usize, usize)) {
            for object in &sheet.canvas.objects {
                if let Some(rich) = &object.label_rich_text {
                    visit(
                        Arc::as_ptr(rich) as usize,
                        std::mem::size_of::<crate::rich_text::InlineText>()
                            + rich.estimated_heap_bytes(),
                    );
                }
                match &object.kind {
                    CanvasObjectKind::Ink(ink) => {
                        visit(
                            Arc::as_ptr(&ink.points) as *const () as usize,
                            ink.points.len() * std::mem::size_of::<Vec2>(),
                        );
                        if let Some(pressure) = &ink.pressure {
                            visit(
                                Arc::as_ptr(pressure) as *const () as usize,
                                pressure.len() * std::mem::size_of::<f32>(),
                            );
                        }
                    }
                    CanvasObjectKind::Connector(connector) => {
                        if !connector.waypoints.is_empty() {
                            visit(
                                Arc::as_ptr(&connector.waypoints) as *const () as usize,
                                connector.waypoints.len() * std::mem::size_of::<Vec2>(),
                            );
                        }
                        for rich in connector
                            .extra_labels
                            .iter()
                            .filter_map(|label| label.rich_text.as_ref())
                        {
                            visit(
                                Arc::as_ptr(rich) as usize,
                                std::mem::size_of::<crate::rich_text::InlineText>()
                                    + rich.estimated_heap_bytes(),
                            );
                        }
                    }
                    _ => {}
                }
            }
            for resource in sheet.resources.entries.values() {
                let bytes = resource.bytes();
                if !bytes.is_empty() {
                    visit(bytes.as_ptr() as usize, bytes.len());
                }
            }
        }

        match self {
            Snapshot::Sheet { sheet, .. } => visit_sheet(sheet, visit),
            Snapshot::Workbook(workbook) => {
                for sheet in &workbook.sheets {
                    visit_sheet(sheet, visit);
                }
            }
        }
    }
}

fn approx_workbook_bytes(workbook: &Workbook) -> usize {
    std::mem::size_of::<Workbook>()
        + workbook
            .sheets
            .iter()
            .map(approx_sheet_bytes)
            .sum::<usize>()
        + workbook.metadata.creator.len()
        + workbook.metadata.created.as_ref().map_or(0, String::len)
        + workbook.metadata.modified.as_ref().map_or(0, String::len)
        + workbook
            .metadata
            .description
            .as_ref()
            .map_or(0, String::len)
}

fn update_smart_object_revisions(before: &Sheet, after: &mut Sheet) -> Result<(), String> {
    for object in &mut after.canvas.objects {
        if object.smart.is_none() {
            continue;
        }
        let Some(previous) = before.canvas.object(object.id) else {
            if let Some(smart) = &mut object.smart {
                smart.edit_revision = 0;
            }
            continue;
        };
        let Some(previous_smart) = previous.smart.as_ref() else {
            if let Some(smart) = &mut object.smart {
                smart.edit_revision = 0;
            }
            continue;
        };
        let previous_revision = previous_smart.edit_revision;
        let mut previous_state = previous.clone();
        previous_state
            .smart
            .as_mut()
            .expect("checked above")
            .edit_revision = 0;
        let mut current_state = object.clone();
        current_state
            .smart
            .as_mut()
            .expect("checked above")
            .edit_revision = 0;
        let revision = if current_state != previous_state {
            previous_revision
                .checked_add(1)
                .ok_or("Smart Object edit revision is exhausted")?
        } else {
            previous_revision
        };
        if let Some(smart) = &mut object.smart {
            smart.edit_revision = revision;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
struct HistoryAccounting {
    snapshot_bytes: usize,
    shared_bytes: usize,
    buffers: HashMap<usize, (usize, usize)>,
}

impl HistoryAccounting {
    fn add(&mut self, entry: &Entry) {
        self.snapshot_bytes += entry.bytes;
        entry.snapshot.visit_shared_buffers(&mut |pointer, bytes| {
            let allocation = self.buffers.entry(pointer).or_insert_with(|| {
                self.shared_bytes += bytes;
                (0, bytes)
            });
            debug_assert_eq!(allocation.1, bytes);
            allocation.0 += 1;
        });
    }

    fn remove(&mut self, entry: &Entry) {
        self.snapshot_bytes -= entry.bytes;
        entry.snapshot.visit_shared_buffers(&mut |pointer, bytes| {
            let allocation = self
                .buffers
                .get_mut(&pointer)
                .expect("retained history allocation must be accounted");
            debug_assert_eq!(allocation.1, bytes);
            allocation.0 -= 1;
            if allocation.0 == 0 {
                self.shared_bytes -= allocation.1;
                self.buffers.remove(&pointer);
            }
        });
    }

    fn bytes(&self) -> usize {
        self.snapshot_bytes + self.shared_bytes
    }
}

/// Rough heap estimate of a sheet snapshot for the undo budget. Shared (`Arc`) data such
/// as ink points, connector points and resource bytes is excluded here; unique
/// shared buffers are accounted once across the complete undo and redo history.
pub fn approx_sheet_bytes(sheet: &Sheet) -> usize {
    use std::mem::size_of;
    let topics: usize = sheet
        .topics
        .values()
        .map(|t| {
            size_of::<crate::model::Topic>()
                + 48
                + t.title.len()
                + t.children.len() * size_of::<crate::model::TopicId>()
                + t.labels.iter().map(|l| l.len() + 24).sum::<usize>()
                + t.markers.iter().map(|m| m.len() + 24).sum::<usize>()
                + t.marker_colors.len()
                    * (size_of::<usize>() + size_of::<crate::geometry::Color>() + 48)
                + t.notes.as_ref().map_or(0, |notes| notes.len())
                + t.hyperlink.as_ref().map_or(0, |h| h.len())
                + t.image.as_ref().map_or(0, |image| image.len())
                + t.attachment.as_ref().map_or(0, |attachment| {
                    attachment.resource.len() + attachment.name.len()
                })
                + t.style.font_family.as_ref().map_or(0, String::len)
                + t.inline_text.estimated_heap_bytes()
        })
        .sum();
    let objects: usize = sheet
        .canvas
        .objects
        .iter()
        .map(|o| {
            size_of::<crate::board::CanvasObject>()
                + o.label().len()
                + o.alt_text.len()
                + match &o.kind {
                    crate::board::CanvasObjectKind::Ink(s) => {
                        // Point buffers are counted once across both history stacks.
                        2 * size_of::<usize>() * (1 + s.pressure.is_some() as usize)
                    }
                    crate::board::CanvasObjectKind::Connector(c) => {
                        2 * size_of::<usize>() * usize::from(!c.waypoints.is_empty())
                            + c.extra_labels.len() * size_of::<crate::board::ConnectorLabel>()
                            + c.extra_labels
                                .iter()
                                .map(|label| label.text.len())
                                .sum::<usize>()
                    }
                    _ => 0,
                }
        })
        .sum();
    let data_tables_bytes: usize = sheet
        .data_tables
        .values()
        .map(|table| serde_json::to_vec(table).map_or(0, |bytes| bytes.len()))
        .sum();
    let resource_metadata: usize = sheet
        .resources
        .entries
        .iter()
        .map(|(id, resource)| {
            size_of::<crate::resources::Resource>()
                + 48
                + id.len()
                + resource.name.len()
                + resource.media_type.len()
        })
        .sum();
    size_of::<Sheet>()
        + sheet.title.len()
        + sheet.theme.theme_id.len()
        + sheet.theme.font_family.as_ref().map_or(0, String::len)
        + topics
        + objects
        + data_tables_bytes
        + resource_metadata
        + sheet.floating.len() * size_of::<crate::model::TopicId>()
        + sheet.canvas.groups.len() * size_of::<crate::board::CanvasGroup>()
        + sheet.canvas.card_states.len() * size_of::<crate::board::CanvasCardState>()
        + sheet.canvas.scene.containers.len() * (size_of::<CanvasObjectId>() + 48)
        + sheet.canvas.scene.parents.len() * (2 * size_of::<CanvasObjectId>() + 48)
        + sheet.canvas.scene.collapsed.len()
            * (size_of::<CanvasObjectId>() + size_of::<Rect>() + 48)
        + sheet.canvas.scene.layout_policies.len()
            * (size_of::<CanvasObjectId>() + size_of::<ContainerLayoutPolicy>() + 48)
        + sheet
            .canvas
            .scene
            .tables
            .values()
            .map(|table| {
                size_of::<crate::scene_table::SceneTable>()
                    + 48
                    + (table.rows.len() + table.columns.len()) * size_of::<f32>()
                    + table.cells.len() * size_of::<crate::scene_table::SceneTableCell>()
            })
            .sum::<usize>()
        + sheet
            .semantic
            .as_ref()
            .map_or(0, crate::semantic::SemanticModel::estimated_heap_bytes)
        + sheet
            .relationships
            .iter()
            .map(|relationship| size_of::<crate::model::Relationship>() + relationship.title.len())
            .sum::<usize>()
        + sheet
            .boundaries
            .iter()
            .map(|boundary| {
                size_of::<crate::model::Boundary>() + boundary.title.as_ref().map_or(0, String::len)
            })
            .sum::<usize>()
        + sheet.summaries.len() * size_of::<crate::model::Summary>()
        + sheet
            .zones
            .iter()
            .map(|zone| {
                size_of::<crate::model::Zone>()
                    + zone.name.len()
                    + zone.roots.len() * size_of::<crate::model::TopicId>()
                    + zone.objects.len() * size_of::<CanvasObjectId>()
            })
            .sum::<usize>()
        + sheet
            .presentation
            .slides
            .iter()
            .map(|slide| {
                size_of::<crate::model::PresentationSlide>()
                    + slide.title.len()
                    + slide.hidden_topics.len() * size_of::<crate::model::TopicId>()
            })
            .sum::<usize>()
        + sheet.scheduling.tasks.len()
            * (size_of::<crate::model::TopicId>() + size_of::<Task>() + 48)
        + sheet.scheduling.dependencies.len() * size_of::<crate::schedule::TaskDependency>()
        + sheet.scheduling.calendar.exceptions.len()
            * (size_of::<crate::schedule::LocalDate>() + size_of::<bool>() + 48)
}

#[derive(Debug)]
struct DocumentInstance(u64);

impl Default for DocumentInstance {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut current = NEXT.load(Ordering::Relaxed);
        loop {
            let next = current
                .checked_add(1)
                .expect("document instance identifiers exhausted");
            match NEXT.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return Self(current),
                Err(observed) => current = observed,
            }
        }
    }
}

impl Clone for DocumentInstance {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// Editable document with undo history.
#[derive(Debug, Clone)]
pub struct Document {
    instance: DocumentInstance,
    workbook: Workbook,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    history: HistoryAccounting,
    state: u64,
    next_state: u64,
    saved_state: u64,
    sheet_order: u64,
    history_budget: usize,
    edit_validator: Option<Arc<dyn DocumentEditValidator>>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Workbook::default())
    }
}

impl Document {
    pub fn new(workbook: Workbook) -> Self {
        Self {
            instance: DocumentInstance::default(),
            workbook,
            undo: Vec::new(),
            redo: Vec::new(),
            history: HistoryAccounting::default(),
            state: 0,
            next_state: 1,
            saved_state: 0,
            sheet_order: 0,
            history_budget: MAX_HISTORY_BYTES,
            edit_validator: None,
        }
    }

    /// Approximate bytes held by the undo and redo stacks.
    pub fn history_bytes(&self) -> usize {
        self.history.bytes()
    }

    /// Overrides the history budget. The nearest undo and redo entries are
    /// retained even when their combined size exceeds the budget.
    pub fn set_history_byte_budget(&mut self, bytes: usize) {
        self.history_budget = bytes;
        self.trim_history();
    }

    fn trim_history(&mut self) {
        while self.history.bytes() > self.history_budget
            || self.undo.len() + self.redo.len() > MAX_HISTORY
        {
            let remove_undo = match (self.undo.len() > 1, self.redo.len() > 1) {
                (true, true) => self.undo.len() >= self.redo.len(),
                (true, false) => true,
                (false, true) => false,
                (false, false) => break,
            };
            let removed = if remove_undo {
                self.undo.remove(0)
            } else {
                self.redo.remove(0)
            };
            self.history.remove(&removed);
        }
    }

    pub fn workbook(&self) -> &Workbook {
        &self.workbook
    }

    /// Installs a document-wide policy; `None` explicitly restores unbound editing.
    /// Clones, previews and replacements retain it. History replay does not
    /// revalidate previously accepted snapshots.
    pub fn set_edit_validator(&mut self, validator: Option<Arc<dyn DocumentEditValidator>>) {
        self.edit_validator = validator;
    }

    /// Independent working copy with the same content state, but no copied undo history.
    pub fn preview(&self) -> Self {
        Self {
            instance: DocumentInstance::default(),
            workbook: self.workbook.clone(),
            undo: Vec::new(),
            redo: Vec::new(),
            history: HistoryAccounting::default(),
            state: self.state,
            next_state: self.next_state,
            saved_state: self.saved_state,
            sheet_order: self.sheet_order,
            history_budget: self.history_budget,
            edit_validator: self.edit_validator.clone(),
        }
    }

    pub fn sheet(&self) -> &Sheet {
        self.workbook.active()
    }

    pub fn active_index(&self) -> usize {
        self.workbook
            .active_sheet
            .min(self.workbook.sheets.len() - 1)
    }

    /// Switching sheets is a view change and therefore not undoable.
    pub fn set_active(&mut self, index: usize) {
        if index < self.workbook.sheets.len() {
            self.workbook.active_sheet = index;
        }
    }

    /// Opaque id of the current content state (changes on every edit/undo/redo).
    pub fn state_id(&self) -> u64 {
        self.state
    }

    /// Changes whenever an index may refer to another sheet than before: after adding,
    /// removing, moving or reloading sheets, also by undo and redo. Edits of the content
    /// keep it.
    pub fn sheet_order_id(&self) -> u64 {
        self.sheet_order
    }

    /// Opaque identity of this in-memory document, distinct for clones and replacements.
    pub fn instance_id(&self) -> u64 {
        self.instance.0
    }

    pub fn is_dirty(&self) -> bool {
        self.state != self.saved_state
    }

    pub fn mark_saved(&mut self) {
        self.saved_state = self.state;
    }

    /// Marks the document as modified without an undo entry (e.g. recovered documents).
    pub fn mark_dirty(&mut self) {
        self.state = self.bump();
    }

    fn bump(&mut self) -> u64 {
        let s = self.next_state;
        self.next_state += 1;
        s
    }

    fn push(&mut self, label: &str, snapshot: Snapshot) {
        for entry in self.redo.drain(..) {
            self.history.remove(&entry);
        }
        let entry = Entry::new(label.to_string(), snapshot, self.state);
        self.history.add(&entry);
        self.undo.push(entry);
        self.trim_history();
        self.state = self.bump();
    }

    /// Edits the active sheet. Closure, structural or policy errors restore the
    /// sheet without recording history or discarding redo.
    pub fn edit_sheet<T>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Sheet) -> EditResult<T>,
    ) -> EditResult<T> {
        let index = self.active_index();
        let before = self.workbook.sheets[index].clone();
        match f(&mut self.workbook.sheets[index]) {
            Ok(v) => {
                if let Err(error) =
                    update_smart_object_revisions(&before, &mut self.workbook.sheets[index])
                {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Err(error) =
                    crate::scene_table::reconcile_content(&before, &mut self.workbook.sheets[index])
                {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Err(error) =
                    crate::sankey::reconcile(&before, &mut self.workbook.sheets[index])
                {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Err(error) = crate::fim::reconcile(&before, &mut self.workbook.sheets[index])
                {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error.to_string()));
                }
                let resources = if self.workbook.sheets[index].resources != before.resources {
                    self.workbook.validate_resources()
                } else {
                    self.workbook.sheets[index].validate_resource_references()
                };
                if let Err(error) = resources {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                // Deleting a connector target converts the end to a point in this edit.
                let sheet = &mut self.workbook.sheets[index];
                if let Err(error) = sheet.fix_dangling_endpoints(&before) {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Err(error) = crate::board::validate_board(sheet) {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Some(semantic) = &sheet.semantic
                    && let Err(error) = semantic.validate(sheet)
                {
                    self.workbook.sheets[index] = before;
                    return Err(EditError::Invalid(error));
                }
                if let Some(validator) = &self.edit_validator
                    && let Err(error) = validator.validate(DocumentEditContext::Sheet {
                        label,
                        index,
                        before: &before,
                        after: &self.workbook.sheets[index],
                    })
                {
                    self.workbook.sheets[index] = before;
                    return Err(error);
                }
                if self.workbook.sheets[index] != before {
                    self.push(
                        label,
                        Snapshot::Sheet {
                            index,
                            sheet: Box::new(before),
                        },
                    );
                }
                Ok(v)
            }
            Err(e) => {
                self.workbook.sheets[index] = before;
                Err(e)
            }
        }
    }

    /// Edits the whole workbook (sheet add/remove/reorder, metadata).
    /// Rejection restores all content, including metadata and active sheet.
    pub fn edit_book<T>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Workbook) -> EditResult<T>,
    ) -> EditResult<T> {
        let before = self.workbook.clone();
        let sheets = &before.sheets;
        match f(&mut self.workbook) {
            Ok(v) => {
                if self.workbook.sheets.is_empty() {
                    self.workbook = before;
                    return Err(EditError::Invalid(
                        "a workbook needs at least one sheet".into(),
                    ));
                }
                self.workbook.active_sheet = self
                    .workbook
                    .active_sheet
                    .min(self.workbook.sheets.len() - 1);
                for (index, sheet) in self.workbook.sheets.iter_mut().enumerate() {
                    let original = sheets
                        .iter()
                        .find(|old| old.fim.is_some() && old.fim == sheet.fim)
                        .or_else(|| {
                            sheets.iter().find(|old| {
                                old.fim
                                    .as_ref()
                                    .zip(sheet.fim.as_ref())
                                    .is_some_and(|(a, b)| a.original_bytes() == b.original_bytes())
                            })
                        })
                        .or_else(|| {
                            sheets.get(index).filter(|old| {
                                old.fim.is_some()
                                    && sheet.fim.is_none()
                                    && !sheets.iter().any(|s| s.fim.is_none() && s == sheet)
                            })
                        });
                    let result = if let Some(original) = original {
                        crate::fim::reconcile(original, sheet)
                    } else {
                        crate::fim::validate_projection(sheet)
                    };
                    if let Err(error) = result {
                        self.workbook = before;
                        return Err(EditError::Invalid(error.to_string()));
                    }
                }
                if let Err(error) = self.workbook.validate_resources() {
                    self.workbook = before;
                    return Err(EditError::Invalid(error));
                }
                for (index, sheet) in self.workbook.sheets.iter_mut().enumerate() {
                    // IDs are sheet-scoped: moving, copying or deleting a
                    // complete sheet must not compare its graph with whatever
                    // unrelated sheet previously occupied this array index.
                    let flow_edit =
                        sheet.has_sankey() || sheets.get(index).is_some_and(Sheet::has_sankey);
                    let unchanged_graph = flow_edit
                        && sheets.iter().any(|old| {
                            old.root == sheet.root
                                && old.sankey == sheet.sankey
                                && old.canvas == sheet.canvas
                                && old.topics == sheet.topics
                        });
                    if flow_edit
                        && !unchanged_graph
                        && let Some(old) = sheets.get(index)
                        && let Err(error) = crate::sankey::reconcile(old, sheet)
                    {
                        self.workbook = before;
                        return Err(EditError::Invalid(error));
                    }
                    if let Some(old) = sheets.get(index)
                        && let Err(error) = sheet.fix_dangling_endpoints(old)
                    {
                        self.workbook = before;
                        return Err(EditError::Invalid(error));
                    }
                    if let Err(error) = crate::board::validate_board(sheet) {
                        self.workbook = before;
                        return Err(EditError::Invalid(error));
                    }
                }
                if let Some(validator) = &self.edit_validator
                    && let Err(error) = validator.validate(DocumentEditContext::Workbook {
                        label,
                        before: &before,
                        after: &self.workbook,
                    })
                {
                    self.workbook = before;
                    return Err(error);
                }
                if self.workbook.sheets != before.sheets
                    || self.workbook.metadata != before.metadata
                {
                    if self.workbook.sheets.len() != before.sheets.len() {
                        self.sheet_order += 1;
                    }
                    self.push(label, Snapshot::Workbook(Box::new(before)));
                }
                Ok(v)
            }
            Err(e) => {
                self.workbook = before;
                Err(e)
            }
        }
    }

    fn swap(&mut self, snapshot: Snapshot) -> Snapshot {
        match snapshot {
            Snapshot::Workbook(workbook) => {
                self.sheet_order += 1;
                Snapshot::Workbook(Box::new(std::mem::replace(&mut self.workbook, *workbook)))
            }
            Snapshot::Sheet { index, sheet } => {
                let index = index.min(self.workbook.sheets.len() - 1);
                let cur = std::mem::replace(&mut self.workbook.sheets[index], *sheet);
                self.workbook.active_sheet = index;
                Snapshot::Sheet {
                    index,
                    sheet: Box::new(cur),
                }
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        let Some(e) = self.undo.pop() else {
            return false;
        };
        self.history.remove(&e);
        let snap = self.swap(e.snapshot);
        let entry = Entry::new(e.label, snap, self.state);
        self.history.add(&entry);
        self.redo.push(entry);
        self.state = e.state;
        self.trim_history();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(e) = self.redo.pop() else {
            return false;
        };
        self.history.remove(&e);
        let snap = self.swap(e.snapshot);
        let entry = Entry::new(e.label, snap, self.state);
        self.history.add(&entry);
        self.undo.push(entry);
        self.trim_history();
        self.state = e.state;
        true
    }

    /// Trusted reset of the whole workbook and history, retaining the policy.
    /// This does not invoke validation; use `reload` for a guarded replacement.
    pub fn replace(&mut self, workbook: Workbook) {
        let budget = self.history_budget;
        let validator = self.edit_validator.clone();
        *self = Document::new(workbook);
        self.history_budget = budget;
        self.edit_validator = validator;
    }

    /// Reloads complete content as one undoable action, including workbook metadata.
    pub fn reload(&mut self, workbook: Workbook) -> EditResult<()> {
        workbook.validate().map_err(EditError::Invalid)?;
        if let Some(validator) = &self.edit_validator {
            validator.validate(DocumentEditContext::Workbook {
                label: "Reload file",
                before: &self.workbook,
                after: &workbook,
            })?;
        }
        if self.workbook != workbook {
            let previous = std::mem::replace(&mut self.workbook, workbook);
            self.sheet_order += 1;
            self.push("Reload file", Snapshot::Workbook(Box::new(previous)));
        }
        self.mark_saved();
        Ok(())
    }

    pub fn add_sheet(&mut self, sheet: Sheet) -> EditResult<usize> {
        self.edit_book("Add sheet", |wb| {
            wb.sheets.push(sheet);
            wb.active_sheet = wb.sheets.len() - 1;
            Ok(wb.active_sheet)
        })
    }

    /// Appends complete sheets in a single transaction; topic IDs are sheet-scoped.
    pub fn merge_sheets(&mut self, sheets: Vec<Sheet>) -> EditResult<usize> {
        if sheets.is_empty() {
            return Err(EditError::Empty);
        }
        for sheet in &sheets {
            sheet.validate().map_err(EditError::Invalid)?;
        }
        self.edit_book("Merge Map Files", |workbook| {
            let first = workbook.sheets.len();
            workbook.sheets.extend(sheets);
            workbook.active_sheet = first;
            Ok(first)
        })
    }

    pub fn remove_sheet(&mut self, index: usize) -> EditResult<()> {
        self.edit_book("Delete sheet", |wb| {
            if index >= wb.sheets.len() {
                return Err(EditError::NotFound);
            }
            wb.sheets.remove(index);
            if wb.active_sheet >= index && wb.active_sheet > 0 {
                wb.active_sheet -= 1;
            }
            Ok(())
        })
    }

    pub fn duplicate_sheet(&mut self, index: usize) -> EditResult<usize> {
        self.edit_book("Duplicate sheet", |wb| {
            let mut s = wb.sheets.get(index).cloned().ok_or(EditError::NotFound)?;
            s.title = format!("{} (copy)", s.title);
            for zone in &mut s.zones {
                zone.drawio_source_id = None;
            }
            for topic in s.topics.values_mut() {
                topic.drawio_source_id = None;
            }
            for group in &mut s.canvas.groups {
                group.drawio_source_id = None;
            }
            wb.sheets.insert(index + 1, s);
            wb.active_sheet = index + 1;
            Ok(index + 1)
        })
    }

    pub fn move_sheet(&mut self, from: usize, to: usize) -> EditResult<()> {
        self.edit_book("Move sheet", |wb| {
            if from >= wb.sheets.len() || to >= wb.sheets.len() {
                return Err(EditError::NotFound);
            }
            let s = wb.sheets.remove(from);
            wb.sheets.insert(to, s);
            wb.active_sheet = to;
            Ok(())
        })?;
        self.sheet_order += u64::from(from != to);
        Ok(())
    }

    pub fn set_task(&mut self, topic: crate::model::TopicId, task: Option<Task>) -> EditResult<()> {
        self.edit_sheet("Edit task", |sheet| {
            sheet
                .set_task(topic, task)
                .map_err(|error| EditError::Invalid(error.to_string()))
        })
    }

    pub fn set_work_calendar(&mut self, calendar: WorkCalendar) -> EditResult<()> {
        self.edit_sheet("Edit work calendar", |sheet| {
            sheet
                .set_work_calendar(calendar)
                .map_err(|error| EditError::Invalid(error.to_string()))
        })
    }

    pub fn add_task_dependency(
        &mut self,
        predecessor: crate::model::TopicId,
        successor: crate::model::TopicId,
    ) -> EditResult<()> {
        self.edit_sheet("Add task dependency", |sheet| {
            sheet
                .add_task_dependency(predecessor, successor)
                .map_err(|error| EditError::Invalid(error.to_string()))
        })
    }

    pub fn remove_task_dependency(
        &mut self,
        predecessor: crate::model::TopicId,
        successor: crate::model::TopicId,
    ) -> EditResult<()> {
        self.edit_sheet("Remove task dependency", |sheet| {
            sheet
                .remove_task_dependency(predecessor, successor)
                .map_err(|error| EditError::Invalid(error.to_string()))
        })
    }

    pub fn create_zone(
        &mut self,
        name: &str,
        roots: Vec<crate::model::TopicId>,
        frame: Rect,
    ) -> EditResult<ZoneId> {
        self.edit_sheet("Create zone", |sheet| {
            sheet
                .create_zone(name, roots, frame)
                .map_err(EditError::Invalid)
        })
    }

    pub fn create_board_frame(&mut self, name: &str, frame: Rect) -> EditResult<ZoneId> {
        self.edit_sheet("Create frame", |sheet| {
            sheet
                .create_board_frame(name, frame)
                .map_err(EditError::Invalid)
        })
    }

    pub fn rename_zone(&mut self, id: ZoneId, name: &str) -> EditResult<()> {
        self.edit_sheet("Rename zone", |sheet| {
            sheet.rename_zone(id, name).map_err(EditError::Invalid)
        })
    }

    pub fn set_zone_roots(
        &mut self,
        id: ZoneId,
        roots: Vec<crate::model::TopicId>,
    ) -> EditResult<()> {
        self.edit_sheet("Move topics to zone", |sheet| {
            sheet.set_zone_roots(id, roots).map_err(EditError::Invalid)
        })
    }

    pub fn reorder_zone(&mut self, id: ZoneId, index: usize) -> EditResult<()> {
        self.edit_sheet("Reorder zones", |sheet| {
            sheet.reorder_zone(id, index).map_err(EditError::Invalid)
        })
    }

    pub fn set_zone_members(
        &mut self,
        id: ZoneId,
        roots: Vec<crate::model::TopicId>,
        objects: Vec<CanvasObjectId>,
    ) -> EditResult<()> {
        self.edit_sheet("Change zone membership", |sheet| {
            sheet
                .set_zone_members(id, roots, objects)
                .map_err(EditError::Invalid)
        })
    }

    pub fn move_zone(&mut self, id: ZoneId, delta: Vec2) -> EditResult<()> {
        self.edit_sheet("Move zone", |sheet| {
            sheet.move_zone(id, delta).map_err(EditError::Invalid)
        })
    }

    pub fn resize_zone(&mut self, id: ZoneId, size: Vec2) -> EditResult<()> {
        self.edit_sheet("Resize zone", |sheet| {
            sheet.resize_zone(id, size).map_err(EditError::Invalid)
        })
    }

    pub fn remove_zone(&mut self, id: ZoneId) -> EditResult<()> {
        self.edit_sheet("Delete zone", |sheet| {
            sheet.remove_zone(id).map_err(EditError::Invalid)
        })
    }

    pub fn replace_presentation(&mut self, presentation: Presentation) -> EditResult<()> {
        self.edit_sheet("Edit presentation", |sheet| {
            sheet
                .replace_presentation(presentation)
                .map_err(EditError::Invalid)
        })
    }

    pub fn add_presentation_slide(
        &mut self,
        title: &str,
        source: PresentationSource,
        frame: SlideFrame,
    ) -> EditResult<SlideId> {
        self.edit_sheet("Add presentation slide", |sheet| {
            sheet
                .add_presentation_slide(title, source, frame)
                .map_err(EditError::Invalid)
        })
    }

    pub fn rename_presentation_slide(&mut self, id: SlideId, title: &str) -> EditResult<()> {
        self.edit_sheet("Rename presentation slide", |sheet| {
            sheet
                .rename_presentation_slide(id, title)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_presentation_slide_frame(
        &mut self,
        id: SlideId,
        frame: SlideFrame,
    ) -> EditResult<()> {
        self.edit_sheet("Frame presentation slide", |sheet| {
            sheet
                .set_presentation_slide_frame(id, frame)
                .map_err(EditError::Invalid)
        })
    }

    pub fn reorder_presentation_slide(&mut self, id: SlideId, index: usize) -> EditResult<()> {
        self.edit_sheet("Reorder presentation", |sheet| {
            sheet
                .reorder_presentation_slide(id, index)
                .map_err(EditError::Invalid)
        })
    }

    pub fn remove_presentation_slide(&mut self, id: SlideId) -> EditResult<()> {
        self.edit_sheet("Delete presentation slide", |sheet| {
            sheet
                .remove_presentation_slide(id)
                .map_err(EditError::Invalid)
        })
    }

    /// Hides the central topic, first moving any content to a floating topic (one undo
    /// step). Returns the new floating topic, if one was created.
    pub fn hide_central_topic(&mut self) -> EditResult<Option<TopicId>> {
        self.edit_sheet("Hide central topic", |sheet| {
            sheet.hide_central_topic().map_err(EditError::Invalid)
        })
    }

    pub fn show_central_topic(&mut self) -> EditResult<()> {
        self.edit_sheet("Show central topic", |sheet| {
            sheet.show_central_topic();
            Ok(())
        })
    }

    pub fn set_board_settings(&mut self, settings: BoardSettings) -> EditResult<()> {
        self.edit_sheet("Board settings", |sheet| {
            sheet
                .set_board_settings(settings)
                .map_err(EditError::Invalid)
        })
    }

    pub fn add_card(&mut self, title: &str, center: Vec2, card: Card) -> EditResult<TopicId> {
        self.edit_sheet("Add card", |sheet| {
            sheet
                .add_card(title, center, card)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_topic_card(&mut self, id: TopicId, card: Option<Card>) -> EditResult<()> {
        let label = if card.is_some() {
            "Edit card"
        } else {
            "Convert card to topic"
        };
        self.edit_sheet(label, |sheet| {
            sheet.set_topic_card(id, card).map_err(EditError::Invalid)
        })
    }

    pub fn add_canvas_object(&mut self, object: CanvasObject) -> EditResult<CanvasObjectId> {
        let label = match object.kind {
            CanvasObjectKind::Shape { .. } => "Add shape",
            CanvasObjectKind::Ink(_) => "Draw",
            CanvasObjectKind::Connector(_) => "Add connector",
        };
        self.edit_sheet(label, |sheet| {
            sheet.add_canvas_object(object).map_err(EditError::Invalid)
        })
    }

    pub fn add_smart_object(
        &mut self,
        object: CanvasObject,
        table: crate::data_table::DataTable,
    ) -> EditResult<CanvasObjectId> {
        self.edit_sheet("Add Smart Object", |sheet| {
            sheet
                .add_smart_object(object, table)
                .map_err(EditError::Invalid)
        })
    }

    /// Adds `object` plus `connector` ending at it, as one undoable edit
    /// (draw.io's clone-and-connect). `connector.to` is replaced by the new object.
    pub fn add_connected_canvas_object(
        &mut self,
        object: CanvasObject,
        mut connector: CanvasConnector,
    ) -> EditResult<(CanvasObjectId, CanvasObjectId)> {
        self.edit_sheet("Add connected shape", |sheet| {
            let id = sheet
                .add_canvas_object(object)
                .map_err(EditError::Invalid)?;
            connector.to = Endpoint::Object(id);
            let edge = sheet
                .add_canvas_object(CanvasObject::connector(connector))
                .map_err(EditError::Invalid)?;
            Ok((id, edge))
        })
    }

    pub fn remove_canvas_objects(&mut self, ids: &[CanvasObjectId]) -> EditResult<()> {
        self.edit_sheet("Delete objects", |sheet| {
            sheet.remove_canvas_objects(ids).map_err(EditError::Invalid)
        })
    }

    pub fn move_canvas_objects(&mut self, ids: &[CanvasObjectId], delta: Vec2) -> EditResult<()> {
        self.edit_sheet("Move objects", |sheet| {
            sheet
                .move_canvas_objects(ids, delta)
                .map_err(EditError::Invalid)
        })
    }

    /// Moves a mixed board selection, expanding groups in one undoable edit.
    pub fn move_board_members(&mut self, members: &[BoardMember], delta: Vec2) -> EditResult<()> {
        self.edit_sheet("Move board items", |sheet| {
            sheet
                .move_board_members(members, delta)
                .map_err(EditError::Invalid)
        })
    }

    /// Deletes a mixed board selection, expanding groups in one undoable edit.
    pub fn remove_board_members(&mut self, members: &[BoardMember]) -> EditResult<()> {
        self.edit_sheet("Delete board items", |sheet| {
            sheet
                .remove_board_members(members)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_container(&mut self, id: CanvasObjectId, enabled: bool) -> EditResult<()> {
        self.edit_sheet("Change container state", |sheet| {
            sheet
                .set_canvas_container(id, enabled)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_container_layout_policy(
        &mut self,
        id: CanvasObjectId,
        policy: Option<ContainerLayoutPolicy>,
    ) -> EditResult<()> {
        self.edit_sheet("Set container layout policy", |sheet| {
            sheet
                .set_canvas_container_layout_policy(id, policy)
                .map_err(EditError::Invalid)
        })
    }

    pub fn layout_canvas_container(&mut self, id: CanvasObjectId) -> EditResult<()> {
        self.edit_sheet("Arrange container contents", |sheet| {
            sheet
                .layout_canvas_container(id)
                .map_err(EditError::Invalid)
        })
    }

    pub fn reparent_canvas_objects(
        &mut self,
        ids: &[CanvasObjectId],
        target: Option<CanvasObjectId>,
    ) -> EditResult<()> {
        self.edit_sheet("Change parent container", |sheet| {
            sheet
                .reparent_canvas_objects(ids, target)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_container_collapsed(
        &mut self,
        id: CanvasObjectId,
        compact: Option<Rect>,
    ) -> EditResult<()> {
        self.edit_sheet(
            if compact.is_some() {
                "Collapse container"
            } else {
                "Expand container"
            },
            |sheet| {
                sheet
                    .set_canvas_container_collapsed(id, compact)
                    .map_err(EditError::Invalid)
            },
        )
    }

    pub fn resize_canvas_object(&mut self, id: CanvasObjectId, rect: Rect) -> EditResult<()> {
        self.edit_sheet("Resize object", |sheet| {
            sheet
                .resize_canvas_object(id, rect)
                .map_err(EditError::Invalid)
        })
    }

    pub fn rotate_canvas_object(&mut self, id: CanvasObjectId, degrees: f32) -> EditResult<()> {
        self.edit_sheet("Rotate object", |sheet| {
            sheet
                .rotate_canvas_object(id, degrees)
                .map_err(EditError::Invalid)
        })
    }

    pub fn update_canvas_object(
        &mut self,
        label: &str,
        id: CanvasObjectId,
        f: impl FnOnce(&mut CanvasObject),
    ) -> EditResult<()> {
        self.edit_sheet(label, |sheet| {
            sheet
                .update_canvas_object(id, f)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_object_label(
        &mut self,
        label: &str,
        id: CanvasObjectId,
        text: &str,
    ) -> EditResult<()> {
        self.edit_sheet(label, |sheet| {
            let mut object = sheet
                .canvas
                .object(id)
                .cloned()
                .ok_or(EditError::NotFound)?;
            object.set_label(text).map_err(EditError::Invalid)?;
            sheet
                .update_canvas_object(id, |current| *current = object)
                .map_err(EditError::Invalid)
        })
    }

    /// Changes a card title and its inline formatting in one undoable edit.
    pub fn set_card_title_with_rich_text(
        &mut self,
        id: TopicId,
        title: &str,
        rich: crate::rich_text::InlineText,
    ) -> EditResult<()> {
        self.edit_sheet("Edit card title", |sheet| {
            sheet.set_card_title_with_rich_text(id, title, rich)
        })
    }

    /// Changes a canvas label and its inline formatting in one undoable edit.
    pub fn set_canvas_object_label_with_rich_text(
        &mut self,
        label: &str,
        id: CanvasObjectId,
        text: &str,
        rich: Option<crate::rich_text::InlineText>,
    ) -> EditResult<()> {
        self.edit_sheet(label, |sheet| {
            let mut object = sheet
                .canvas
                .object(id)
                .cloned()
                .ok_or(EditError::NotFound)?;
            object
                .set_label_with_rich_text(text, rich)
                .map_err(EditError::Invalid)?;
            sheet
                .update_canvas_object(id, |current| *current = object)
                .map_err(EditError::Invalid)
        })
    }

    /// Changes one positioned connector label and its formatting as one undoable edit.
    pub fn set_canvas_extra_connector_label_with_rich_text(
        &mut self,
        label: &str,
        id: CanvasObjectId,
        index: usize,
        text: &str,
        rich: Option<crate::rich_text::InlineText>,
    ) -> EditResult<()> {
        self.edit_sheet(label, |sheet| {
            let mut object = sheet
                .canvas
                .object(id)
                .cloned()
                .ok_or(EditError::NotFound)?;
            let CanvasObjectKind::Connector(connector) = &mut object.kind else {
                return Err(EditError::Invalid("Object is not a connector".into()));
            };
            connector
                .extra_labels
                .get_mut(index)
                .ok_or(EditError::NotFound)?
                .set_text_with_rich_text(text.to_owned(), rich)
                .map_err(EditError::Invalid)?;
            sheet
                .update_canvas_object(id, |current| *current = object)
                .map_err(EditError::Invalid)
        })
    }

    /// Applies one edit to several objects as a single atomic, undoable step.
    pub fn update_canvas_objects(
        &mut self,
        label: &str,
        ids: &[CanvasObjectId],
        mut f: impl FnMut(&mut CanvasObject),
    ) -> EditResult<()> {
        self.edit_sheet(label, |sheet| {
            for &id in ids {
                sheet
                    .update_canvas_object(id, &mut f)
                    .map_err(EditError::Invalid)?;
            }
            Ok(())
        })
    }

    pub fn reorder_canvas_objects(
        &mut self,
        ids: &[CanvasObjectId],
        order: ZOrder,
    ) -> EditResult<()> {
        let label = match order {
            ZOrder::Forward => "Bring forward",
            ZOrder::Backward => "Send backward",
            ZOrder::Front => "Bring to front",
            ZOrder::Back => "Send to back",
        };
        self.edit_sheet(label, |sheet| {
            sheet
                .reorder_canvas_objects(ids, order)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_band(&mut self, ids: &[CanvasObjectId], band: Band) -> EditResult<()> {
        let label = match band {
            Band::Below => "Move behind map",
            Band::Above => "Move in front of map",
        };
        self.edit_sheet(label, |sheet| {
            sheet.set_canvas_band(ids, band).map_err(EditError::Invalid)
        })
    }

    pub fn group_canvas_objects(&mut self, ids: &[CanvasObjectId]) -> EditResult<CanvasGroupId> {
        self.edit_sheet("Group", |sheet| {
            sheet.group_canvas_objects(ids).map_err(EditError::Invalid)
        })
    }

    pub fn group_board_members(&mut self, members: &[BoardMember]) -> EditResult<CanvasGroupId> {
        self.edit_sheet("Group", |sheet| {
            sheet
                .group_board_members(members)
                .map_err(EditError::Invalid)
        })
    }

    pub fn ungroup_board_members(&mut self, group: CanvasGroupId) -> EditResult<()> {
        self.edit_sheet("Ungroup", |sheet| {
            sheet
                .ungroup_board_members(group)
                .map_err(EditError::Invalid)
        })
    }

    pub fn ungroup_canvas_objects(&mut self, group: CanvasGroupId) -> EditResult<()> {
        self.edit_sheet("Ungroup", |sheet| {
            sheet
                .ungroup_canvas_objects(group)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_objects_locked(
        &mut self,
        ids: &[CanvasObjectId],
        locked: bool,
    ) -> EditResult<()> {
        self.edit_sheet(if locked { "Lock" } else { "Unlock" }, |sheet| {
            sheet
                .set_canvas_objects_locked(ids, locked)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_board_members_locked(
        &mut self,
        members: &[BoardMember],
        locked: bool,
    ) -> EditResult<()> {
        self.edit_sheet(if locked { "Lock" } else { "Unlock" }, |sheet| {
            sheet
                .set_board_members_locked(members, locked)
                .map_err(EditError::Invalid)
        })
    }

    pub fn set_canvas_group_locked(
        &mut self,
        group: CanvasGroupId,
        locked: bool,
    ) -> EditResult<()> {
        self.edit_sheet(if locked { "Lock" } else { "Unlock" }, |sheet| {
            sheet
                .set_canvas_group_locked(group, locked)
                .map_err(EditError::Invalid)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_object_is_one_undoable_edit_and_rolls_back_on_failure() {
        use crate::board::ShapeKind;
        let mut document = Document::default();
        let source = document
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Ellipse,
                Rect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 60.0)),
            ))
            .unwrap();
        let before = document.workbook().clone();
        let clone = CanvasObject::shape(
            ShapeKind::Ellipse,
            Rect::from_min_size(Vec2::new(200.0, 0.0), Vec2::new(100.0, 60.0)),
        );
        let (id, edge) = document
            .add_connected_canvas_object(
                clone,
                CanvasConnector::new(Endpoint::Object(source), Endpoint::Point(Vec2::ZERO)),
            )
            .unwrap();
        let CanvasObjectKind::Connector(connector) =
            &document.sheet().canvas.object(edge).unwrap().kind
        else {
            panic!("expected a connector");
        };
        assert_eq!(connector.from, Endpoint::Object(source));
        assert_eq!(connector.to, Endpoint::Object(id));
        assert!(document.undo());
        assert_eq!(document.workbook(), &before);

        let mut invalid = CanvasObject::shape(ShapeKind::Ellipse, Rect::default());
        invalid.rotation = f32::NAN;
        assert!(
            document
                .add_connected_canvas_object(
                    invalid,
                    CanvasConnector::new(Endpoint::Object(source), Endpoint::Point(Vec2::ZERO)),
                )
                .is_err()
        );
        assert_eq!(document.workbook(), &before);
    }

    #[test]
    fn document_instance_identity_is_stable_and_distinct_for_copies_and_replacement() {
        let mut document = Document::default();
        let original = document.instance_id();
        assert_ne!(document.clone().instance_id(), original);
        assert_ne!(document.preview().instance_id(), original);
        document.mark_dirty();
        assert_eq!(document.instance_id(), original);
        let mut external = Workbook::default();
        external.metadata.creator = "External".into();
        document.reload(external).unwrap();
        assert_eq!(document.instance_id(), original);
        assert!(document.undo());
        assert_eq!(document.instance_id(), original);
        assert!(document.redo());
        assert_eq!(document.instance_id(), original);
        document.replace(Workbook::default());
        assert_ne!(document.instance_id(), original);
    }

    #[test]
    fn reload_is_one_undo_step_including_metadata_and_restores_dirty_edits() {
        let mut doc = Document::default();
        let root = doc.sheet().root;
        doc.edit_sheet("Local edit", |sheet| sheet.set_title(root, "Unsaved"))
            .unwrap();
        let local = doc.workbook().clone();
        let mut external = Workbook::default();
        external.metadata.creator = "External".into();
        doc.reload(external.clone()).unwrap();
        assert_eq!(doc.workbook(), &external);
        assert!(!doc.is_dirty());
        assert!(doc.undo());
        assert_eq!(doc.workbook(), &local);
        assert!(doc.is_dirty());
        assert!(doc.redo());
        assert_eq!(doc.workbook(), &external);
        assert!(!doc.is_dirty());
    }

    #[test]
    fn invalid_reload_preserves_content_and_history() {
        let mut doc = Document::default();
        let local = doc.workbook().clone();
        let mut invalid = Workbook::default();
        invalid.sheets.clear();
        assert!(doc.reload(invalid).is_err());
        assert_eq!(doc.workbook(), &local);
        assert!(!doc.can_undo());
    }

    #[test]
    fn preview_preserves_content_state_without_sharing_history() {
        let mut doc = Document::default();
        let root = doc.sheet().root;
        doc.edit_sheet("First", |sheet| sheet.insert_child(root, "First"))
            .unwrap();
        doc.mark_saved();
        doc.edit_sheet("Second", |sheet| sheet.insert_child(root, "Second"))
            .unwrap();
        assert!(doc.undo());
        let content = doc.workbook().clone();
        let state = doc.state_id();
        let mut preview = doc.preview();
        assert_eq!(preview.workbook(), &content);
        assert_eq!(preview.state_id(), state);
        assert_eq!(preview.is_dirty(), doc.is_dirty());
        assert!(!preview.can_undo());
        assert!(!preview.can_redo());
        preview
            .edit_sheet("Proposal", |sheet| sheet.insert_child(root, "Proposal"))
            .unwrap();
        assert!(preview.is_dirty());
        assert_ne!(preview.state_id(), state);
        assert_eq!(doc.workbook(), &content);
        assert_eq!(doc.state_id(), state);
        assert_eq!(doc.undo_label(), Some("First"));
        assert_eq!(doc.redo_label(), Some("Second"));
        assert!(doc.redo());
        assert!(
            doc.sheet()
                .topics
                .values()
                .any(|topic| topic.title == "Second")
        );
        assert!(
            !doc.sheet()
                .topics
                .values()
                .any(|topic| topic.title == "Proposal")
        );
    }

    #[test]
    fn merge_validates_every_sheet_before_mutation_and_undoes_once() {
        let mut doc = Document::default();
        let before = doc.workbook().clone();
        let state = doc.state_id();
        let mut invalid = Sheet::new("Invalid", "Root");
        invalid.topics.clear();
        assert!(
            doc.merge_sheets(vec![Sheet::new("Valid", "Root"), invalid])
                .is_err()
        );
        assert!(doc.merge_sheets(vec![]).is_err());
        assert_eq!(doc.state_id(), state);
        assert_eq!(doc.workbook(), &before);
        let sheet = Sheet::new("Duplicate title", "Root");
        doc.merge_sheets(vec![sheet.clone(), sheet.clone()])
            .unwrap();
        assert_eq!(doc.active_index(), 1);
        assert_eq!(doc.workbook().sheets[1..], [sheet.clone(), sheet]);
        let merged = doc.workbook().clone();
        assert!(doc.undo());
        assert_eq!(doc.workbook(), &before);
        assert!(doc.redo());
        assert_eq!(doc.workbook(), &merged);
    }

    #[test]
    fn edit_undo_redo_and_dirty() {
        let mut d = Document::default();
        assert!(!d.is_dirty());
        let root = d.sheet().root;
        let n = d.sheet().topic_count();
        let id = d.edit_sheet("Add", |s| s.insert_child(root, "X")).unwrap();
        assert!(d.is_dirty());
        assert_eq!(d.sheet().topic_count(), n + 1);
        assert_eq!(d.undo_label(), Some("Add"));
        assert!(d.undo());
        assert!(!d.is_dirty());
        assert!(!d.sheet().contains(id));
        assert!(d.redo());
        assert!(d.sheet().contains(id));
        assert!(d.is_dirty());
        d.mark_saved();
        assert!(!d.is_dirty());
        d.undo();
        assert!(d.is_dirty());
    }

    #[test]
    fn failed_edit_rolls_back() {
        let mut d = Document::default();
        let root = d.sheet().root;
        let before = d.sheet().clone();
        let r = d.edit_sheet("Bad", |s| {
            s.insert_child(root, "temp")?;
            s.remove_topics(&[root])
        });
        assert!(r.is_err());
        assert_eq!(d.sheet(), &before);
        assert!(!d.can_undo());
    }

    #[test]
    fn noop_edit_records_nothing() {
        let mut d = Document::default();
        let root = d.sheet().root;
        let title = d.sheet().root_topic().title.clone();
        d.edit_sheet("Rename", |s| s.set_title(root, &title))
            .unwrap();
        assert!(!d.can_undo());
        assert!(!d.is_dirty());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut d = Document::default();
        let root = d.sheet().root;
        d.edit_sheet("A", |s| s.insert_child(root, "A")).unwrap();
        d.undo();
        assert!(d.can_redo());
        d.edit_sheet("B", |s| s.insert_child(root, "B")).unwrap();
        assert!(!d.can_redo());
    }

    #[test]
    fn duplicate_sheet_clears_zone_source_ownership_and_undo_restores_it() {
        let mut sheet = Sheet::new("Board", "Root");
        sheet
            .create_board_frame(
                "Lane",
                crate::Rect::from_min_size(crate::Vec2::ZERO, crate::Vec2::new(300.0, 200.0)),
            )
            .unwrap();
        sheet.zones[0].drawio_source_id = Some("source-zone".into());
        let mut document = Document::new(Workbook::new(sheet));
        document.duplicate_sheet(0).unwrap();
        assert_eq!(
            document.workbook().sheets[0].zones[0]
                .drawio_source_id
                .as_deref(),
            Some("source-zone")
        );
        assert!(
            document.workbook().sheets[1].zones[0]
                .drawio_source_id
                .is_none()
        );
        assert!(document.undo());
        assert_eq!(
            document.sheet().zones[0].drawio_source_id.as_deref(),
            Some("source-zone")
        );
        assert!(document.redo());
        assert!(
            document.workbook().sheets[1].zones[0]
                .drawio_source_id
                .is_none()
        );
    }

    #[test]
    fn topic_source_ownership_follows_moves_but_not_copies() {
        let mut sheet = Sheet::new("Board", "Root");
        let root = sheet.root;
        let card = sheet
            .add_card(
                "Card",
                crate::Vec2::new(100.0, 100.0),
                crate::Card::new(crate::CardKind::Text, crate::Vec2::new(120.0, 60.0)),
            )
            .unwrap();
        sheet.topic_mut(card).unwrap().drawio_source_id = Some("private-source".into());
        let mut document = Document::new(Workbook::new(sheet));
        document
            .edit_sheet("Move", |sheet| sheet.move_topic(card, root, 0))
            .unwrap();
        assert_eq!(
            document
                .sheet()
                .topic(card)
                .unwrap()
                .drawio_source_id
                .as_deref(),
            Some("private-source")
        );
        let duplicate = document
            .edit_sheet("Duplicate", |sheet| sheet.duplicate(card))
            .unwrap();
        assert!(
            document
                .sheet()
                .topic(duplicate)
                .unwrap()
                .drawio_source_id
                .is_none()
        );
        assert!(document.undo());
        assert!(document.undo());
        assert_eq!(
            document
                .sheet()
                .topic(card)
                .unwrap()
                .drawio_source_id
                .as_deref(),
            Some("private-source")
        );
        document.duplicate_sheet(0).unwrap();
        assert!(
            document.workbook().sheets[1]
                .topic(card)
                .unwrap()
                .drawio_source_id
                .is_none()
        );
        assert!(
            document.workbook().masked_copy().sheets[0]
                .topic(card)
                .unwrap()
                .drawio_source_id
                .is_none()
        );
    }

    #[test]
    fn group_source_ownership_clears_on_copy_and_returns_on_undo() {
        let mut sheet = Sheet::new("Board", "Root");
        let first = sheet
            .add_card(
                "A",
                crate::Vec2::ZERO,
                crate::Card::new(crate::CardKind::Text, crate::Vec2::new(120.0, 60.0)),
            )
            .unwrap();
        let second = sheet
            .add_card(
                "B",
                crate::Vec2::new(150.0, 0.0),
                crate::Card::new(crate::CardKind::Text, crate::Vec2::new(120.0, 60.0)),
            )
            .unwrap();
        let group = sheet
            .group_board_members(&[
                crate::board::BoardMember::Card(first),
                crate::board::BoardMember::Card(second),
            ])
            .unwrap();
        sheet.canvas.groups[0].drawio_source_id = Some("private-group".into());
        let mut document = Document::new(Workbook::new(sheet));
        document
            .edit_sheet("Ungroup", |sheet| {
                sheet
                    .ungroup_board_members(group)
                    .map_err(crate::EditError::Invalid)
            })
            .unwrap();
        assert!(document.sheet().canvas.groups.is_empty());
        assert!(document.undo());
        assert_eq!(
            document.sheet().canvas.groups[0]
                .drawio_source_id
                .as_deref(),
            Some("private-group")
        );
        document.duplicate_sheet(0).unwrap();
        assert!(
            document.workbook().sheets[1].canvas.groups[0]
                .drawio_source_id
                .is_none()
        );
        assert!(
            document.workbook().masked_copy().sheets[0].canvas.groups[0]
                .drawio_source_id
                .is_none()
        );
    }

    #[test]
    fn sheet_management_is_undoable() {
        let mut d = Document::default();
        d.add_sheet(Sheet::new("Two", "R2")).unwrap();
        assert_eq!(d.workbook().sheets.len(), 2);
        assert_eq!(d.active_index(), 1);
        d.duplicate_sheet(1).unwrap();
        assert_eq!(d.workbook().sheets.len(), 3);
        d.move_sheet(2, 0).unwrap();
        assert_eq!(d.workbook().sheets[0].title, "Two (copy)");
        d.remove_sheet(0).unwrap();
        d.remove_sheet(0).unwrap();
        assert!(d.remove_sheet(0).is_err()); // last sheet stays
        assert_eq!(d.workbook().sheets.len(), 1);
        while d.undo() {}
        assert_eq!(d.workbook().sheets.len(), 1);
        assert_eq!(d.workbook().sheets[0].title, "Map 1");
        assert!(!d.is_dirty());
    }

    #[test]
    fn undo_restores_edited_sheet_even_if_other_active() {
        let mut d = Document::default();
        let root = d.sheet().root;
        d.edit_sheet("A", |s| s.set_title(root, "changed")).unwrap();
        d.add_sheet(Sheet::new("Two", "R2")).unwrap();
        d.undo(); // removes sheet two
        d.undo(); // restores title on sheet 0
        assert_eq!(d.active_index(), 0);
        assert_ne!(d.sheet().root_topic().title, "changed");
    }

    #[test]
    fn history_is_capped() {
        let mut d = Document::default();
        let root = d.sheet().root;
        for i in 0..(MAX_HISTORY + 20) {
            d.edit_sheet("t", |s| s.set_title(root, &i.to_string()))
                .unwrap();
        }
        let mut n = 0;
        while d.undo() {
            n += 1;
        }
        assert_eq!(n, MAX_HISTORY);
    }

    #[test]
    fn history_respects_byte_budget() {
        let mut d = Document::default();
        let root = d.sheet().root;
        d.edit_sheet("Big", |s| {
            for i in 0..200 {
                s.insert_child(root, &format!("topic {i}"))?;
            }
            Ok(())
        })
        .unwrap();
        for i in 0..10 {
            d.edit_sheet("t", |s| s.set_title(root, &i.to_string()))
                .unwrap();
        }
        let per_entry = approx_sheet_bytes(d.sheet());
        assert!(d.history_bytes() >= 10 * per_entry);
        d.set_history_byte_budget(per_entry * 3);
        assert!(d.history_bytes() <= per_entry * 3 + per_entry / 10);
        let mut n = 0;
        while d.undo() {
            n += 1;
        }
        assert!((2..=3).contains(&n), "{n}");
        // A single entry larger than the budget is still kept.
        d.set_history_byte_budget(1);
        d.redo();
        d.edit_sheet("t", |s| s.set_title(root, "last")).unwrap();
        assert!(d.undo());
        assert!(!d.undo());
    }

    #[test]
    fn scene_layout_policies_are_counted_in_history_size() {
        use crate::scene_layout::{ContainerLayout, HeaderPolicy, HeaderSide};

        let mut sheet = Sheet::new("Layout history", "Root");
        let container = sheet
            .add_canvas_object(CanvasObject::shape(
                crate::board::ShapeKind::Rectangle,
                Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 100.0)),
            ))
            .unwrap();
        sheet.set_canvas_container(container, true).unwrap();
        let before = approx_sheet_bytes(&sheet);
        sheet
            .set_canvas_container_layout_policy(
                container,
                Some(ContainerLayoutPolicy {
                    header: HeaderPolicy {
                        side: HeaderSide::Top,
                        extent: 24.0,
                    },
                    layout: ContainerLayout::Free,
                }),
            )
            .unwrap();

        assert_eq!(
            approx_sheet_bytes(&sheet) - before,
            std::mem::size_of::<CanvasObjectId>()
                + std::mem::size_of::<ContainerLayoutPolicy>()
                + 48
        );
    }

    #[test]
    fn socio_technical_model_is_counted_in_history_size() {
        let mut sheet = Sheet::new("Semantic history", "Root");
        let before = approx_sheet_bytes(&sheet);
        let mut semantic = crate::semantic::SemanticModel::default();
        semantic.entities.insert(
            crate::semantic::SemanticEntityId(2),
            crate::semantic::SemanticEntity::Participant(crate::semantic::Participant {
                kind: crate::semantic::ParticipantKind::Human,
                name: "Case worker".repeat(200),
                description: "Reviews incoming requests".repeat(200),
            }),
        );
        sheet.semantic = Some(semantic);

        assert!(
            approx_sheet_bytes(&sheet)
                > before
                    + "Case worker".repeat(200).len()
                    + "Reviews incoming requests".repeat(200).len()
        );
    }

    #[test]
    fn shared_ink_buffers_are_counted_once_and_moved_buffers_are_counted() {
        use crate::board::{InkStroke, InkTool};
        let mut d = Document::default();
        let points: Vec<Vec2> = (0..20_000).map(|i| Vec2::new(i as f32, 0.0)).collect();
        for _ in 0..10 {
            d.add_canvas_object(CanvasObject::ink(InkStroke::new(
                InkTool::Pen,
                crate::geometry::Color::rgb(0, 0, 0),
                2.0,
                points.clone(),
            )))
            .unwrap();
        }
        let ink_bytes = 20_000 * std::mem::size_of::<Vec2>();
        let before = d.history_bytes();
        let first = d.sheet().canvas.objects[0].id;
        for _ in 0..50 {
            d.move_canvas_objects(&[first], Vec2::new(1.0, 0.0))
                .unwrap();
            d.rotate_canvas_object(d.sheet().canvas.objects[1].id, 1.0)
                .unwrap();
        }
        // Moving the stroke allocates new point buffers, which remain live in older snapshots.
        // Rotation snapshots still share their point buffers and must not double-count them.
        assert!(
            d.history_bytes() - before >= 40 * ink_bytes,
            "history delta {}, one stroke {}",
            d.history_bytes() - before,
            ink_bytes
        );
        assert!(approx_sheet_bytes(d.sheet()) < 64 * 1024);
    }

    #[test]
    fn shared_connector_waypoints_are_counted_once_in_history() {
        let mut document = Document::default();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        connector.waypoints = vec![Vec2::new(30.0, 40.0); 1_024].into();
        let pointer = Arc::as_ptr(&connector.waypoints) as *const () as usize;
        let bytes = connector.waypoints.len() * std::mem::size_of::<Vec2>();
        let id = document
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        for index in 0..5 {
            document
                .update_canvas_object("Edit", id, |object| object.alt_text = index.to_string())
                .unwrap();
        }
        assert_eq!(document.history.buffers.get(&pointer), Some(&(5, bytes)));
        assert_eq!(document.history.shared_bytes, bytes);

        document
            .move_canvas_objects(&[id], Vec2::new(10.0, 0.0))
            .unwrap();
        document
            .update_canvas_object("Edit", id, |object| object.alt_text = "Moved".into())
            .unwrap();
        assert_eq!(document.history.shared_bytes, bytes * 2);
        assert!(document.undo());
        assert!(document.undo());
        let CanvasObjectKind::Connector(connector) =
            &document.sheet().canvas.object(id).unwrap().kind
        else {
            panic!("expected connector");
        };
        assert_eq!(connector.waypoints[0], Vec2::new(30.0, 40.0));
        assert_eq!(
            Arc::as_ptr(&connector.waypoints) as *const () as usize,
            pointer
        );
    }

    #[test]
    fn shared_extra_label_formatting_is_counted_once_per_history_buffer() {
        use crate::board::ConnectorLabel;

        let mut rich = crate::InlineText::default();
        rich.update_range("Label", 0..5, |style| style.bold = Some(true))
            .unwrap();
        let rich = Arc::new(rich);
        let pointer = Arc::as_ptr(&rich) as usize;
        let bytes = std::mem::size_of::<crate::InlineText>() + rich.estimated_heap_bytes();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        connector.extra_labels.push(ConnectorLabel {
            text: "Label".into(),
            rich_text: Some(rich.clone()),
            ..Default::default()
        });
        let mut document = Document::default();
        let id = document
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        for index in 0..5 {
            document
                .update_canvas_object("Edit", id, |object| object.alt_text = index.to_string())
                .unwrap();
        }
        assert_eq!(document.history.buffers.get(&pointer), Some(&(5, bytes)));
        assert_eq!(document.history.shared_bytes, bytes);
        let mut updated = (*rich).clone();
        updated
            .update_range("Label", 0..5, |style| style.italic = Some(true))
            .unwrap();
        let updated_bytes =
            std::mem::size_of::<crate::InlineText>() + updated.estimated_heap_bytes();
        document
            .set_canvas_extra_connector_label_with_rich_text(
                "Format",
                id,
                0,
                "Label",
                Some(updated),
            )
            .unwrap();
        document
            .update_canvas_object("Edit", id, |object| object.alt_text = "After".into())
            .unwrap();
        assert_eq!(document.history.shared_bytes, bytes + updated_bytes);
    }

    #[test]
    fn incremental_history_accounting_matches_retained_buffers() {
        use crate::board::{InkStroke, InkTool};
        use std::collections::HashSet;

        fn expected(document: &Document) -> usize {
            let mut seen = HashSet::new();
            let mut bytes = 0;
            for entry in document.undo.iter().chain(&document.redo) {
                bytes += entry.bytes;
                entry.snapshot.visit_shared_buffers(&mut |pointer, size| {
                    if seen.insert(pointer) {
                        bytes += size;
                    }
                });
            }
            bytes
        }

        let mut document = Document::default();
        let mut ink = InkStroke::new(
            InkTool::Pen,
            crate::geometry::Color::rgb(0, 0, 0),
            2.0,
            vec![Vec2::ZERO, Vec2::new(40.0, 0.0)],
        );
        ink.pressure = Some(vec![0.2, 0.8].into());
        let first = document.add_canvas_object(CanvasObject::ink(ink)).unwrap();
        let shared = document.sheet().canvas.object(first).unwrap().clone();
        document.add_canvas_object(shared).unwrap();
        document.duplicate_sheet(0).unwrap();
        for _ in 0..5 {
            document
                .move_canvas_objects(&[first], Vec2::new(2.0, 0.0))
                .unwrap();
            assert_eq!(document.history_bytes(), expected(&document));
        }
        for _ in 0..3 {
            assert!(document.undo());
            assert_eq!(document.history_bytes(), expected(&document));
        }
        let cloned = document.clone();
        assert_eq!(cloned.history_bytes(), expected(&cloned));
        for _ in 0..2 {
            assert!(document.redo());
            assert_eq!(document.history_bytes(), expected(&document));
        }
        document.set_history_byte_budget(document.history_bytes() / 2);
        assert_eq!(document.history_bytes(), expected(&document));
        assert!(document.redo());
        assert_eq!(document.history_bytes(), expected(&document));
        let root = document.sheet().root;
        document
            .edit_sheet("Title", |sheet| sheet.set_title(root, "Fresh"))
            .unwrap();
        assert!(!document.can_redo());
        assert_eq!(document.history_bytes(), expected(&document));
    }

    #[test]
    fn history_budget_trims_distinct_moved_ink_buffers() {
        use crate::board::{InkStroke, InkTool};
        let mut d = Document::default();
        let points: Vec<Vec2> = (0..1_000).map(|i| Vec2::new(i as f32, 0.0)).collect();
        let id = d
            .add_canvas_object(CanvasObject::ink(InkStroke::new(
                InkTool::Pen,
                crate::geometry::Color::rgb(0, 0, 0),
                2.0,
                points,
            )))
            .unwrap();
        for _ in 0..10 {
            d.move_canvas_objects(&[id], Vec2::new(1.0, 0.0)).unwrap();
        }

        let one_stroke = 1_000 * std::mem::size_of::<Vec2>();
        d.set_history_byte_budget(one_stroke * 2);
        assert!(d.history_bytes() <= one_stroke * 2);
    }

    #[test]
    fn zone_and_presentation_edits_are_undoable_and_atomic() {
        let mut doc = Document::default();
        let floating = doc
            .edit_sheet("Add floating", |sheet| {
                Ok(sheet.add_floating("Floating", Vec2::new(120.0, 120.0)))
            })
            .unwrap();
        let zone = doc
            .create_zone(
                "Ideas",
                vec![floating],
                Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 200.0)),
            )
            .unwrap();
        assert_eq!(doc.sheet().zones[0].id, zone);
        assert!(doc.undo());
        assert!(doc.sheet().zones.is_empty());
        assert!(doc.redo());
        let moved_position = Vec2::new(140.0, 120.0);
        doc.move_zone(zone, Vec2::new(20.0, 0.0)).unwrap();
        assert_eq!(
            doc.sheet().topic(floating).unwrap().position,
            Some(moved_position)
        );
        assert!(doc.undo());
        assert_eq!(
            doc.sheet().topic(floating).unwrap().position,
            Some(Vec2::new(120.0, 120.0))
        );
        let state = doc.state_id();
        assert!(doc.resize_zone(zone, Vec2::new(99.0, 200.0)).is_err());
        assert_eq!(doc.state_id(), state);
        assert_eq!(doc.sheet().zones[0].frame.size, Vec2::new(200.0, 200.0));
        let slide = doc
            .add_presentation_slide(
                "Ideas",
                crate::model::PresentationSource::Zone(zone),
                Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 200.0)),
            )
            .unwrap();
        doc.reorder_presentation_slide(slide, 0).unwrap();
        doc.remove_zone(zone).unwrap();
        assert!(doc.sheet().presentation.slides.is_empty());
        assert!(doc.undo());
        assert_eq!(doc.sheet().presentation.slides.len(), 1);
        assert!(
            doc.sheet()
                .zones
                .iter()
                .any(|candidate| candidate.id == zone)
        );
        assert!(doc.sheet().contains(floating));
    }

    #[test]
    fn transferring_zone_membership_is_undoable() {
        let mut doc = Document::default();
        let (first, second) = doc
            .edit_sheet("Add floating topics", |sheet| {
                Ok((
                    sheet.add_floating("First", Vec2::new(100.0, 120.0)),
                    sheet.add_floating("Second", Vec2::new(220.0, 120.0)),
                ))
            })
            .unwrap();
        let target = doc
            .create_zone(
                "Target",
                vec![first],
                Rect::from_min_size(Vec2::ZERO, Vec2::new(180.0, 160.0)),
            )
            .unwrap();
        let source = doc
            .create_zone(
                "Source",
                vec![second],
                Rect::from_min_size(Vec2::new(200.0, 0.0), Vec2::new(180.0, 160.0)),
            )
            .unwrap();
        let slide = doc
            .add_presentation_slide(
                "Source",
                crate::model::PresentationSource::Zone(source),
                Rect::from_min_size(Vec2::new(200.0, 0.0), Vec2::new(180.0, 160.0)),
            )
            .unwrap();

        doc.set_zone_roots(target, vec![second]).unwrap();
        assert!(doc.sheet().zones.iter().all(|zone| zone.id != source));
        assert!(doc.sheet().presentation.slides.is_empty());
        assert!(doc.undo());
        assert!(doc.sheet().zones.iter().any(|zone| zone.id == source));
        assert_eq!(doc.sheet().presentation.slides[0].id, slide);
        assert_eq!(doc.sheet().zones[0].roots, vec![first]);
        assert!(doc.redo());
        assert_eq!(doc.sheet().zones.len(), 1);
        assert_eq!(doc.sheet().zones[0].roots, vec![second]);
    }
}
