//! Bidirectional interactive part selection, in-place text editing, and
//! structural keyboard/API editing for SmartArt diagram Smart Objects.

use egui::{Color32, Id, Key, Modifiers, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use thinoda_core::{
    CanvasObjectId, Document, EditError, EditResult, Sheet, Vec2,
    board::{BoardMember, rotate_around},
    data_table::{Cell, ColumnId, DataTableRecord, RowId},
    smart_diagram::{
        AddNodePosition, TITLE_ROLE, add_diagram_node, delete_diagram_node, demote_diagram_node,
        move_diagram_sibling, promote_diagram_node, set_part_field,
    },
    smart_object::SmartObjectRevision,
    smart_view::{SceneRect, SmartMarkFamily, builtin_smart_view, resolve_smart_view_definition},
};

use crate::{CanvasOutput, MapView, smart_object};

#[derive(Clone)]
pub(crate) struct SmartPartEdit {
    pub object: CanvasObjectId,
    pub row: RowId,
    pub column: ColumnId,
    pub original: String,
    pub text: String,
    pub base_revision: SmartObjectRevision,
    pub doc_instance: u64,
    pub sheet_index: usize,
    pub focus_pending: bool,
    pub ime_composing: bool,
}

#[derive(Default)]
pub(crate) struct SmartPartState {
    pub active: Option<(CanvasObjectId, RowId)>,
    pub edit: Option<SmartPartEdit>,
}

pub(crate) fn editor_id() -> Id {
    Id::unique("thinoda_smart_part_editor")
}

/// Checks that `id` is an unambiguous, ungrouped, unlocked SmartArt diagram object.
pub(crate) fn is_unlocked_diagram(sheet: &Sheet, id: CanvasObjectId) -> bool {
    let Some(object) = sheet.canvas.object(id) else {
        return false;
    };
    let Some(smart) = object.smart.as_ref() else {
        return false;
    };
    let Ok(expanded) = sheet.expand_board_selection(&[BoardMember::Object(id)]) else {
        return false;
    };
    if expanded.as_slice() != [BoardMember::Object(id)] {
        return false;
    }
    if sheet.is_board_member_locked(BoardMember::Object(id)) {
        return false;
    }
    matches!(
        resolve_smart_view_definition(&smart.view, &sheet.resources),
        Ok(Some(def)) if def.mark == SmartMarkFamily::Diagram
    )
}

/// Returns the single selected unlocked diagram object, if unambiguous.
pub(crate) fn single_unlocked_diagram(sheet: &Sheet, view: &MapView) -> Option<CanvasObjectId> {
    if !view.selection.is_empty() || view.selected_object.is_some() {
        return None;
    }
    let [id] = view.board_selection.as_slice() else {
        return None;
    };
    is_unlocked_diagram(sheet, *id).then_some(*id)
}

fn part_rows_in_scene(
    ctx: &egui::Context,
    sheet: &Sheet,
    id: CanvasObjectId,
    dark: bool,
) -> Vec<(RowId, SceneRect, SceneRect, Option<String>)> {
    let Some(object) = sheet.canvas.object(id) else {
        return Vec::new();
    };
    let Some((_, scene)) = smart_object::cached_scene(ctx, sheet, object, dark, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for hit in scene.hit_regions {
        if let Some(row) = hit.row {
            let edit = hit.edit_bounds.unwrap_or(hit.bounds);
            out.push((row, hit.bounds, edit, hit.link));
        }
    }
    out
}

fn row_exists(sheet: &Sheet, id: CanvasObjectId, row_id: RowId) -> bool {
    let Some(table_id) = sheet
        .canvas
        .object(id)
        .and_then(|obj| obj.smart.as_ref())
        .map(|smart| smart.table)
    else {
        return false;
    };
    let Some(DataTableRecord::Typed(table)) = sheet.data_tables.get(&table_id) else {
        return false;
    };
    table.rows.iter().any(|row| row.id == row_id)
}

pub(crate) fn active_part(sheet: &Sheet, view: &MapView) -> Option<(CanvasObjectId, RowId)> {
    let (obj_id, row_id) = view.board_input.smart_part.active?;
    if single_unlocked_diagram(sheet, view) != Some(obj_id) {
        return None;
    }
    row_exists(sheet, obj_id, row_id).then_some((obj_id, row_id))
}

pub(crate) fn begin_edit(
    view: &mut MapView,
    doc: &Document,
    object_id: CanvasObjectId,
    row_id: RowId,
) -> bool {
    let sheet = doc.sheet();
    if !is_unlocked_diagram(sheet, object_id) {
        return false;
    }
    let Some(smart) = sheet
        .canvas
        .object(object_id)
        .and_then(|o| o.smart.as_ref())
    else {
        return false;
    };
    let Some(title_col) = smart
        .bindings
        .get(TITLE_ROLE)
        .and_then(|cols| cols.first().copied())
    else {
        return false;
    };
    let Some(DataTableRecord::Typed(table)) = sheet.data_tables.get(&smart.table) else {
        return false;
    };
    let Some(col_idx) = table.columns.iter().position(|c| c.id == title_col) else {
        return false;
    };
    let Some(row) = table.rows.iter().find(|r| r.id == row_id) else {
        return false;
    };
    let Ok(base_revision) = sheet.smart_object_revision(object_id) else {
        return false;
    };
    let text = match &row.cells[col_idx] {
        Cell::Text(s) => s.clone(),
        Cell::Empty => String::new(),
        Cell::Invalid { raw, .. } => raw.clone(),
        _ => return false,
    };
    view.board_input.smart_part.active = Some((object_id, row_id));
    view.board_input.smart_part.edit = Some(SmartPartEdit {
        object: object_id,
        row: row_id,
        column: title_col,
        original: text.clone(),
        text,
        base_revision,
        doc_instance: doc.instance_id(),
        sheet_index: doc.active_index(),
        focus_pending: true,
        ime_composing: false,
    });
    true
}

pub(crate) fn commit_edit(view: &mut MapView, doc: &mut Document) -> EditResult<bool> {
    let Some(edit) = view.board_input.smart_part.edit.clone() else {
        return Ok(false);
    };
    if edit.text == edit.original {
        view.board_input.smart_part.edit = None;
        return Ok(false);
    }
    if doc.instance_id() != edit.doc_instance || doc.active_index() != edit.sheet_index {
        return Err(EditError::Invalid(
            "SmartArt diagram is no longer on the active sheet".into(),
        ));
    }
    if !is_unlocked_diagram(doc.sheet(), edit.object) {
        return Err(EditError::Invalid(
            "SmartArt diagram is locked or unavailable".into(),
        ));
    }
    let current_rev = doc
        .sheet()
        .smart_object_revision(edit.object)
        .map_err(EditError::Invalid)?;
    if current_rev != edit.base_revision {
        return Err(EditError::Invalid(
            "SmartArt diagram changed while editing; changes were not overwritten".into(),
        ));
    }
    doc.edit_sheet("Edit SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(edit.object, |_, table, _, _| {
                let value = if edit.text.is_empty() {
                    Cell::Empty
                } else {
                    Cell::Text(edit.text.clone())
                };
                table.set_cell(edit.row, edit.column, value)
            })
            .map_err(EditError::Invalid)
    })?;
    view.board_input.smart_part.edit = None;
    Ok(true)
}

pub(crate) fn add_part(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    anchor: Option<RowId>,
    position: AddNodePosition,
    default_title: &str,
) -> EditResult<RowId> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    let new_row = doc.edit_sheet("Add SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, alloc_col, alloc_row| {
                add_diagram_node(
                    table,
                    &mut smart.bindings,
                    anchor,
                    position,
                    default_title,
                    &mut || alloc_col(),
                    &mut || alloc_row(),
                )
            })
            .map_err(EditError::Invalid)
    })?;
    view.board_input.smart_part.active = Some((object_id, new_row));
    Ok(new_row)
}

pub(crate) fn delete_part(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    row_id: RowId,
) -> EditResult<()> {
    view.board_input.smart_part.edit = None;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    let next = doc.edit_sheet("Delete SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, _, _| {
                delete_diagram_node(table, &smart.bindings, row_id)
            })
            .map_err(EditError::Invalid)
    })?;
    view.board_input.smart_part.active = next.map(|r| (object_id, r));
    Ok(())
}

pub(crate) fn promote_part(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    row_id: RowId,
) -> EditResult<bool> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    doc.edit_sheet("Promote SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, _, _| {
                promote_diagram_node(table, &mut smart.bindings, row_id)
            })
            .map_err(EditError::Invalid)
    })
}

pub(crate) fn demote_part(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    row_id: RowId,
) -> EditResult<bool> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    doc.edit_sheet("Demote SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, alloc_col, _| {
                demote_diagram_node(table, &mut smart.bindings, row_id, &mut || alloc_col())
            })
            .map_err(EditError::Invalid)
    })
}

pub(crate) fn move_part(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    row_id: RowId,
    earlier: bool,
) -> EditResult<bool> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    doc.edit_sheet("Reorder SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, _, _| {
                move_diagram_sibling(table, &smart.bindings, row_id, earlier)
            })
            .map_err(EditError::Invalid)
    })
}

pub(crate) fn edit_part_field(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    row_id: RowId,
    role: &str,
    value: Cell,
) -> EditResult<()> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    doc.edit_sheet("Edit SmartArt item", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, table, alloc_col, _| {
                set_part_field(table, &mut smart.bindings, row_id, role, value, &mut || {
                    alloc_col()
                })
            })
            .map_err(EditError::Invalid)
    })
}

pub(crate) fn switch_layout(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
    definition_id: &str,
) -> EditResult<()> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    let target = builtin_smart_view("thinoda.smart", definition_id)
        .ok_or_else(|| EditError::Invalid("unknown SmartArt layout".into()))?;
    doc.edit_sheet("Change SmartArt layout", |sheet| {
        sheet
            .switch_smart_object_view(object_id, target)
            .map_err(EditError::Invalid)
    })
}

pub(crate) fn toggle_reverse(
    view: &mut MapView,
    doc: &mut Document,
    object_id: CanvasObjectId,
) -> EditResult<bool> {
    commit_edit(view, doc)?;
    if !is_unlocked_diagram(doc.sheet(), object_id) {
        return Err(EditError::Invalid("SmartArt diagram is locked".into()));
    }
    doc.edit_sheet("Reverse SmartArt direction", |sheet| {
        sheet
            .edit_smart_diagram(object_id, |smart, _, _, _| {
                let next = !smart
                    .options
                    .get("reverse")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                smart
                    .options
                    .insert("reverse".into(), serde_json::Value::Bool(next));
                Ok(next)
            })
            .map_err(EditError::Invalid)
    })
}

/// Handles click/double-click on a Smart Object when `id` was hit by the pointer.
/// Returns `true` if Smart Object interaction handled the event (suppressing generic board label edit).
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_object_click(
    ctx: &egui::Context,
    doc: &mut Document,
    view: &mut MapView,
    id: CanvasObjectId,
    screen_point: Pos2,
    double_clicked: bool,
    secondary_clicked: bool,
    was_single_selected: bool,
    multi_modifier: bool,
    out: &mut CanvasOutput,
) -> bool {
    let is_smart = doc
        .sheet()
        .canvas
        .object(id)
        .is_some_and(|obj| obj.smart.is_some());
    if !is_smart {
        if let Err(error) = commit_edit(view, doc) {
            out.error = Some(error);
        }
        view.board_input.smart_part.active = None;
        return false;
    }

    if let Err(error) = commit_edit(view, doc) {
        out.error = Some(error);
    }

    if !is_unlocked_diagram(doc.sheet(), id) || multi_modifier {
        view.board_input.smart_part.active = None;
        // Suppress opening generic board shape label edit on double-click of charts/timelines.
        return double_clicked;
    }

    let sheet_point = view.xf().sheet(screen_point);
    let hit =
        doc.sheet().canvas.object(id).and_then(|obj| {
            smart_object::hit_test_part(ctx, doc.sheet(), obj, sheet_point, view.dark)
        });

    if double_clicked {
        if let Some(part) = hit
            && let Some(row_id) = part.row
        {
            begin_edit(view, doc, id, row_id);
        }
        return true;
    }

    if secondary_clicked {
        if let Some(part) = hit
            && let Some(row_id) = part.row
        {
            view.board_input.smart_part.active = Some((id, row_id));
        }
        return false;
    }

    // Single click: if already selected as the single diagram, select the clicked part!
    if was_single_selected {
        view.board_input.smart_part.active = hit.and_then(|part| part.row.map(|r| (id, r)));
    } else {
        view.board_input.smart_part.active = None;
    }
    false
}

/// Handles keyboard shortcuts for State A (Enter on diagram) and State B (part selected).
/// Never consumes Tab/Shift+Tab so canvas focus traversal cannot trap keyboard users.
pub(crate) fn handle_keyboard(
    ui: &Ui,
    doc: &mut Document,
    view: &mut MapView,
    out: &mut CanvasOutput,
) -> bool {
    if view.board_input.smart_part.edit.is_some() {
        return true;
    }
    let Some(obj_id) = single_unlocked_diagram(doc.sheet(), view) else {
        view.board_input.smart_part.active = None;
        return false;
    };
    let ctx = ui.ctx();
    let parts = part_rows_in_scene(ctx, doc.sheet(), obj_id, view.dark);

    let Some((_, row_id)) = active_part(doc.sheet(), view) else {
        // State A: whole diagram selected. Enter/F2 enters part selection on first part.
        if !parts.is_empty()
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Enter)
                    || i.consume_key(Modifiers::NONE, Key::F2)
            })
        {
            view.board_input.smart_part.active = Some((obj_id, parts[0].0));
            return true;
        }
        return false;
    };

    // State B: a part is active!
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        view.board_input.smart_part.active = None;
        return true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
        if let Some((_, _, _, Some(link))) = parts.iter().find(|p| p.0 == row_id) {
            out.open_link = Some(link.clone());
        }
        return true;
    }
    if ctx.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::F2)
    }) {
        begin_edit(view, doc, obj_id, row_id);
        return true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Insert)) {
        match add_part(
            view,
            doc,
            obj_id,
            Some(row_id),
            AddNodePosition::Child,
            "New item",
        ) {
            Ok(new_row) => {
                begin_edit(view, doc, obj_id, new_row);
            }
            Err(error) => out.error = Some(error),
        }
        return true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Insert)) {
        match add_part(
            view,
            doc,
            obj_id,
            Some(row_id),
            AddNodePosition::After,
            "New item",
        ) {
            Ok(new_row) => {
                begin_edit(view, doc, obj_id, new_row);
            }
            Err(error) => out.error = Some(error),
        }
        return true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::OpenBracket)) {
        if let Err(error) = promote_part(view, doc, obj_id, row_id) {
            out.error = Some(error);
        }
        return true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::CloseBracket)) {
        if let Err(error) = demote_part(view, doc, obj_id, row_id) {
            out.error = Some(error);
        }
        return true;
    }
    if ctx.input_mut(|i| {
        i.consume_key(Modifiers::ALT, Key::ArrowLeft) || i.consume_key(Modifiers::ALT, Key::ArrowUp)
    }) {
        if let Err(error) = move_part(view, doc, obj_id, row_id, true) {
            out.error = Some(error);
        }
        return true;
    }
    if ctx.input_mut(|i| {
        i.consume_key(Modifiers::ALT, Key::ArrowRight)
            || i.consume_key(Modifiers::ALT, Key::ArrowDown)
    }) {
        if let Err(error) = move_part(view, doc, obj_id, row_id, false) {
            out.error = Some(error);
        }
        return true;
    }
    if ctx.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::Delete)
            || i.consume_key(Modifiers::NONE, Key::Backspace)
    }) {
        if let Err(error) = delete_part(view, doc, obj_id, row_id) {
            out.error = Some(error);
        }
        return true;
    }

    // Arrow keys step between diagram parts in scene order.
    let step = if ctx.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::ArrowLeft)
            || i.consume_key(Modifiers::NONE, Key::ArrowUp)
    }) {
        Some(-1isize)
    } else if ctx.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::ArrowRight)
            || i.consume_key(Modifiers::NONE, Key::ArrowDown)
    }) {
        Some(1isize)
    } else {
        None
    };
    if let Some(delta) = step
        && !parts.is_empty()
    {
        let current = parts.iter().position(|p| p.0 == row_id).unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(parts.len() as isize) as usize;
        view.board_input.smart_part.active = Some((obj_id, parts[next].0));
        return true;
    }
    false
}

/// Returns the screen bounding box of a diagram part (used for selection overlay & toolbar anchor).
pub(crate) fn part_screen_rect(
    ctx: &egui::Context,
    view: &MapView,
    sheet: &Sheet,
    object_id: CanvasObjectId,
    row_id: RowId,
) -> Option<Rect> {
    let object = sheet.canvas.object(object_id)?;
    let parts = part_rows_in_scene(ctx, sheet, object_id, view.dark);
    let (_, bounds, _, _) = parts.into_iter().find(|p| p.0 == row_id)?;
    Some(rotated_scene_rect_screen(object, bounds, view))
}

fn rotated_scene_rect_screen(
    object: &thinoda_core::CanvasObject,
    bounds: SceneRect,
    view: &MapView,
) -> Rect {
    let xf = view.xf();
    let corners = [
        [bounds.x, bounds.y],
        [bounds.x + bounds.width, bounds.y],
        [bounds.x + bounds.width, bounds.y + bounds.height],
        [bounds.x, bounds.y + bounds.height],
    ]
    .map(|pt| {
        xf.pos(rotate_around(
            Vec2::new(pt[0] as f32, pt[1] as f32),
            object.rect.center(),
            object.rotation,
        ))
    });
    Rect::from_min_max(
        pos2(
            corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min),
            corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min),
        ),
        pos2(
            corners
                .iter()
                .map(|p| p.x)
                .fold(f32::NEG_INFINITY, f32::max),
            corners
                .iter()
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max),
        ),
    )
}

/// Paints a crisp accent outline around the currently selected SmartArt diagram part.
pub(crate) fn paint_active_overlay(painter: &Painter, view: &MapView, sheet: &Sheet) {
    let Some((obj_id, row_id)) = active_part(sheet, view) else {
        return;
    };
    let Some(object) = sheet.canvas.object(obj_id) else {
        return;
    };
    let parts = part_rows_in_scene(painter.ctx(), sheet, obj_id, view.dark);
    let Some((_, bounds, _, _)) = parts.into_iter().find(|p| p.0 == row_id) else {
        return;
    };
    let xf = view.xf();
    let stroke = Stroke::new(2.0, view.accent);
    if object.rotation.abs() > 1e-4 {
        let pts: Vec<Pos2> = [
            [bounds.x, bounds.y],
            [bounds.x + bounds.width, bounds.y],
            [bounds.x + bounds.width, bounds.y + bounds.height],
            [bounds.x, bounds.y + bounds.height],
        ]
        .into_iter()
        .map(|pt| {
            xf.pos(rotate_around(
                Vec2::new(pt[0] as f32, pt[1] as f32),
                object.rect.center(),
                object.rotation,
            ))
        })
        .collect();
        painter.add(egui::Shape::closed_line(pts, stroke));
    } else {
        let rect = rotated_scene_rect_screen(object, bounds, view).expand(2.0);
        painter.rect_stroke(rect, 4.0, stroke, StrokeKind::Outside);
    }
}

/// Renders the floating in-place text editor over the active SmartArt part.
pub(crate) fn show_part_editor(
    ui: &Ui,
    doc: &mut Document,
    view: &mut MapView,
    out: &mut CanvasOutput,
) {
    let Some(edit_snapshot) = view.board_input.smart_part.edit.clone() else {
        return;
    };
    if doc.instance_id() != edit_snapshot.doc_instance
        || doc.active_index() != edit_snapshot.sheet_index
        || !is_unlocked_diagram(doc.sheet(), edit_snapshot.object)
    {
        view.board_input.smart_part.edit = None;
        return;
    }
    let Some(object) = doc.sheet().canvas.object(edit_snapshot.object) else {
        view.board_input.smart_part.edit = None;
        return;
    };
    let parts = part_rows_in_scene(ui.ctx(), doc.sheet(), edit_snapshot.object, view.dark);
    let edit_bounds = parts
        .into_iter()
        .find(|p| p.0 == edit_snapshot.row)
        .map(|(_, _, eb, _)| eb)
        .unwrap_or(SceneRect {
            x: f64::from(object.rect.min.x),
            y: f64::from(object.rect.min.y),
            width: f64::from(object.rect.size.x),
            height: f64::from(object.rect.size.y),
        });
    let center_sheet = rotate_around(
        Vec2::new(
            (edit_bounds.x + edit_bounds.width * 0.5) as f32,
            (edit_bounds.y + edit_bounds.height * 0.5) as f32,
        ),
        object.rect.center(),
        object.rotation,
    );
    let center_screen = view.xf().pos(center_sheet);
    let w = ((edit_bounds.width as f32) * view.zoom).clamp(96.0, 320.0);
    let h = ((edit_bounds.height as f32) * view.zoom).clamp(26.0, 64.0);
    let area_rect = Rect::from_center_size(center_screen, vec2(w, h));

    let mut commit = false;
    let mut cancel = false;
    let id = editor_id();

    egui::Area::new(Id::unique("thinoda_smart_part_editor_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(area_rect.min)
        .interactable(true)
        .show(ui.ctx(), |ui| {
            let fill = if view.dark {
                Color32::from_rgb(32, 36, 44)
            } else {
                Color32::WHITE
            };
            egui::Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(2.0, view.accent))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.set_min_size(vec2(w, h));
                    let Some(edit) = view.board_input.smart_part.edit.as_mut() else {
                        return;
                    };
                    crate::protect_ime_candidate_keys(ui.ctx(), id, &mut edit.ime_composing);
                    let resp = ui.add_sized(
                        vec2((w - 8.0).max(40.0), (h - 4.0).max(20.0)),
                        egui::TextEdit::singleline(&mut edit.text)
                            .id(id)
                            .char_limit(thinoda_core::data_table::MAX_DATA_TABLE_TEXT_CHARS)
                            .frame(egui::Frame::NONE),
                    );
                    if edit.focus_pending {
                        resp.request_focus();
                        edit.focus_pending = false;
                    }
                    if !edit.ime_composing {
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            cancel = true;
                        } else if ui.input(|i| i.key_pressed(Key::Enter)) || resp.lost_focus() {
                            commit = true;
                        }
                    }
                });
        });

    if cancel {
        view.board_input.smart_part.edit = None;
    } else if commit && let Err(error) = commit_edit(view, doc) {
        out.error = Some(error);
    }
}
