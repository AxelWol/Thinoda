//! Draft-based editor for the typed table behind a Smart Object.

use std::collections::BTreeMap;

use egui::{Context, Ui, vec2};
use thinoda_core::{
    CanvasObjectId,
    board::BoardMember,
    data_table::{
        Cell, Column, ColumnId, ColumnKind, DataDiagnosticCode, DataTable, DataTableId,
        DataTableRecord, InvalidReason, NumberParse, Row, RowId, diagnose_data_table,
        parse_cell_text, parse_number_text,
    },
    model::Sheet,
    smart_object::{SeriesOrientation, SmartObjectRef, SmartObjectRevision, SmartViewRef},
    smart_view::{InterpreterBudget, SmartScene, SmartViewContext, interpret_smart_view},
};

use crate::{app::ThinodaApp, i18n::t};
use thinoda_ui::{Dialog, icons, widgets};

#[derive(Clone)]
struct DataDialog {
    object: CanvasObjectId,
    document_key: String,
    document_instance: u64,
    sheet_index: usize,
    table_id: DataTableId,
    view: SmartViewRef,
    resolved_definition: Option<thinoda_core::smart_view::SmartViewDefinition>,
    elements: BTreeMap<String, bool>,
    options: BTreeMap<String, serde_json::Value>,
    base_revision: SmartObjectRevision,
    draft: DataTable,
    bindings: BTreeMap<String, Vec<ColumnId>>,
    orientation: SeriesOrientation,
    locked: bool,
    selected: (usize, usize),
    selection_end: (usize, usize),
    editing_cell: Option<(usize, usize)>,
    edit_focus_pending: bool,
    grid_focused: bool,
    typing_cell: Option<(usize, usize)>,
    cell_text: BTreeMap<(usize, usize), String>,
    undo: Vec<(
        DataTable,
        BTreeMap<String, Vec<ColumnId>>,
        SeriesOrientation,
    )>,
    redo: Vec<(
        DataTable,
        BTreeMap<String, Vec<ColumnId>>,
        SeriesOrientation,
    )>,
    pending_paste: Option<Vec<Vec<String>>>,
    error: Option<String>,
    pending_kind: Option<(ColumnId, ColumnKind)>,
    provisional_columns: Vec<ColumnId>,
    provisional_rows: Vec<RowId>,
    next_provisional: u64,
    /// Share of the side-by-side body width given to the table.
    table_fraction: f32,
    /// Tracks the last non-empty `node_id` of a cell being edited so clearing
    /// and retyping a replacement still cascades `parent_id` references.
    editing_node_id_origin: Option<((usize, usize), String)>,
}

struct SheetDraft<'a> {
    object_id: CanvasObjectId,
    base_revision: &'a SmartObjectRevision,
    table: DataTable,
    bindings: BTreeMap<String, Vec<ColumnId>>,
    orientation: SeriesOrientation,
    provisional_rows: &'a [RowId],
    provisional_columns: &'a [ColumnId],
}

impl DataDialog {
    fn snapshot(
        &self,
    ) -> (
        DataTable,
        BTreeMap<String, Vec<ColumnId>>,
        SeriesOrientation,
    ) {
        (self.draft.clone(), self.bindings.clone(), self.orientation)
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        self.redo.clear();
    }

    fn provisional_id(&mut self) -> u64 {
        let value = self.next_provisional;
        self.next_provisional = self.next_provisional.saturating_sub(1);
        value
    }
}

pub(crate) fn is_locked(sheet: &Sheet, id: CanvasObjectId) -> bool {
    sheet
        .expand_board_selection(&[BoardMember::Object(id)])
        .map_or(true, |members| {
            members
                .iter()
                .any(|member| sheet.is_board_member_locked(*member))
        })
}

pub(crate) fn open(
    ctx: &Context,
    document: &crate::doc::OpenDoc,
    object_id: CanvasObjectId,
) -> Result<(), String> {
    let active_id = egui::Id::unique("smart_object_data_dialog_active");
    if let Some(active) = ctx.data(|data| data.get_temp::<DataDialog>(active_id)) {
        if active.object == object_id
            && active.document_instance == document.doc.instance_id()
            && active.sheet_index == document.doc.active_index()
        {
            ctx.move_to_top(egui::LayerId::new(
                egui::Order::Middle,
                dialog_id(object_id),
            ));
            return Ok(());
        }
        return Err(t("Apply or cancel the open Smart Object data draft first.").into());
    }

    let sheet = document.doc.sheet();
    let object = sheet
        .canvas
        .object(object_id)
        .ok_or_else(|| format!("canvas object {object_id} not found"))?;
    let smart = object
        .smart
        .as_ref()
        .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
    let Some(record) = sheet.data_tables.get(&smart.table) else {
        return Err(format!("data table {} not found", smart.table));
    };
    let (draft, locked) = match record {
        DataTableRecord::Typed(table) => (table.clone(), is_locked(sheet, object_id)),
        DataTableRecord::Opaque(_) => {
            return Err(
                t("This Smart Object uses an unsupported data schema and is read-only.").into(),
            );
        }
    };
    let resolved_definition =
        thinoda_core::smart_view::resolve_smart_view_definition(&smart.view, &sheet.resources)
            .ok()
            .flatten();
    let state = DataDialog {
        object: object_id,
        document_key: document.key.clone(),
        document_instance: document.doc.instance_id(),
        sheet_index: document.doc.active_index(),
        table_id: smart.table,
        view: smart.view.clone(),
        resolved_definition,
        elements: smart.elements.clone(),
        options: smart.options.clone(),
        base_revision: sheet.smart_object_revision(object_id)?,
        draft,
        bindings: smart.bindings.clone(),
        orientation: smart.series_orientation,
        locked,
        selected: (0, 0),
        selection_end: (0, 0),
        editing_cell: None,
        edit_focus_pending: false,
        grid_focused: false,
        typing_cell: None,
        cell_text: BTreeMap::new(),
        undo: Vec::new(),
        redo: Vec::new(),
        pending_paste: None,
        error: None,
        pending_kind: None,
        provisional_columns: Vec::new(),
        provisional_rows: Vec::new(),
        next_provisional: u64::MAX,
        table_fraction: DEFAULT_TABLE_FRACTION,
        editing_node_id_origin: None,
    };
    ctx.data_mut(|data| {
        data.insert_temp(dialog_id(object_id), state.clone());
        data.insert_temp(active_id, state);
    });
    Ok(())
}

fn dialog_id(object: CanvasObjectId) -> egui::Id {
    egui::Id::unique(("smart_object_data_dialog", object))
}

pub(crate) fn show(ctx: &Context, app: &mut ThinodaApp) {
    // The dialog owns its object ID and remains open even if canvas selection changes.
    let state = ctx.data(|data| {
        data.get_temp::<DataDialog>(egui::Id::unique("smart_object_data_dialog_active"))
    });
    let Some(mut state) = state else {
        app.dialogs.confirm_smart_discard = false;
        return;
    };
    let owner_matches = app.doc().is_some_and(|document| {
        document.key == state.document_key
            && document.doc.instance_id() == state.document_instance
            && document.doc.active_index() == state.sheet_index
    });
    ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::unique("smart_object_data_dialog_active"),
            state.clone(),
        )
    });

    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let mut copy_clipboard = false;
    let mut read_clipboard = false;
    let touch = widgets::touch_activation_allowed(ctx);
    Dialog::new(dialog_id(state.object), t("Smart Object data"))
        .labels(&crate::i18n::dialog_labels())
        .icon(thinoda_ui::icons::EDIT)
        .open(&mut open)
        .enabled(!app.any_modal_open())
        .default_width(940.0)
        .default_height(620.0)
        .min_size(vec2(300.0, 240.0))
        .hscroll(true)
        .fit_content_height(false)
        .show_with_footer(
            ctx,
            &[t("Apply"), t("Cancel")],
            |ui| {
                let rows = (ui.clip_rect().height() * 0.5).clamp(72.0, 360.0);
                show_body(
                    ui,
                    &mut state,
                    owner_matches,
                    rows,
                    &mut copy_clipboard,
                    &mut read_clipboard,
                );
                crate::ui::reveal_changed_focus(ui);
                !state.locked && owner_matches
            },
            |ui, editable| {
                if editable && widgets::primary_button(ui, t("Apply")).clicked() && touch {
                    apply = true;
                }
                cancel = widgets::secondary_button(ui, t("Cancel")).clicked() && touch;
            },
        );

    if apply {
        match apply_draft(app, &state) {
            Ok(()) => {
                ctx.data_mut(|data| {
                    data.remove::<DataDialog>(dialog_id(state.object));
                    data.remove::<DataDialog>(egui::Id::unique("smart_object_data_dialog_active"));
                });
                return;
            }
            Err(error) => state.error = Some(error),
        }
    }
    if cancel
        || crate::ui::dismiss_draft(
            ctx,
            t("Smart Object data"),
            &mut app.dialogs.confirm_smart_discard,
            !open,
            || {
                !state.undo.is_empty()
                    || state.pending_paste.is_some()
                    || state.pending_kind.is_some()
            },
        )
    {
        ctx.data_mut(|data| {
            data.remove::<DataDialog>(dialog_id(state.object));
            data.remove::<DataDialog>(egui::Id::unique("smart_object_data_dialog_active"));
        });
        return;
    }
    ctx.data_mut(|data| {
        data.insert_temp(dialog_id(state.object), state.clone());
        data.insert_temp(egui::Id::unique("smart_object_data_dialog_active"), state);
    });
    if copy_clipboard {
        let state = ctx.data(|data| {
            data.get_temp::<DataDialog>(egui::Id::unique("smart_object_data_dialog_active"))
        });
        if let Some(state) = state {
            app.copy_smart_table(ctx, selected_tsv(&state), &selected_rows(&state));
        }
    }
    if read_clipboard {
        app.clipboard_action(ctx, thinoda_canvas::Action::Paste(None));
    }
}

fn show_body(
    ui: &mut Ui,
    state: &mut DataDialog,
    owner_matches: bool,
    row_viewport_height: f32,
    copy_clipboard: &mut bool,
    read_clipboard: &mut bool,
) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(t("Data table"));
        if state.locked {
            ui.label(t("Locked — read-only"));
        }
        if ui
            .add_enabled(
                !state.locked && !state.undo.is_empty(),
                egui::Button::new(t("Undo")),
            )
            .clicked()
            && let Some(snapshot) = state.undo.pop()
        {
            state.redo.push(state.snapshot());
            restore(state, snapshot);
        }
        if ui
            .add_enabled(
                !state.locked && !state.redo.is_empty(),
                egui::Button::new(t("Redo")),
            )
            .clicked()
            && let Some(snapshot) = state.redo.pop()
        {
            state.undo.push(state.snapshot());
            restore(state, snapshot);
        }
        if ui.button(t("Copy TSV")).clicked() {
            *copy_clipboard = true;
        }
    });
    ui.separator();
    if let Some(message) = &state.error {
        ui.colored_label(ui.visuals().error_fg_color, message);
    }
    if !owner_matches {
        ui.colored_label(
            ui.visuals().error_fg_color,
            t("The original document or sheet is no longer active. Cancel and reopen this dialog."),
        );
    }
    if let Some(paste) = state.pending_paste.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Pasted numbers have more than one valid interpretation."));
            if ui.button(t("Use locale")).clicked() {
                apply_paste(state, &paste, NumberChoice::Locale);
                state.pending_paste = None;
            }
            if ui.button(t("Use canonical")).clicked() {
                apply_paste(state, &paste, NumberChoice::Canonical);
                state.pending_paste = None;
            }
            if ui.button(t("Cancel paste")).clicked() {
                state.pending_paste = None;
            }
        });
    }

    if ui.available_width() < 720.0 {
        show_grid(
            ui,
            state,
            row_viewport_height,
            copy_clipboard,
            read_clipboard,
        );
        ui.separator();
        show_preview(ui, state);
    } else {
        show_split(
            ui,
            state,
            row_viewport_height,
            copy_clipboard,
            read_clipboard,
        );
    }
    ui.separator();
    show_bindings(ui, state);
    ui.separator();
    show_diagnostics(ui, state);
}

const DEFAULT_TABLE_FRACTION: f32 = 0.5;
const SPLIT_HANDLE_WIDTH: f32 = 8.0;
const MIN_SPLIT_PANE_WIDTH: f32 = 220.0;

/// Returns the table and preview widths for a side-by-side body of `usable` width
/// (excluding the divider), keeping both panes at least a readable minimum wide.
fn split_widths(usable: f32, fraction: f32) -> (f32, f32) {
    let usable = usable.max(0.0);
    let minimum = MIN_SPLIT_PANE_WIDTH.min(usable * 0.5);
    let fraction = if fraction.is_finite() {
        fraction
    } else {
        DEFAULT_TABLE_FRACTION
    };
    let table = (usable * fraction).clamp(minimum, usable - minimum);
    (table, usable - table)
}

fn show_split(
    ui: &mut Ui,
    state: &mut DataDialog,
    row_viewport_height: f32,
    copy_clipboard: &mut bool,
    read_clipboard: &mut bool,
) {
    let spacing = ui.spacing().item_spacing.x;
    let usable = ui.available_width() - SPLIT_HANDLE_WIDTH - 2.0 * spacing;
    let (table_width, preview_width) = split_widths(usable, state.table_fraction);
    let row = ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(table_width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(table_width);
                show_grid(
                    ui,
                    state,
                    row_viewport_height,
                    copy_clipboard,
                    read_clipboard,
                );
            },
        );
        let (handle, _) =
            ui.allocate_exact_size(vec2(SPLIT_HANDLE_WIDTH, 0.0), egui::Sense::hover());
        ui.allocate_ui_with_layout(
            vec2(preview_width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(preview_width);
                show_preview(ui, state);
            },
        );
        handle.x_range()
    });
    let body = row.response.rect;
    let handle = egui::Rect::from_x_y_ranges(row.inner, body.y_range());
    let response = ui
        .interact(
            handle,
            egui::Id::unique(("smart_data_split", state.object)),
            egui::Sense::click_and_drag(),
        )
        .on_hover_text(t("Drag to resize the table and preview"));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Splitter, true, t("Resize table and preview"))
    });
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if usable > 0.0 {
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let table = pointer.x - body.left() - spacing - SPLIT_HANDLE_WIDTH * 0.5;
            state.table_fraction = split_widths(usable, table / usable).0 / usable;
        }
        if response.has_focus() {
            let step = ui.input(|input| {
                if input.key_pressed(egui::Key::ArrowLeft) {
                    -0.05
                } else if input.key_pressed(egui::Key::ArrowRight) {
                    0.05
                } else {
                    0.0
                }
            });
            if step != 0.0 {
                state.table_fraction = split_widths(usable, state.table_fraction + step).0 / usable;
            }
        }
    }
    if response.double_clicked() {
        state.table_fraction = DEFAULT_TABLE_FRACTION;
    }
    let visuals = ui.visuals();
    let stroke = if response.dragged() || response.has_focus() {
        visuals.widgets.active.fg_stroke
    } else if response.hovered() {
        visuals.widgets.hovered.fg_stroke
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    ui.painter()
        .vline(handle.center().x, handle.y_range(), stroke);
}

fn restore(
    state: &mut DataDialog,
    snapshot: (
        DataTable,
        BTreeMap<String, Vec<ColumnId>>,
        SeriesOrientation,
    ),
) {
    state.draft = snapshot.0;
    state.bindings = snapshot.1;
    state.orientation = snapshot.2;
    state.cell_text.clear();
    state.editing_cell = None;
    state.edit_focus_pending = false;
    state.typing_cell = None;
}

fn show_grid(
    ui: &mut Ui,
    state: &mut DataDialog,
    row_viewport_height: f32,
    copy_clipboard: &mut bool,
    read_clipboard: &mut bool,
) {
    ui.heading(t("Table"));
    ui.horizontal_wrapped(|ui| {
        for (label, action) in [
            ("Add row", 0),
            ("Remove row", 1),
            ("Move row up", 2),
            ("Move row down", 3),
            ("Add column", 4),
            ("Remove column", 5),
            ("Move column left", 6),
            ("Move column right", 7),
        ] {
            if ui
                .add_enabled(!state.locked, egui::Button::new(t(label)))
                .clicked()
            {
                structure_action(state, action);
            }
        }
    });

    if ui.is_enabled() && !state.locked {
        let paste_shortcut = state.grid_focused
            && state.editing_cell.is_none()
            && ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::V));
        if paste_shortcut {
            let modifiers = ui.input(|input| input.modifiers);
            ui.input_mut(|input| {
                input.consume_key(modifiers, egui::Key::V);
            });
            *read_clipboard = true;
        }
        let pasted = (state.editing_cell.is_none() && !paste_shortcut)
            .then(|| {
                ui.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::Paste(text) => Some(text.clone()),
                        _ => None,
                    })
                })
            })
            .flatten();
        if let Some(text) = pasted {
            match parse_tsv(&text) {
                Ok(values) => {
                    if paste_has_ambiguity(state, &values) {
                        state.pending_paste = Some(values);
                    } else {
                        apply_paste(state, &values, NumberChoice::Auto);
                    }
                }
                Err(error) => state.error = Some(error),
            }
        }
        let typed = if state.grid_focused && state.editing_cell.is_none() {
            ui.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Text(text)
                        if !input.modifiers.command
                            && !input.modifiers.ctrl
                            && !input.modifiers.alt
                            && !text.chars().all(char::is_control) =>
                    {
                        Some(text.clone())
                    }
                    _ => None,
                })
            })
        } else {
            None
        };
        if let Some(text) = typed {
            let key = state.selected;
            if state.typing_cell != Some(key) {
                state.checkpoint();
                state.cell_text.insert(key, String::new());
                state.typing_cell = Some(key);
            }
            let raw = state.cell_text.entry(key).or_default();
            raw.push_str(&text);
            let kind = state.draft.columns.get(key.1).map(|column| column.kind);
            let decimal = decimal_separator(&state.draft);
            let grouping = grouping_separator(&state.draft);
            if let Some(kind) = kind
                && let Some(row) = state.draft.rows.get_mut(key.0)
            {
                match parse_cell_text(raw, kind, decimal, grouping) {
                    Ok(value) => row.cells[key.1] = value,
                    Err(error) => state.error = Some(error),
                }
            }
        }
        if state.editing_cell.is_some() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            if let Some(key) = state.editing_cell.take()
                && let Some(cell) = state
                    .draft
                    .rows
                    .get(key.0)
                    .and_then(|row| row.cells.get(key.1))
            {
                state.cell_text.insert(key, cell_text(cell, &state.draft));
            }
            state.typing_cell = None;
        }
        if state.editing_cell.is_none() && ui.input(|input| input.key_pressed(egui::Key::Delete)) {
            let modifiers = ui.input(|input| input.modifiers);
            if modifiers.alt {
                structure_action(state, 5);
            } else if modifiers.ctrl {
                structure_action(state, 1);
            } else {
                clear_selection(state);
            }
        }
        if state.grid_focused
            && state.editing_cell.is_none()
            && ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::C))
        {
            let modifiers = ui.input(|input| input.modifiers);
            ui.input_mut(|input| {
                input.consume_key(modifiers, egui::Key::C);
            });
            *copy_clipboard = true;
        }
        if state.editing_cell.is_some() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            state.editing_cell = None;
            move_selection(state, egui::Key::Enter, ui.input(|input| input.modifiers));
            state.typing_cell = None;
        }
    }

    if state.grid_focused && state.editing_cell.is_none() && !state.locked {
        let nav = ui.input(|input| {
            let key = [
                egui::Key::ArrowLeft,
                egui::Key::ArrowRight,
                egui::Key::ArrowUp,
                egui::Key::ArrowDown,
                egui::Key::Tab,
                egui::Key::Enter,
                egui::Key::Home,
                egui::Key::End,
                egui::Key::PageUp,
                egui::Key::PageDown,
                egui::Key::F2,
                egui::Key::Escape,
                egui::Key::Insert,
            ]
            .into_iter()
            .find(|key| input.key_pressed(*key));
            key.map(|key| (key, input.modifiers))
        });
        if let Some((key, modifiers)) = nav {
            match key {
                egui::Key::Insert => structure_action(state, if modifiers.shift { 4 } else { 0 }),
                egui::Key::ArrowUp if modifiers.alt => structure_action(state, 2),
                egui::Key::ArrowDown if modifiers.alt => structure_action(state, 3),
                egui::Key::ArrowLeft if modifiers.alt => structure_action(state, 6),
                egui::Key::ArrowRight if modifiers.alt => structure_action(state, 7),
                _ => move_selection(state, key, modifiers),
            }
        }
    }

    ui.scope(|ui| {
        // A solid, always-visible bar reserves its own space and stays discoverable.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::horizontal()
            .id_salt(("smart_data_grid", state.object))
            .content_margin(0.0)
            .auto_shrink([false, true])
            .min_scrolled_width(0.0)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                show_grid_header(ui, state);
                show_grid_rows(ui, state, row_viewport_height);
            });
    });

    let diagnostics = diagnose_data_table(&DataTableRecord::Typed(state.draft.clone()));
    ui.label(format!("{} {}", t("Rows"), state.draft.rows.len()));
    ui.label(format!("{} {}", t("Diagnostics"), diagnostics.len()));

    if let Some((column_id, kind)) = state.pending_kind {
        let invalid = state
            .draft
            .columns
            .iter()
            .position(|column| column.id == column_id)
            .map(|index| {
                state
                    .draft
                    .rows
                    .iter()
                    .filter(|row| !matches!(row.cells[index], Cell::Empty | Cell::Invalid { .. }))
                    .count()
            })
            .unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{}: {invalid} {}",
                t("Changing kind will preserve incompatible cells as Invalid"),
                t("cells")
            ));
            if ui.button(t("Confirm kind change")).clicked() {
                state.checkpoint();
                state.error = state.draft.change_column_kind(column_id, kind).err();
                state.pending_kind = None;
            }

            if ui.button(t("Dismiss")).clicked() {
                state.pending_kind = None;
            }
        });
    }
}

const ROW_NUMBER_WIDTH: f32 = 44.0;
const DATA_COLUMN_WIDTH: f32 = 132.0;

fn show_grid_header(ui: &mut Ui, state: &mut DataDialog) {
    let columns = state.draft.columns.clone();
    egui::Grid::new(("smart_data_header", state.object))
        .striped(false)
        .min_col_width(ROW_NUMBER_WIDTH)
        .show(ui, |ui| {
            ui.add_sized(
                [ROW_NUMBER_WIDTH, 0.0],
                egui::Label::new(egui::RichText::new("#").strong()),
            );
            for (index, column) in columns.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(DATA_COLUMN_WIDTH);
                    let mut name = state.draft.columns[index].name.clone();
                    let name_response = ui.add_sized(
                        [DATA_COLUMN_WIDTH, 0.0],
                        egui::TextEdit::singleline(&mut name)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(0.0)
                            .interactive(!state.locked),
                    );
                    if name_response.has_focus() {
                        state.grid_focused = false;
                    }
                    if name_response.changed() && !state.locked {
                        if let Err(error) = validate_column_name(&name) {
                            state.error = Some(error);
                        } else {
                            state.checkpoint();
                            state.draft.columns[index].name = name;
                            state.error = None;
                        }
                    }
                    if ui
                        .add(
                            egui::Button::selectable(
                                state.selected.1 == index
                                    && state.selection_end.1 == index
                                    && state.selection_end.0 + 1 == state.draft.rows.len(),
                                &column.name,
                            )
                            .truncate(),
                        )
                        .clicked()
                    {
                        state.selected = (0, index);
                        state.selection_end = (state.draft.rows.len().saturating_sub(1), index);
                        state.grid_focused = true;
                    }
                    ui.add(
                        egui::Label::new(egui::RichText::new(t(kind_name(column.kind))).small())
                            .truncate(),
                    );
                    if !state.locked {
                        let mut kind = column.kind;
                        egui::ComboBox::from_id_salt((
                            "smart_column_kind",
                            state.object,
                            column.id,
                        ))
                        .width(DATA_COLUMN_WIDTH)
                        .truncate()
                        .selected_text(t(kind_name(kind)))
                        .show_ui(ui, |ui| {
                            for candidate in [
                                ColumnKind::Text,
                                ColumnKind::Number,
                                ColumnKind::Date,
                                ColumnKind::DateTime {
                                    zone_mode: thinoda_core::data_table::DateTimeZoneMode::Floating,
                                },
                                ColumnKind::DateTime {
                                    zone_mode: thinoda_core::data_table::DateTimeZoneMode::Offset,
                                },
                                ColumnKind::Boolean,
                                ColumnKind::Link,
                            ] {
                                let label = match candidate {
                                    ColumnKind::DateTime {
                                        zone_mode:
                                            thinoda_core::data_table::DateTimeZoneMode::Floating,
                                    } => "Date/time (floating)",
                                    ColumnKind::DateTime {
                                        zone_mode:
                                            thinoda_core::data_table::DateTimeZoneMode::Offset,
                                    } => "Date/time (offset)",
                                    _ => kind_name(candidate),
                                };
                                ui.selectable_value(&mut kind, candidate, t(label));
                            }
                        });
                        if kind != column.kind {
                            state.pending_kind = Some((column.id, kind));
                        }
                    }
                });
            }
            ui.end_row();
        });
}

fn show_grid_rows(ui: &mut Ui, state: &mut DataDialog, max_height: f32) {
    let row_count = state.draft.rows.len();
    let row_height = ui.spacing().interact_size.y.max(24.0);
    let stride = row_height + ui.spacing().item_spacing.y;
    let visible_height = ((row_count.max(1) as f32) * stride + 6.0)
        .min(max_height)
        .max(row_height.min(max_height));
    egui::ScrollArea::vertical()
        .id_salt(("smart_data_rows", state.object))
        .content_margin(0.0)
        .max_height(max_height)
        .min_scrolled_height(visible_height)
        .show_rows(ui, row_height, row_count, |ui, visible_rows| {
            egui::Grid::new(("smart_data_grid_table", state.object))
                .striped(true)
                .min_col_width(ROW_NUMBER_WIDTH)
                .show(ui, |ui| {
                    let col_count = state.draft.columns.len();
                    for row_index in visible_rows {
                        let row_button = ui.add_sized(
                            [ROW_NUMBER_WIDTH, row_height],
                            egui::Button::new((row_index + 1).to_string()),
                        );
                        if row_button.clicked() {
                            state.selected = (row_index, 0);
                            state.selection_end =
                                (row_index, state.draft.columns.len().saturating_sub(1));
                            state.grid_focused = true;
                        }
                        for col_index in 0..col_count {
                            let cell_key = (row_index, col_index);
                            let cell = state.draft.rows[row_index].cells[col_index].clone();
                            let mut value = state
                                .cell_text
                                .get(&cell_key)
                                .cloned()
                                .unwrap_or_else(|| cell_text(&cell, &state.draft));
                            let editing = state.editing_cell == Some(cell_key) && !state.locked;
                            let response = if editing {
                                ui.add_sized(
                                    [DATA_COLUMN_WIDTH, row_height],
                                    egui::TextEdit::singleline(&mut value).align(egui::Align2::LEFT_CENTER).desired_width(0.0),
                                )
                            } else {
                                ui.add_sized(
                                    [DATA_COLUMN_WIDTH, row_height],
                                    egui::Button::selectable(
                                        state.selected == cell_key
                                            && state.selection_end == cell_key,
                                        value.as_str(),
                                    )
                                    .truncate(),
                                )
                            };
                            if response.clicked() {
                                if ui.input(|input| input.modifiers.shift) {
                                    state.selection_end = cell_key;
                                } else {
                                    state.selected = cell_key;
                                    state.selection_end = cell_key;
                                }
                                state.grid_focused = true;
                                state.typing_cell = None;
                            }
                            if response.double_clicked() && !state.locked {
                                state.editing_cell = Some(cell_key);
                                state.edit_focus_pending = true;
                                state.grid_focused = true;
                                state.typing_cell = None;
                            }
                            if editing
                                && state.edit_focus_pending
                                && state.editing_cell == Some(cell_key)
                            {
                                response.request_focus();
                                state.edit_focus_pending = false;
                            }
                            if response.changed() && !state.locked {
                                let kind = state.draft.columns[col_index].kind;
                                match parse_cell_text(
                                    &value,
                                    kind,
                                    decimal_separator(&state.draft),
                                    grouping_separator(&state.draft),
                                ) {
                                    Ok(parsed)
                                        if state.draft.rows[row_index].cells[col_index]
                                            != parsed =>
                                    {
                                        if state.typing_cell != Some(cell_key) {
                                            state.checkpoint();
                                            state.typing_cell = Some(cell_key);
                                        }
                                        state.editing_cell = Some(cell_key);
                                        let old_text = match &state.draft.rows[row_index].cells[col_index] {
                                            Cell::Text(s) => Some(s.clone()),
                                            _ => None,
                                        };
                                        let new_text = match &parsed {
                                            Cell::Text(s) => Some(s.clone()),
                                            _ => None,
                                        };
                                        let edited_col_id = state.draft.columns[col_index].id;
                                        let is_node_id_col = state
                                            .bindings
                                            .get(thinoda_core::smart_diagram::NODE_ID_ROLE)
                                            .and_then(|cols| cols.first().copied())
                                            == Some(edited_col_id);
                                        if is_node_id_col {
                                            let tracked = state
                                                .editing_node_id_origin
                                                .as_ref()
                                                .filter(|(k, _)| *k == cell_key)
                                                .map(|(_, id)| id.clone());
                                            if tracked.is_none()
                                                && let Some(old_id) = old_text.as_deref()
                                                && !old_id.trim().is_empty()
                                            {
                                                state.editing_node_id_origin =
                                                    Some((cell_key, old_id.to_owned()));
                                            }
                                        } else {
                                            state.editing_node_id_origin = None;
                                        }
                                        state.draft.rows[row_index].cells[col_index] = parsed;
                                        // Cascade unique SmartArt node_id renames to matching parent_id cells,
                                        // even if the user cleared the cell before typing the new ID.
                                        if is_node_id_col
                                            && let Some(new_id) = new_text.as_deref()
                                            && !new_id.trim().is_empty()
                                            && let Some(origin_id) = state
                                                .editing_node_id_origin
                                                .as_ref()
                                                .filter(|(k, _)| *k == cell_key)
                                                .map(|(_, id)| id.clone())
                                                .or(old_text)
                                            && let Ok(binding) =
                                                thinoda_core::smart_diagram::DiagramBinding::from_smart_object(
                                                    &SmartObjectRef {
                                                        table: state.table_id,
                                                        view: state.view.clone(),
                                                        edit_revision: 0,
                                                        bindings: state.bindings.clone(),
                                                        elements: BTreeMap::new(),
                                                        options: BTreeMap::new(),
                                                        series_orientation: state.orientation,
                                                    },
                                                )
                                        {
                                            thinoda_core::smart_diagram::cascade_parent_id_rename(
                                                &mut state.draft,
                                                &binding,
                                                &origin_id,
                                                new_id,
                                            );
                                            state.editing_node_id_origin =
                                                Some((cell_key, new_id.to_owned()));
                                            state.cell_text.clear();
                                        }
                                    }
                                    Err(error) => state.error = Some(error),
                                    _ => {}
                                }
                            }
                            state.cell_text.insert(cell_key, value);
                            if response.lost_focus() && state.editing_cell == Some(cell_key) {
                                state.editing_cell = None;
                                state.edit_focus_pending = false;
                                state.typing_cell = None;
                            }
                            if matches!(cell, Cell::Invalid { .. }) {
                                response.on_hover_text(t("Invalid value is preserved as entered."));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

fn move_selection(state: &mut DataDialog, key: egui::Key, modifiers: egui::Modifiers) {
    let (mut row, mut column) = if modifiers.shift {
        state.selection_end
    } else {
        state.selected
    };
    match key {
        egui::Key::ArrowLeft => column = column.saturating_sub(1),
        egui::Key::ArrowRight => {
            column = (column + 1).min(state.draft.columns.len().saturating_sub(1))
        }
        egui::Key::ArrowUp => row = row.saturating_sub(1),
        egui::Key::ArrowDown => row = (row + 1).min(state.draft.rows.len().saturating_sub(1)),
        egui::Key::Tab | egui::Key::Enter => {
            if modifiers.shift {
                if column == 0 {
                    column = state.draft.columns.len().saturating_sub(1);
                    row = row.saturating_sub(1);
                } else {
                    column -= 1;
                }
            } else if column + 1 >= state.draft.columns.len() {
                column = 0;
                row = (row + 1).min(state.draft.rows.len().saturating_sub(1));
            } else {
                column += 1;
            }
        }
        egui::Key::Home => {
            if modifiers.command {
                row = 0;
            }
            column = 0;
        }
        egui::Key::End => {
            if modifiers.command {
                row = state.draft.rows.len().saturating_sub(1);
            }
            column = state.draft.columns.len().saturating_sub(1);
        }
        egui::Key::PageUp => row = row.saturating_sub(20),
        egui::Key::PageDown => row = (row + 20).min(state.draft.rows.len().saturating_sub(1)),
        egui::Key::F2 => {
            state.editing_cell = Some((row, column));
            state.edit_focus_pending = true;
            state.typing_cell = None;
        }
        egui::Key::Escape => {
            state.editing_cell = None;
            state.edit_focus_pending = false;
            if let Some(cell) = state
                .draft
                .rows
                .get(row)
                .and_then(|row| row.cells.get(column))
            {
                state
                    .cell_text
                    .insert((row, column), cell_text(cell, &state.draft));
            }
        }
        _ => {}
    }
    if !modifiers.shift {
        state.selected = (row, column);
    }
    state.selection_end = (row, column);
    state.typing_cell = None;
}

fn validate_column_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        Err(t("Column name cannot be empty.").into())
    } else if name.chars().count() > thinoda_core::data_table::MAX_DATA_TABLE_COLUMN_NAME_CHARS {
        Err(t("Column name exceeds the 256-character limit.").into())
    } else if name.chars().any(char::is_control) {
        Err(t("Column name contains an unsupported control character.").into())
    } else {
        Ok(())
    }
}

fn structure_action(state: &mut DataDialog, action: u8) {
    let row = state
        .selected
        .0
        .min(state.draft.rows.len().saturating_sub(1));
    let column = state
        .selected
        .1
        .min(state.draft.columns.len().saturating_sub(1));
    state.error = None;
    let result = match action {
        0 => insert_row(state, row.saturating_add(1)),
        1 => {
            if state.draft.rows.len() <= 1 {
                Err(t("A table must have at least one row.").into())
            } else {
                state.checkpoint();
                state.draft.delete_row(state.draft.rows[row].id)
            }
        }
        2 | 3 => {
            let destination = if action == 2 {
                row.saturating_sub(1)
            } else {
                row.saturating_add(1)
            };
            if destination >= state.draft.rows.len() {
                Err(t("Row cannot be moved further.").into())
            } else {
                state.checkpoint();
                let id = state.draft.rows[row].id;
                state.draft.move_row(id, destination)
            }
        }
        4 => insert_column(state, column.saturating_add(1)),
        5 => {
            if state.draft.columns.len() <= 1 {
                Err(t("A table must have at least one column.").into())
            } else {
                let id = state.draft.columns[column].id;
                state.checkpoint();
                state
                    .bindings
                    .values_mut()
                    .for_each(|ids| ids.retain(|bound| *bound != id));
                state.bindings.retain(|_, ids| !ids.is_empty());
                state.draft.delete_column(id)
            }
        }
        6 | 7 => {
            let destination = if action == 6 {
                column.saturating_sub(1)
            } else {
                column.saturating_add(1)
            };
            if destination >= state.draft.columns.len() {
                Err(t("Column cannot be moved further.").into())
            } else {
                state.checkpoint();
                let id = state.draft.columns[column].id;
                state.draft.move_column(id, destination)
            }
        }
        _ => Ok(()),
    };
    state.error = result.err();
}

fn insert_row(state: &mut DataDialog, index: usize) -> Result<(), String> {
    if state.orientation == SeriesOrientation::Rows && state.draft.rows.len() >= 32 {
        return Err(t("This orientation supports at most 32 series rows.").into());
    }
    state.checkpoint();
    let id = RowId(state.provisional_id());
    state.provisional_rows.push(id);
    let row = Row::new(id, vec![Cell::Empty; state.draft.columns.len()]);
    state
        .draft
        .insert_row(index.min(state.draft.rows.len()), row)?;
    Ok(())
}

fn insert_column(state: &mut DataDialog, index: usize) -> Result<(), String> {
    state.checkpoint();
    let id = ColumnId(state.provisional_id());
    state.provisional_columns.push(id);
    state.draft.insert_column(
        index.min(state.draft.columns.len()),
        Column::new(
            id,
            format!("Column {}", state.draft.columns.len() + 1),
            ColumnKind::Text,
        ),
        Cell::Empty,
    )?;
    Ok(())
}

fn show_bindings(ui: &mut Ui, state: &mut DataDialog) {
    ui.heading(t("Bindings"));
    let Some(definition) = state.resolved_definition.clone().or_else(|| {
        thinoda_core::smart_view::builtin_smart_view(&state.view.package, &state.view.definition)
            .cloned()
    }) else {
        ui.label(t("Unsupported Smart Object view"));
        return;
    };
    let roles = definition.roles.clone();
    let max_value_columns = match definition.mark {
        thinoda_core::smart_view::SmartMarkFamily::Pie => 1,
        thinoda_core::smart_view::SmartMarkFamily::Doughnut => 8,
        _ => 32,
    };
    let columns = state.draft.columns.clone();
    if !state.locked && definition.mark != thinoda_core::smart_view::SmartMarkFamily::Diagram {
        let mut orientation = state.orientation;
        egui::ComboBox::from_id_salt(("smart_orientation", state.object))
            .selected_text(t(match orientation {
                SeriesOrientation::Columns => "Series from columns",
                SeriesOrientation::Rows => "Series from rows",
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut orientation,
                    SeriesOrientation::Columns,
                    t("Series from columns"),
                );
                ui.selectable_value(
                    &mut orientation,
                    SeriesOrientation::Rows,
                    t("Series from rows"),
                );
            });
        if orientation != state.orientation {
            let series_count = match orientation {
                SeriesOrientation::Columns => state.bindings.get("values").map_or(0, Vec::len),
                SeriesOrientation::Rows => state.draft.rows.len(),
            };
            if series_count > 32 {
                state.error = Some(t("This orientation would exceed the 32-series limit.").into());
            } else {
                state.checkpoint();
                state.orientation = orientation;
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        for role in roles {
            let current = state.bindings.get(&role).cloned().unwrap_or_default();
            if role == "values" {
                ui.vertical(|ui| {
                    ui.label(t("Values / series order"));
                    for column in &columns {
                        let mut checked = current.contains(&column.id);
                        let eligible = column.kind == ColumnKind::Number;
                        if ui
                            .add_enabled(
                                !state.locked && (eligible || checked),
                                egui::Checkbox::new(&mut checked, &column.name),
                            )
                            .changed()
                        {
                            state.checkpoint();
                            let values = state.bindings.entry(role.clone()).or_default();
                            if checked && eligible && values.len() < max_value_columns {
                                values.push(column.id);
                            } else if checked {
                                state.error = Some(if eligible {
                                    format!(
                                        "{}: {max_value_columns}",
                                        t("The selected view has a limit on value series")
                                    )
                                } else {
                                    t("Value series must use Number columns.").into()
                                });
                            } else {
                                values.retain(|id| *id != column.id);
                            }
                            if state.bindings.get(&role).is_some_and(Vec::is_empty) {
                                state.bindings.remove(&role);
                            }
                        }
                    }
                    for index in 0..current.len() {
                        let name = state
                            .draft
                            .columns
                            .iter()
                            .find(|column| column.id == current[index])
                            .map_or_else(
                                || t("(missing column)").to_owned(),
                                |column| column.name.clone(),
                            );
                        ui.horizontal(|ui| {
                            let controls = 2.0
                                * (thinoda_ui::Tokens::ICON_BUTTON + ui.spacing().item_spacing.x);
                            ui.add_sized(
                                [
                                    (ui.available_width() - controls).max(1.0),
                                    thinoda_ui::Tokens::ICON_BUTTON,
                                ],
                                egui::Label::new(&name).truncate(),
                            )
                            .on_hover_text(&name);
                            for (icon, label, target) in [
                                (icons::ARROW_UP, "Move Up", index.checked_sub(1)),
                                (
                                    icons::ARROW_DOWN,
                                    "Move Down",
                                    (index + 1 < current.len()).then_some(index + 1),
                                ),
                            ] {
                                let move_series = ui
                                    .add_enabled_ui(!state.locked && target.is_some(), |ui| {
                                        widgets::icon_button(
                                            ui,
                                            icon,
                                            &format!("{}: {name}", t(label)),
                                            false,
                                        )
                                    })
                                    .inner;
                                if move_series.clicked()
                                    && widgets::touch_activation_allowed(ui.ctx())
                                    && let Some(target) = target
                                {
                                    state.checkpoint();
                                    if let Some(values) = state.bindings.get_mut(&role) {
                                        values.swap(index, target);
                                    }
                                }
                            }
                        });
                    }
                });
                continue;
            }
            let bound = current.first().copied();
            let selected_name = bound
                .and_then(|id| state.draft.columns.iter().find(|column| column.id == id))
                .map_or_else(|| t("Unbound").to_owned(), |column| column.name.clone());
            let mut picked = None;
            ui.vertical(|ui| {
                ui.label(&role);
                let mut value = current.clone();
                egui::ComboBox::from_id_salt(("smart_binding", state.object, role.as_str()))
                    .selected_text(selected_name)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut value, Vec::new(), t("Unbound"))
                            .changed()
                        {
                            picked = Some(value.clone());
                        }
                        for column in &state.draft.columns {
                            let next = vec![column.id];
                            if ui
                                .selectable_value(&mut value, next.clone(), column.name.clone())
                                .changed()
                            {
                                picked = Some(next);
                            }
                        }
                    });
            });
            if let Some(value) = picked
                && !state.locked
                && current != value
            {
                state.checkpoint();
                if value.is_empty() {
                    state.bindings.remove(&role);
                } else {
                    state.bindings.insert(role, value);
                }
            }
        }
    });
}

fn show_diagnostics(ui: &mut Ui, state: &mut DataDialog) {
    let diagnostics = diagnose_data_table(&DataTableRecord::Typed(state.draft.clone()));
    let scene = preview_scene(state, ui.visuals().dark_mode);
    ui.collapsing(
        format!(
            "{} ({})",
            t("Diagnostics"),
            diagnostics.len() + scene.diagnostics.len()
        ),
        |ui| {
            for diagnostic in diagnostics.iter().take(200) {
                let label = match diagnostic.code {
                    DataDiagnosticCode::InvalidCell => "Invalid cell",
                    DataDiagnosticCode::Ambiguous => "Ambiguous value",
                    DataDiagnosticCode::MixedZoneMode => "Mixed date-time zone mode",
                    DataDiagnosticCode::OutOfRange => "Value out of range",
                    DataDiagnosticCode::InvalidLink => "Invalid link",
                    DataDiagnosticCode::UnknownOffset => "Unknown UTC offset",
                    DataDiagnosticCode::UnsupportedSchema => "Unsupported schema",
                };
                if ui
                    .button(format!("{} · {:?}", t(label), diagnostic.row))
                    .clicked()
                    && let (Some(row), Some(column)) = (diagnostic.row, diagnostic.column)
                {
                    state.selected = (
                        state
                            .draft
                            .rows
                            .iter()
                            .position(|candidate| candidate.id == row)
                            .unwrap_or(0),
                        state
                            .draft
                            .columns
                            .iter()
                            .position(|candidate| candidate.id == column)
                            .unwrap_or(0),
                    );
                    state.selection_end = state.selected;
                }
            }
            for diagnostic in scene.diagnostics.iter().take(200) {
                if ui.button(diagnostic.code.as_str()).clicked()
                    && let (Some(row), Some(column)) = (diagnostic.row, diagnostic.column)
                {
                    state.selected = (
                        state
                            .draft
                            .rows
                            .iter()
                            .position(|candidate| candidate.id == row)
                            .unwrap_or(0),
                        state
                            .draft
                            .columns
                            .iter()
                            .position(|candidate| candidate.id == column)
                            .unwrap_or(0),
                    );
                    state.selection_end = state.selected;
                }
            }
        },
    );
}

fn show_preview(ui: &mut Ui, state: &DataDialog) {
    ui.heading(t("Preview"));
    let dark = ui.visuals().dark_mode;
    let scene = preview_scene(state, dark);
    paint_preview(ui, &scene, dark);
    ui.label(scene.accessible_summary);
    for diagnostic in scene.diagnostics.iter().take(8) {
        ui.small(diagnostic.code.as_str());
    }
}

fn preview_scene(state: &DataDialog, dark: bool) -> SmartScene {
    let object = SmartObjectRef {
        table: state.table_id,
        view: state.view.clone(),
        edit_revision: state.base_revision.object_edit_revision,
        bindings: state.bindings.clone(),
        elements: state.elements.clone(),
        options: state.options.clone(),
        series_orientation: state.orientation,
    };
    let definition = state.resolved_definition.as_ref().or_else(|| {
        thinoda_core::smart_view::builtin_smart_view(&object.view.package, &object.view.definition)
    });
    let context = SmartViewContext {
        background: Some(if dark {
            thinoda_core::Color::rgb(30, 32, 38)
        } else {
            thinoda_core::Color::rgb(255, 255, 255)
        }),
        ..SmartViewContext::default()
    };
    interpret_smart_view(
        &state.draft,
        &object,
        definition,
        &context,
        InterpreterBudget::default(),
    )
}

fn paint_preview(ui: &mut Ui, scene: &SmartScene, dark: bool) {
    // Keep the scene's 16:9 design aspect so the preview grows with its pane.
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, (width * 360.0 / 640.0).clamp(140.0, 480.0)),
        egui::Sense::hover(),
    );
    thinoda_canvas::paint_smart_preview(ui, rect, scene, dark);
}

#[derive(Clone, Copy)]
enum NumberChoice {
    Auto,
    Locale,
    Canonical,
}

fn paste_has_ambiguity(state: &DataDialog, rows: &[Vec<String>]) -> bool {
    for (row_offset, row) in rows.iter().enumerate() {
        for (column_offset, raw) in row.iter().enumerate() {
            let column_index = state.selected.1 + column_offset;
            let row_index = state.selected.0 + row_offset;
            if let Some(column) = state.draft.columns.get(column_index)
                && column.kind == ColumnKind::Number
                && matches!(
                    parse_number_text(
                        raw,
                        decimal_separator(&state.draft),
                        grouping_separator(&state.draft)
                    ),
                    Ok(NumberParse::Ambiguous { .. })
                )
            {
                return true;
            }
            if row_index > thinoda_core::data_table::MAX_DATA_TABLE_ROWS {
                return false;
            }
        }
    }
    false
}

fn apply_paste(state: &mut DataDialog, values: &[Vec<String>], choice: NumberChoice) {
    let needed_rows = state.selected.0.saturating_add(values.len());
    let needed_columns = state
        .selected
        .1
        .saturating_add(values.iter().map(Vec::len).max().unwrap_or_default());
    if needed_rows > thinoda_core::data_table::MAX_DATA_TABLE_ROWS
        || needed_columns > thinoda_core::data_table::MAX_DATA_TABLE_COLUMNS
        || needed_rows.saturating_mul(needed_columns)
            > thinoda_core::data_table::MAX_DATA_TABLE_CELLS
    {
        state.error =
            Some(t("Paste exceeds the data table size limit; no cells were changed.").into());
        return;
    }
    let before = state.snapshot();
    let mut trial = state.clone();
    while trial.draft.columns.len() < needed_columns {
        let index = trial.draft.columns.len();
        if let Err(error) = insert_column(&mut trial, index) {
            state.error = Some(error);
            return;
        }
    }
    while trial.draft.rows.len() < needed_rows {
        let index = trial.draft.rows.len();
        if let Err(error) = insert_row(&mut trial, index) {
            state.error = Some(error);
            return;
        }
    }
    let decimal = decimal_separator(&trial.draft);
    let grouping = grouping_separator(&trial.draft);
    for (row_offset, row) in values.iter().enumerate() {
        for (column_offset, raw) in row.iter().enumerate() {
            let r = trial.selected.0 + row_offset;
            let c = trial.selected.1 + column_offset;
            let kind = trial.draft.columns[c].kind;
            let mut cell = parse_cell_text(raw, kind, decimal, grouping).unwrap_or(Cell::Invalid {
                raw: raw.clone(),
                reason: InvalidReason::Parse,
            });
            if kind == ColumnKind::Number
                && let Ok(NumberParse::Ambiguous { canonical, locale }) =
                    parse_number_text(raw, decimal, grouping)
            {
                cell = match choice {
                    NumberChoice::Canonical => Cell::Number(canonical),
                    NumberChoice::Locale => Cell::Number(locale),
                    NumberChoice::Auto => Cell::Invalid {
                        raw: raw.clone(),
                        reason: InvalidReason::Ambiguous,
                    },
                };
            }
            trial.draft.rows[r].cells[c] = cell;
        }
    }
    if let Err(error) = trial.draft.validate() {
        state.error = Some(error);
    } else {
        trial.undo = state.undo.clone();
        trial.undo.push(before);
        trial.redo.clear();
        *state = trial;
        state.error = None;
    }
}

fn parse_tsv(text: &str) -> Result<Vec<Vec<String>>, String> {
    if text.len() > thinoda_core::clipboard::MAX_BOARD_CLIPBOARD_BYTES {
        return Err(t("Clipboard text exceeds the size limit.").into());
    }
    if text.is_empty() {
        return Ok(vec![vec![String::new()]]);
    }
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut field_started = false;
    let mut ended_with_newline = false;
    while let Some(character) = chars.next() {
        ended_with_newline = false;
        if quoted {
            match character {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(character),
            }
            continue;
        }
        match character {
            '"' if !field_started && field.is_empty() => {
                quoted = true;
                field_started = true;
            }
            '\t' => {
                row.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\n' => {
                if field.ends_with('\r') {
                    field.pop();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                field_started = false;
                ended_with_newline = true;
            }
            '"' => return Err(t("Malformed quoted TSV cell.").into()),
            _ => {
                field.push(character);
                field_started = true;
            }
        }
    }
    if quoted {
        return Err(t("Malformed quoted TSV cell.").into());
    }
    if !ended_with_newline || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

fn selected_tsv(state: &DataDialog) -> String {
    selected_rows(state)
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| encode_tsv_cell(cell.clone()))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn selected_rows(state: &DataDialog) -> Vec<Vec<String>> {
    let (r0, r1) = ordered(state.selected.0, state.selection_end.0);
    let (c0, c1) = ordered(state.selected.1, state.selection_end.1);
    (r0..=r1)
        .map(|row| {
            (c0..=c1)
                .map(|column| {
                    state
                        .draft
                        .rows
                        .get(row)
                        .and_then(|row| row.cells.get(column))
                        .map(|cell| cell_text(cell, &state.draft))
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

fn encode_tsv_cell(cell: String) -> String {
    if cell
        .chars()
        .any(|character| matches!(character, '\t' | '\n' | '\r' | '"'))
    {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell
    }
}

pub(crate) fn paste_clipboard(
    ctx: &Context,
    text: &str,
    rich: Option<&crate::board_clipboard::RichClipboard>,
) -> bool {
    let active_id = egui::Id::unique("smart_object_data_dialog_active");
    let Some(mut state) = ctx.data(|data| data.get_temp::<DataDialog>(active_id)) else {
        return false;
    };
    if state.locked || !state.grid_focused || state.editing_cell.is_some() {
        return false;
    }
    let pasted_text = match rich {
        Some(crate::board_clipboard::RichClipboard::SmartTable(table)) => table.as_str(),
        _ => text,
    };
    match parse_tsv(pasted_text) {
        Ok(values) if paste_has_ambiguity(&state, &values) => {
            state.pending_paste = Some(values);
            state.error = None;
        }
        Ok(values) => apply_paste(&mut state, &values, NumberChoice::Auto),
        Err(error) => state.error = Some(error),
    }
    ctx.data_mut(|data| {
        data.insert_temp(dialog_id(state.object), state.clone());
        data.insert_temp(active_id, state);
    });
    true
}

fn clear_selection(state: &mut DataDialog) {
    if state.locked || state.draft.rows.is_empty() || state.draft.columns.is_empty() {
        return;
    }
    state.checkpoint();
    let (r0, r1) = ordered(state.selected.0, state.selection_end.0);
    let (c0, c1) = ordered(state.selected.1, state.selection_end.1);
    for row in r0..=r1.min(state.draft.rows.len().saturating_sub(1)) {
        for column in c0..=c1.min(state.draft.columns.len().saturating_sub(1)) {
            state.draft.rows[row].cells[column] = Cell::Empty;
        }
    }
}

fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn cell_text(cell: &Cell, table: &DataTable) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(value) | Cell::Link(value) => value.clone(),
        Cell::Number(value) => {
            let raw = value.to_string();
            if decimal_separator(table) == ',' {
                raw.replace('.', ",")
            } else {
                raw
            }
        }
        Cell::Date(value) => value.to_string(),
        Cell::DateTime(value) => {
            let mut raw = format!(
                "{}T{:02}:{:02}:{:02}",
                value.date, value.hour, value.minute, value.second
            );
            if let Some(offset) = value.offset_minutes {
                if value.unknown_offset {
                    raw.push_str("-00:00");
                } else if offset == 0 {
                    raw.push('Z');
                } else {
                    let sign = if offset < 0 { '-' } else { '+' };
                    let minutes = i32::from(offset).abs();
                    raw.push_str(&format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
                }
            }
            raw
        }
        Cell::Boolean(value) => value.to_string(),
        Cell::Invalid { raw, .. } => raw.clone(),
    }
}

fn kind_name(kind: ColumnKind) -> &'static str {
    match kind {
        ColumnKind::Text => "Text",
        ColumnKind::Number => "Number",
        ColumnKind::Date => "Date",
        ColumnKind::DateTime { .. } => "Date/time",
        ColumnKind::Boolean => "Boolean",
        ColumnKind::Link => "Link",
    }
}

fn decimal_separator(table: &DataTable) -> char {
    let locale = table
        .locale_hint
        .as_deref()
        .unwrap_or("en")
        .to_ascii_lowercase();
    if ["de", "fr", "it", "es", "pt", "nl", "da", "pl", "ru", "sv"]
        .iter()
        .any(|prefix| locale.starts_with(prefix))
    {
        ','
    } else {
        '.'
    }
}

fn grouping_separator(table: &DataTable) -> Option<char> {
    Some(if decimal_separator(table) == ',' {
        '.'
    } else {
        ','
    })
}

fn apply_draft(app: &mut ThinodaApp, state: &DataDialog) -> Result<(), String> {
    let doc = app
        .doc_mut()
        .ok_or_else(|| t("No active document.").to_owned())?;
    if doc.key != state.document_key
        || doc.doc.instance_id() != state.document_instance
        || doc.doc.active_index() != state.sheet_index
    {
        return Err(t(
            "The original document or sheet is no longer active. Cancel and reopen this dialog.",
        )
        .into());
    }
    doc.doc
        .edit_sheet("Edit Smart Object data", |sheet| {
            apply_sheet_draft(
                sheet,
                SheetDraft {
                    object_id: state.object,
                    base_revision: &state.base_revision,
                    table: state.draft.clone(),
                    bindings: state.bindings.clone(),
                    orientation: state.orientation,
                    provisional_rows: &state.provisional_rows,
                    provisional_columns: &state.provisional_columns,
                },
            )
            .map_err(thinoda_core::EditError::Invalid)
        })
        .map_err(|error| error.to_string())
}

fn apply_sheet_draft(sheet: &mut Sheet, draft: SheetDraft<'_>) -> Result<(), String> {
    let SheetDraft {
        object_id,
        base_revision,
        table: mut table_draft,
        mut bindings,
        orientation,
        provisional_rows,
        provisional_columns,
    } = draft;
    let current = sheet.smart_object_revision(object_id)?;
    if &current != base_revision {
        return Err(t("This Smart Object changed while the data dialog was open. Reopen it to review the latest version.").into());
    }
    if is_locked(sheet, object_id) {
        return Err(t("Locked — read-only").into());
    }
    let mut candidate = sheet.clone();
    let mut row_map = BTreeMap::new();
    let mut column_map = BTreeMap::new();
    for id in provisional_rows {
        row_map.insert(*id, candidate.alloc_data_row_id());
    }
    for id in provisional_columns {
        column_map.insert(*id, candidate.alloc_data_column_id());
    }
    for row in &mut table_draft.rows {
        if let Some(id) = row_map.get(&row.id) {
            row.id = *id;
        }
    }
    for column in &mut table_draft.columns {
        if let Some(id) = column_map.get(&column.id) {
            column.id = *id;
        }
    }
    for columns in bindings.values_mut() {
        for column in columns {
            if let Some(mapped) = column_map.get(column) {
                *column = *mapped;
            }
        }
    }
    let object = candidate
        .canvas
        .object_mut(object_id)
        .ok_or_else(|| format!("canvas object {object_id} not found"))?;
    let smart = object
        .smart
        .as_mut()
        .ok_or_else(|| format!("canvas object {object_id} is not a Smart Object"))?;
    smart.bindings = bindings;
    smart.series_orientation = orientation;
    smart.validate()?;
    table_draft.revision = base_revision
        .data_table_revision
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| t("Data table revision is exhausted.").to_owned())?;
    candidate.edit_data_table(table_draft.id, |table| {
        *table = table_draft;
        Ok(())
    })?;
    *sheet = candidate;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Vec2, pos2};
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn reopening_smart_data_does_not_replace_an_in_progress_draft() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let first = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.line")
            .unwrap();
        let second = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.column")
            .unwrap();
        let ctx = Context::default();
        open(&ctx, doc, first).unwrap();
        let active_id = egui::Id::unique("smart_object_data_dialog_active");
        ctx.data_mut(|data| {
            let mut active = data.get_temp::<DataDialog>(active_id).unwrap();
            active.draft.rows[0].cells[0] = Cell::Text("Draft only".into());
            data.insert_temp(active_id, active);
        });
        open(&ctx, doc, first).unwrap();
        assert!(open(&ctx, doc, second).is_err());
        let active = ctx.data(|data| data.get_temp::<DataDialog>(active_id).unwrap());
        assert_eq!(active.object, first);
        assert_eq!(
            active.draft.rows[0].cells[0],
            Cell::Text("Draft only".into())
        );
    }

    #[test]
    fn closing_a_modified_table_preserves_the_draft_until_confirmed() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.line")
            .unwrap();
        let before = doc.doc.workbook().clone();
        let mut h = Harness::builder()
            .with_size(vec2(1080.0, 800.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                app,
            );
        open(&h.ctx, h.state().doc().unwrap(), id).unwrap();
        h.run_steps(5);
        for label in [
            "Add row",
            "Close Window",
            "Keep editing",
            "Close Window",
            "Discard draft",
        ] {
            h.get_by_role_and_label(egui::Role::Button, t(label))
                .click();
            h.run_steps(5);
        }
        assert!(h.query_by_label(t("Smart Object data")).is_none());
        assert!(!h.state().any_modal_open());
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn smart_data_divider_resizes_table_and_preview() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.line")
            .unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                app,
            );
        crate::install_context(&harness.ctx);
        harness.run_steps(5);
        open(&harness.ctx, harness.state().doc().unwrap(), id).unwrap();
        harness.run_steps(5);
        let active_id = egui::Id::unique("smart_object_data_dialog_active");
        let fraction = |h: &Harness<'_, ThinodaApp>| {
            h.ctx.data(|data| {
                data.get_temp::<DataDialog>(active_id)
                    .unwrap()
                    .table_fraction
            })
        };
        let preview_left = |h: &Harness<'_, ThinodaApp>| h.get_by_label("Preview").rect().left();
        let before = preview_left(&harness);
        let handle = harness.get_by_label("Resize table and preview").rect();
        let start = handle.center();
        let end = start + vec2(150.0, 0.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for event in [
            egui::Event::PointerMoved(start),
            button(start, true),
            egui::Event::PointerMoved(start.lerp(end, 0.5)),
            egui::Event::PointerMoved(end),
            button(end, false),
        ] {
            harness.event(event);
            harness.run_steps(2);
        }
        harness.run_steps(3);
        assert!(fraction(&harness) > DEFAULT_TABLE_FRACTION + 0.1);
        assert!((preview_left(&harness) - (before + 150.0)).abs() <= 4.0);

        // Table rows must remain visibly tall (never collapsed to 0px) inside the split layout.
        let first_row_btn = harness
            .get_by_role_and_label(egui::Role::Button, "1")
            .rect();
        assert!(
            first_row_btn.height() >= 20.0,
            "table rows collapsed inside split layout: {first_row_btn:?}"
        );
        // Verify a SmartArt diagram's Title and Description cells are visibly rendered inside the split table.
        let mut diag_app = ThinodaApp::headless();
        let diag_id = {
            let doc = diag_app.doc_mut().unwrap();
            doc.view
                .insert_board_smart_object(&mut doc.doc, "diagram.process.bending")
                .unwrap()
        };
        let mut diag_h = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                diag_app,
            );
        crate::install_context(&diag_h.ctx);
        diag_h.run_steps(3);
        open(&diag_h.ctx, diag_h.state().doc().unwrap(), diag_id).unwrap();
        diag_h.run_steps(5);
        for cell_label in [
            "Discover",
            "Identify the problem",
            "Deliver",
            "Release and review",
        ] {
            let rect = diag_h
                .get_by_role_and_label(egui::Role::Button, cell_label)
                .rect();
            assert!(
                rect.height() >= 20.0 && rect.width() >= 40.0,
                "cell {cell_label} not visibly rendered: {rect:?}"
            );
        }
    }

    #[test]
    fn split_widths_keep_both_panes_readable() {
        assert_eq!(split_widths(800.0, 0.5), (400.0, 400.0));
        assert_eq!(split_widths(800.0, 0.0), (220.0, 580.0));
        assert_eq!(split_widths(800.0, 1.0), (580.0, 220.0));
        assert_eq!(split_widths(300.0, 0.9), (150.0, 150.0));
        assert_eq!(split_widths(800.0, f32::NAN), (400.0, 400.0));
    }

    #[test]
    fn smart_data_window_keeps_its_dragged_size_and_footer() {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let id = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.line")
            .unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                app,
            );
        crate::install_context(&harness.ctx);
        harness.run_steps(5);
        open(&harness.ctx, harness.state().doc().unwrap(), id).unwrap();
        let active_id = egui::Id::unique("smart_object_data_dialog_active");
        harness.ctx.data_mut(|data| {
            let mut state = data.get_temp::<DataDialog>(active_id).unwrap();
            for _ in 0..6 {
                let end = state.draft.columns.len();
                insert_column(&mut state, end).unwrap();
            }
            for _ in 0..24 {
                let end = state.draft.rows.len();
                insert_row(&mut state, end).unwrap();
            }
            data.insert_temp(active_id, state);
        });
        harness.run_steps(5);

        let window_rect = |ctx: &Context| ctx.memory(|m| m.area_rect(dialog_id(id)).unwrap());
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let drag = |h: &mut Harness<'_, ThinodaApp>, start: egui::Pos2, delta: Vec2| {
            let end = start + delta;
            for event in [
                egui::Event::PointerMoved(start),
                button(start, true),
                egui::Event::PointerMoved(start.lerp(end, 0.5)),
                egui::Event::PointerMoved(end),
            ] {
                h.event(event);
                h.run_steps(2);
            }
            let while_held = window_rect(&h.ctx);
            h.event(button(end, false));
            h.run_steps(5);
            let after = window_rect(&h.ctx);
            assert!((after.size() - while_held.size()).abs().max_elem() <= 2.0);
            after
        };
        let before = window_rect(&harness.ctx);
        let short = drag(
            &mut harness,
            pos2(before.center().x, before.top() + 1.0),
            vec2(0.0, 155.0),
        );
        assert!(
            short.height() <= before.height() - 130.0,
            "{before:?} -> {short:?}"
        );
        let taller = drag(
            &mut harness,
            pos2(short.center().x, short.top() + 1.0),
            vec2(0.0, -85.0),
        );
        assert!(taller.height() >= short.height() + 70.0);
        let narrow = drag(
            &mut harness,
            pos2(taller.right() - 1.0, taller.center().y),
            vec2(-320.0, 0.0),
        );
        assert!(narrow.width() <= taller.width() - 300.0);
        assert!(harness.ctx.content_rect().contains_rect(narrow));
        for label in ["Apply", "Cancel"] {
            let control = harness.get_by_role_and_label(egui::Role::Button, label);
            assert!(narrow.contains_rect(control.rect()), "{label}: {narrow:?}");
        }

        let scroll = |h: &mut Harness<'_, ThinodaApp>, pos, delta| {
            h.event(egui::Event::PointerMoved(pos));
            h.run_steps(2);
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(14);
        };
        let header = harness
            .get_by_role_and_label(egui::Role::Button, "Category")
            .rect();
        scroll(&mut harness, header.center(), vec2(-1600.0, 0.0));
        let last_column = harness
            .get_by_role_and_label(egui::Role::Button, "Column 9")
            .rect();
        assert!(narrow.contains_rect(last_column));
        let footer = harness
            .get_by_role_and_label(egui::Role::Button, "Apply")
            .rect();
        scroll(
            &mut harness,
            pos2(narrow.right() - 40.0, header.top() - 20.0),
            vec2(0.0, -2000.0),
        );
        let diagnostics = harness.get_by_label_contains("Diagnostics (").rect();
        assert!(narrow.contains_rect(diagnostics));
        assert!(diagnostics.bottom() < footer.top());
        assert_eq!(
            harness
                .get_by_role_and_label(egui::Role::Button, "Apply")
                .rect(),
            footer
        );
        harness
            .get_by_role_and_label(egui::Role::Button, "Apply")
            .click();
        harness.run_steps(6);
        let sheet = harness.state().doc().unwrap().doc.sheet();
        let table_id = sheet
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .table;
        let DataTableRecord::Typed(table) = &sheet.data_tables[&table_id] else {
            panic!("expected typed table");
        };
        assert_eq!((table.columns.len(), table.rows.len()), (9, 28));
    }

    fn inserted_chart() -> (
        Sheet,
        CanvasObjectId,
        SmartObjectRevision,
        DataTable,
        BTreeMap<String, Vec<ColumnId>>,
        SeriesOrientation,
    ) {
        let mut app = ThinodaApp::headless();
        let doc = app.doc_mut().unwrap();
        let object_id = doc
            .view
            .insert_board_smart_object(&mut doc.doc, "chart.column")
            .unwrap();
        let sheet = doc.doc.sheet().clone();
        let smart = sheet
            .canvas
            .object(object_id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .clone();
        let table = match sheet.data_tables.get(&smart.table).unwrap() {
            DataTableRecord::Typed(table) => table.clone(),
            DataTableRecord::Opaque(_) => unreachable!(),
        };
        let revision = sheet.smart_object_revision(object_id).unwrap();
        (
            sheet,
            object_id,
            revision,
            table,
            smart.bindings,
            smart.series_orientation,
        )
    }

    #[test]
    fn tsv_parser_preserves_cells_and_rejects_oversize_payloads() {
        assert_eq!(
            parse_tsv("a\tb\r\n1\t2\r\n").unwrap(),
            vec![vec!["a", "b"], vec!["1", "2"]]
        );
        assert_eq!(
            parse_tsv("\"a\tb\"\t\"line 1\nline 2\"\t\"quoted \"\"value\"\"\"").unwrap(),
            vec![vec!["a\tb", "line 1\nline 2", "quoted \"value\""]]
        );
        assert!(
            parse_tsv(&"x".repeat(thinoda_core::clipboard::MAX_BOARD_CLIPBOARD_BYTES + 1)).is_err()
        );
    }

    #[test]
    fn ambiguous_numeric_paste_requires_one_explicit_choice() {
        let table = DataTable {
            id: DataTableId(1),
            schema: 1,
            revision: 0,
            columns: vec![Column::new(ColumnId(2), "value", ColumnKind::Number)],
            rows: vec![Row::new(RowId(3), vec![Cell::Empty])],
            locale_hint: Some("de-DE".into()),
        };
        let mut state = DataDialog {
            object: CanvasObjectId(4),
            document_key: "test".into(),
            document_instance: 1,
            sheet_index: 0,
            table_id: table.id,
            view: {
                let definition =
                    thinoda_core::smart_view::builtin_smart_view("thinoda.smart", "chart.column")
                        .unwrap();
                SmartViewRef {
                    package: "thinoda.smart".into(),
                    definition: "chart.column".into(),
                    definition_hash: definition.content_hash(),
                    package_resource: None,
                }
            },
            resolved_definition: None,
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            base_revision: SmartObjectRevision {
                object_edit_revision: 0,
                data_table_revision: Some(0),
                data_table_hash: String::new(),
                definition_hash: String::new(),
                options_hash: String::new(),
            },
            draft: table,
            bindings: BTreeMap::new(),
            orientation: SeriesOrientation::Columns,
            locked: false,
            selected: (0, 0),
            selection_end: (0, 0),
            editing_cell: None,
            edit_focus_pending: false,
            grid_focused: false,
            typing_cell: None,
            cell_text: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            pending_paste: None,
            error: None,
            pending_kind: None,
            provisional_columns: Vec::new(),
            provisional_rows: Vec::new(),
            next_provisional: u64::MAX,
            table_fraction: DEFAULT_TABLE_FRACTION,
            editing_node_id_origin: None,
        };
        let values = vec![vec!["1.234".into()]];
        assert!(paste_has_ambiguity(&state, &values));
        apply_paste(&mut state, &values, NumberChoice::Canonical);
        assert_eq!(state.draft.rows[0].cells[0], Cell::Number(1.234));

        let context = Context::default();
        state.grid_focused = true;
        state.draft.rows[0].cells[0] = Cell::Empty;
        let active_id = egui::Id::unique("smart_object_data_dialog_active");
        context.data_mut(|data| data.insert_temp(active_id, state));
        let rich = crate::board_clipboard::RichClipboard::SmartTable("2.5".into());
        assert!(paste_clipboard(&context, "not the table", Some(&rich)));
        let state = context
            .data(|data| data.get_temp::<DataDialog>(active_id))
            .unwrap();
        assert_eq!(state.draft.rows[0].cells[0], Cell::Number(2.5));
    }

    #[test]
    fn apply_rejects_stale_revision_without_overwriting_newer_data() {
        let (mut sheet, object_id, base, draft, bindings, orientation) = inserted_chart();
        let table_id = draft.id;
        sheet
            .edit_data_table(table_id, |table| {
                table.rows[0].cells[0] = Cell::Text("Canvas edit".into());
                Ok(())
            })
            .unwrap();
        let latest = sheet.clone();

        let result = apply_sheet_draft(
            &mut sheet,
            SheetDraft {
                object_id,
                base_revision: &base,
                table: draft,
                bindings,
                orientation,
                provisional_rows: &[],
                provisional_columns: &[],
            },
        );

        assert!(result.unwrap_err().contains("changed"));
        assert_eq!(sheet, latest);
    }

    #[test]
    fn apply_commits_table_edit_and_binding_as_one_sheet_candidate() {
        let (mut sheet, object_id, base, mut draft, bindings, orientation) = inserted_chart();
        draft.rows[0].cells[0] = Cell::Text("Draft edit".into());
        let table_id = draft.id;
        let old_revision = draft.revision;

        apply_sheet_draft(
            &mut sheet,
            SheetDraft {
                object_id,
                base_revision: &base,
                table: draft,
                bindings,
                orientation,
                provisional_rows: &[],
                provisional_columns: &[],
            },
        )
        .unwrap();

        let DataTableRecord::Typed(table) = sheet.data_tables.get(&table_id).unwrap() else {
            panic!("chart data table must remain typed");
        };
        assert_eq!(table.rows[0].cells[0], Cell::Text("Draft edit".into()));
        assert_eq!(table.revision, old_revision + 1);
    }
}
