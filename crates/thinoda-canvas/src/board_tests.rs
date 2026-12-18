use super::*;
use crate::actions::{BoardAction, apply_board_action, board_actions};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use thinoda_core::{
    Band, CanvasConnector, CanvasObject, CanvasObjectKind, Card, CardKind, Color, ConnectorPort,
    ConnectorRoute, Endpoint, SceneId, ShapeKind, SheetRootMode, Workbook, ZOrder,
    board::BoardMember,
};

struct State {
    doc: Document,
    view: MapView,
    errors: Vec<thinoda_core::EditError>,
    clipboard_requests: Vec<Action>,
    open_links: Vec<String>,
}

fn board() -> Sheet {
    let mut sheet = Sheet::new("Board", "");
    sheet.root_mode = SheetRootMode::Hidden;
    sheet
}

fn harness(sheet: Sheet) -> Harness<'static, State> {
    harness_with_overlay(sheet, None)
}

fn harness_with_overlay(sheet: Sheet, overlay: Option<Rect>) -> Harness<'static, State> {
    let view = MapView {
        show_add_controls: false,
        ..Default::default()
    };
    let mut doc = Document::new(Workbook::new(sheet));
    doc.mark_saved();
    let mut harness = Harness::builder()
        .with_size(vec2(1200.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            move |ui, state: &mut State| {
                let out = MapCanvas::show(ui, &mut state.doc, &mut state.view);
                if let Some(error) = out.error {
                    state.errors.push(error);
                }
                state.clipboard_requests.extend(out.clipboard_requests);
                if let Some(link) = out.open_link {
                    state.open_links.push(link);
                }
                if let Some(rect) = overlay {
                    ui.interact(rect, Id::unique("test-overlay"), Sense::click_and_drag());
                }
            },
            State {
                doc,
                view,
                errors: Vec::new(),
                clipboard_requests: Vec::new(),
                open_links: Vec::new(),
            },
        );
    harness.run_steps(3);
    harness.state_mut().view.set_zoom(1.0);
    harness.run_steps(2);
    harness
}

fn point(h: &Harness<'_, State>, p: Vec2) -> Pos2 {
    h.state().view.xf().pos(p)
}

fn set_tool(h: &mut Harness<'_, State>, tool: BoardTool) {
    h.state_mut().view.set_board_tool(tool);
    h.run_steps(2);
}

fn drag(h: &mut Harness<'_, State>, start: Pos2, end: Pos2) {
    h.hover_at(start);
    h.drag_at(start);
    h.run_steps(1);
    h.hover_at(start + (end - start) * 0.5);
    h.run_steps(2);
    h.hover_at(end);
    h.run_steps(2);
}

fn finish_drag(h: &mut Harness<'_, State>, end: Pos2) {
    h.drop_at(end);
    h.run_steps(3);
}

fn begin_alt_drag(h: &mut Harness<'_, State>, start: Pos2, end: Pos2) {
    h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
    h.hover_at(start);
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::ALT,
    });
    h.run_steps(1);
    h.hover_at(start + (end - start) * 0.5);
    h.run_steps(2);
    h.hover_at(end);
    h.run_steps(2);
}

fn finish_alt_drag(h: &mut Harness<'_, State>, end: Pos2, modifiers: Modifiers) {
    h.event(egui::Event::PointerButton {
        pos: end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers,
    });
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, State>, point: Pos2, modifiers: Modifiers) {
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.hover_at(point);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: point,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        });
        h.run_steps(1);
    }
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(1);
}

fn shape(sheet: &mut Sheet, x: f32, y: f32, label: &str) -> CanvasObjectId {
    let mut object = CanvasObject::shape(
        ShapeKind::Rectangle,
        thinoda_core::Rect::from_center_size(Vec2::new(x, y), Vec2::new(120.0, 80.0)),
    );
    if let CanvasObjectKind::Shape { label: text, .. } = &mut object.kind {
        *text = label.into();
    }

    sheet.add_canvas_object(object).unwrap()
}

#[test]
fn selected_table_cell_offers_canvas_append_buttons() {
    let mut sheet = board();
    let table = sheet
        .insert_canvas_table(Vec2::new(0.0, 0.0), 2, 2, None)
        .unwrap();
    let cell = sheet.canvas.scene.tables[&table].cells[0].id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    h.get_by_label("Insert row below").click();
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows.len(),
        3
    );
    let button = h.get_by_label("Insert column right").rect().center();
    click(&mut h, button, Modifiers::NONE);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table]
            .columns
            .len(),
        3
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table]
            .columns
            .len(),
        2
    );
}

#[test]
fn table_append_controls_support_pointer_and_keyboard() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(table);
    h.run_steps(3);
    let button = h.get_by_label("Insert row below").rect().center();
    click(&mut h, button, Modifiers::NONE);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows.len(),
        3
    );
    h.get_by_label("Insert column right").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table]
            .columns
            .len(),
        3
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn table_append_controls_do_not_cover_selected_cell_handles() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(1, 1).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    let row = h.get_by_label("Insert row below").rect();
    let column = h.get_by_label("Insert column right").rect();
    for label in [
        "Add connected shape below",
        "Add connected shape to the right",
        "Resize board item",
    ] {
        if let Some(handle) = h.query_by_label(label) {
            assert!(!row.intersects(handle.rect()), "{label}");
            assert!(!column.intersects(handle.rect()), "{label}");
        }
    }
    click(&mut h, row.center(), Modifiers::NONE);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows.len(),
        3
    );
}

#[test]
fn table_track_handles_resize_with_pointer_and_keyboard() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(0, 0).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    let start = h.get_by_label("Row height").rect().center();
    let end = start + vec2(0.0, 25.0);
    drag(&mut h, start, end);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows[0],
        40.0
    );
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows[0],
        65.0
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows[0],
        40.0
    );
    h.run_steps(3);
    h.get_by_label("Column width").focus();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].columns[0],
        121.0
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn table_track_drag_cancel_preserves_original_geometry() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(0, 0).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    let start = h.get_by_label("Row height").rect().center();
    let end = start + vec2(0.0, 25.0);
    drag(&mut h, start, end);
    h.key_press(Key::Escape);
    h.run_steps(1);
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows[0],
        40.0
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn table_delete_controls_remove_tracks_with_pointer_and_keyboard() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 3, 3, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(1, 1).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    let button = h.get_by_label("Delete row").rect().center();
    click(&mut h, button, Modifiers::NONE);
    h.run_steps(2);
    let tables = |h: &Harness<'_, State>| h.state().doc.sheet().canvas.scene.tables[&table].clone();
    assert_eq!(tables(&h).rows.len(), 2);
    assert!(h.state().doc.sheet().canvas.object(cell).is_none());
    let below = tables(&h).cell_at(1, 1).unwrap().id;
    assert_eq!(h.state().view.board_selection, vec![below]);

    h.get_by_label("Delete column").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(tables(&h).columns.len(), 2);
    let next = tables(&h).cell_at(1, 1).unwrap().id;
    assert_eq!(h.state().view.board_selection, vec![next]);
    assert!(h.get_by_label("Delete column").is_focused());
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(tables(&h).columns.len(), 1);
    assert!(h.query_by_label("Delete column").is_none());
    let last = tables(&h).cell_at(1, 0).unwrap().id;
    assert_eq!(h.state().view.board_selection, vec![last]);
    assert!(h.query_by_label("Delete row").is_some());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);

    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert_eq!(tables(&h).rows.len(), 3);
    assert_eq!(tables(&h).columns.len(), 3);
    assert!(h.state().doc.sheet().canvas.object(cell).is_some());
    assert!(h.state_mut().doc.redo());
    assert_eq!(tables(&h).rows.len(), 2);
}

#[test]
fn table_delete_controls_keep_merged_cells_and_respect_limits() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 3, 2, None).unwrap();
    let cells = &sheet.canvas.scene.tables[&table];
    let merge = [
        cells.cell_at(0, 0).unwrap().id,
        cells.cell_at(1, 0).unwrap().id,
    ];
    let merged = sheet.merge_canvas_table_cells(table, &merge).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(merged);
    h.run_steps(3);
    h.get_by_label("Delete row").click();
    h.run_steps(3);
    let current = h.state().doc.sheet().canvas.scene.tables[&table].clone();
    assert_eq!(current.rows.len(), 2);
    assert_eq!(current.cell(merged).unwrap().row_span, 1);
    assert_eq!(h.state().view.board_selection, vec![merged]);

    let one_row = {
        let mut sheet = board();
        let table = sheet.insert_canvas_table(Vec2::ZERO, 1, 2, None).unwrap();
        (sheet.canvas.scene.tables[&table].cells[0].id, sheet)
    };
    let mut h = harness(one_row.1);
    h.state_mut().view.select_board_object(one_row.0);
    h.run_steps(3);
    assert!(h.query_by_label("Delete row").is_none());
    assert!(h.query_by_label("Delete column").is_some());

    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cells[0].id;
    sheet.canvas.object_mut(table).unwrap().locked = true;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    assert!(h.query_by_label("Delete row").is_none());
    assert!(h.query_by_label("Delete column").is_none());
}

#[test]
fn table_delete_controls_avoid_other_handles_and_work_on_maps() {
    let mut sheet = Sheet::new("Map", "Root");
    let table = sheet
        .insert_canvas_table(Vec2::new(400.0, 200.0), 2, 2, None)
        .unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(0, 0).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    let deletes = [
        h.get_by_label("Delete row").rect(),
        h.get_by_label("Delete column").rect(),
    ];
    assert!(!deletes[0].intersects(deletes[1]));
    for label in [
        "Insert row below",
        "Insert column right",
        "Row height",
        "Column width",
        "Add connected shape below",
        "Add connected shape to the right",
        "Resize board item",
    ] {
        for handle in h.query_all_by_label(label) {
            for delete in deletes {
                assert!(!delete.intersects(handle.rect()), "{label}");
            }
        }
    }
    let button = deletes[1].center();
    click(&mut h, button, Modifiers::NONE);
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table]
            .columns
            .len(),
        1
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn tab_traverses_table_controls_including_delete_buttons() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cell_at(0, 0).unwrap().id;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(cell);
    h.run_steps(3);
    h.get_by_label("Row height").focus();
    h.run_steps(2);
    let order = [
        "Column width",
        "Delete row",
        "Delete column",
        "Insert row below",
        "Insert column right",
    ];
    for label in order {
        h.key_press(Key::Tab);
        h.run_steps(2);
        assert!(h.get_by_label(label).is_focused(), "{label}");
    }
    for label in order.iter().rev().skip(1) {
        h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        h.run_steps(2);
        assert!(h.get_by_label(label).is_focused(), "{label}");
    }
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.get_by_label("Delete row").is_focused());
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows.len(),
        2
    );
}

#[test]
fn editing_table_cell_grows_row_and_undoes_in_one_step() {
    let mut sheet = board();
    let table = sheet.insert_canvas_table(Vec2::ZERO, 1, 1, None).unwrap();
    let cell = sheet.canvas.scene.tables[&table].cells[0].id;
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.select_board_object(cell);
        assert!(state.view.begin_board_label(&state.doc, cell));
    }
    h.run_steps(3);
    h.get_by_label("Board object label")
        .type_text("one two three four five six seven eight nine ten eleven twelve");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().doc.sheet().canvas.scene.tables[&table].rows[0] > 40.0);
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.scene.tables[&table].rows[0],
        40.0
    );
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(cell)
            .unwrap()
            .label()
            .is_empty()
    );
}

#[test]
fn stencil_handle_drag_updates_its_parameter_and_is_undoable() {
    let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
    let definition = package.definition("folder").unwrap();
    let object =
        thinoda_core::stencil_object::new_object(package, definition, Vec2::new(100.0, 100.0));
    let render = thinoda_core::stencil_object::render(&object).unwrap();
    let start =
        thinoda_core::stencil_object::local_to_sheet(&object, &render, render.handles[0].at);
    let end = start + Vec2::new(12.0, 0.0);
    let mut sheet = board();
    let id = sheet.add_canvas_object(object).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(2);

    let start = point(&h, start);
    let end = point(&h, end);
    drag(&mut h, start, end);
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .stencil
            .as_ref()
            .unwrap()
            .parameters
            .is_empty()
    );
    assert_eq!(
        crate::view::board_input::stencil_handle_preview(&h.state().view)
            .unwrap()
            .stencil
            .unwrap()
            .parameters
            .get("tabWidth"),
        Some(&52.0)
    );
    finish_drag(&mut h, end);

    let stencil = h
        .state()
        .doc
        .sheet()
        .canvas
        .object(id)
        .unwrap()
        .stencil
        .as_ref()
        .unwrap();
    assert_eq!(stencil.parameters.get("tabWidth"), Some(&52.0));
    assert!(h.state_mut().doc.undo());
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .stencil
            .as_ref()
            .unwrap()
            .parameters
            .is_empty()
    );
}

#[test]
fn stencil_handle_can_be_adjusted_with_the_keyboard() {
    let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
    let definition = package.definition("folder").unwrap();
    let object =
        thinoda_core::stencil_object::new_object(package, definition, Vec2::new(100.0, 100.0));
    let mut sheet = board();
    let id = sheet.add_canvas_object(object).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(2);

    h.get_by_label("Tab width").click();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(2);

    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .stencil
            .as_ref()
            .unwrap()
            .parameters
            .get("tabWidth"),
        Some(&41.0)
    );
    assert!(h.state_mut().doc.undo());
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .stencil
            .as_ref()
            .unwrap()
            .parameters
            .is_empty()
    );
}

#[test]
fn deep_board_duplication_fails_before_layout_and_preserves_history() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::ZERO,
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let mut parent = card;
    for _ in 0..=thinoda_core::clipboard::MAX_TOPIC_CLIPBOARD_DEPTH {
        parent = sheet.add_child(parent, None, "Child");
    }
    let frame = sheet
        .create_board_frame(
            "Frame",
            thinoda_core::Rect::from_min_size(Vec2::new(-100.0, -100.0), Vec2::new(200.0, 200.0)),
        )
        .unwrap();
    sheet.set_zone_members(frame, vec![card], vec![]).unwrap();
    let mut doc = Document::new(Workbook::new(sheet));
    let mut view = MapView::default();
    let before = doc.workbook().clone();

    view.select_only(card);
    for action in [Action::Copy, Action::Cut, Action::Duplicate] {
        let error = apply_action(&mut doc, &mut view, action).unwrap_err();
        assert!(error.to_string().contains("depth"), "{error}");
        assert_eq!(doc.workbook(), &before);
        assert!(!doc.can_undo());
    }
    let error =
        board_actions::duplicate_selection(&mut doc, &mut view, Vec2::new(20.0, 20.0)).unwrap_err();
    assert!(error.to_string().contains("depth"), "{error}");
    assert_eq!(doc.workbook(), &before);

    view.select_object(ObjectSelection::Zone(frame));
    let error =
        board_actions::duplicate_selection(&mut doc, &mut view, Vec2::new(20.0, 20.0)).unwrap_err();
    assert!(error.to_string().contains("depth"), "{error}");
    assert_eq!(doc.workbook(), &before);
    assert!(!doc.can_undo());
}

#[test]
#[ignore = "manual full canvas CPU measurement"]
fn measure_large_board_canvas_pass() {
    use std::{hint::black_box, time::Instant};
    use thinoda_core::{Color, InkStroke, InkTool};

    for strokes in [1_000, 10_000] {
        let mut sheet = board();
        for index in 0..strokes {
            let origin = Vec2::new((index % 100) as f32 * 80.0, (index / 100) as f32 * 80.0);
            let points = (0..64)
                .map(|point| {
                    let x = point as f32;
                    origin + Vec2::new(x, (x * 0.2).sin() * 6.0)
                })
                .collect();
            sheet
                .add_canvas_object(CanvasObject::ink(InkStroke::new(
                    InkTool::Pen,
                    Color::rgb(40, 100, 220),
                    2.0,
                    points,
                )))
                .unwrap();
        }
        for index in 0..50 {
            sheet
                .add_card(
                    &format!("Image {index}"),
                    Vec2::new(index as f32 * 160.0, -180.0),
                    Card::new(CardKind::Image, Vec2::new(140.0, 100.0)),
                )
                .unwrap();
        }
        let workbook = Workbook::new(sheet);
        workbook.validate().unwrap();
        for accesskit in [false, true] {
            let mut doc = Document::new(workbook.clone());
            let mut view = MapView {
                show_add_controls: false,
                ..Default::default()
            };
            let ctx = egui::Context::default();
            if accesskit {
                ctx.enable_accesskit();
            }
            let mut samples = Vec::new();
            for sample in 0..23 {
                let start = Instant::now();
                let output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(MapCanvas::show(ui, &mut doc, &mut view).error.is_none());
                    },
                );
                let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                black_box(output);
                if sample >= 3 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            eprintln!(
                "strokes={strokes} cards=50 accesskit={accesskit} p50_ms={:.3} p95_ms={:.3}",
                samples[9], samples[18]
            );
        }
    }
}

#[test]
fn board_duplication_transaction_remaps_mixed_groups_and_skips_locked_items() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 0.0, 0.0, "Grouped shape");
    let connector = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Topic(card),
            Endpoint::Object(object),
        )))
        .unwrap();
    let group = sheet
        .group_board_members(&[
            BoardMember::Card(card),
            BoardMember::Object(object),
            BoardMember::Object(connector),
        ])
        .unwrap();
    let locked = shape(&mut sheet, 350.0, 0.0, "Locked");
    sheet
        .set_board_members_locked(&[BoardMember::Object(locked)], true)
        .unwrap();
    let locked_card = sheet
        .add_card(
            "Locked group card",
            Vec2::new(500.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let locked_group_object = shape(&mut sheet, 500.0, 180.0, "Locked group member");
    sheet
        .group_board_members(&[
            BoardMember::Card(locked_card),
            BoardMember::Object(locked_group_object),
        ])
        .unwrap();
    sheet
        .set_board_members_locked(&[BoardMember::Card(locked_card)], true)
        .unwrap();
    let standalone = shape(&mut sheet, 200.0, 200.0, "Standalone");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.selection = vec![card];
        state.view.board_selection = vec![locked, locked_group_object, standalone];
        let layout = state.view.layout_for(&state.doc);
        let payload =
            thinoda_core::clipboard::copy_board_selection(state.doc.sheet(), &layout, &[card], &[])
                .unwrap()
                .unwrap();
        state.view.set_board_clipboard(Some(payload));
    }
    let before = h.state().doc.workbook().clone();
    let clipboard = h.state().view.board_clipboard().cloned();
    let delta = Vec2::new(60.0, 40.0);
    {
        let state = h.state_mut();
        assert!(
            board_actions::duplicate_selection(&mut state.doc, &mut state.view, delta).unwrap()
        );
    }
    assert_eq!(h.state().view.board_clipboard(), clipboard.as_ref());
    let sheet = h.state().doc.sheet();
    let copied_card = h.state().view.selection[0];
    assert_ne!(copied_card, card);
    assert_eq!(
        sheet.topic(copied_card).unwrap().position,
        Some(Vec2::new(-140.0, 40.0))
    );
    let copied_objects = &h.state().view.board_selection;
    assert_eq!(copied_objects.len(), 3);
    let copied_shape = copied_objects
        .iter()
        .copied()
        .find(|id| sheet.canvas.object(*id).unwrap().label() == "Grouped shape")
        .unwrap();
    let copied_standalone = copied_objects
        .iter()
        .copied()
        .find(|id| sheet.canvas.object(*id).unwrap().label() == "Standalone")
        .unwrap();
    let copied_connector = copied_objects
        .iter()
        .copied()
        .find(|id| sheet.canvas.object(*id).unwrap().is_connector())
        .unwrap();
    assert_ne!(copied_shape, object);
    assert_ne!(copied_standalone, standalone);
    assert_eq!(
        sheet.canvas.object(copied_shape).unwrap().rect.center(),
        Vec2::new(60.0, 40.0)
    );
    assert_eq!(
        sheet
            .canvas
            .object(copied_standalone)
            .unwrap()
            .rect
            .center(),
        Vec2::new(260.0, 240.0)
    );
    let copied_group = sheet.canvas.object(copied_shape).unwrap().group.unwrap();
    assert_ne!(copied_group, group);
    assert_eq!(
        sheet.board_member_group(BoardMember::Card(copied_card)),
        Some(copied_group)
    );
    assert_eq!(
        sheet.canvas.object(copied_connector).unwrap().group,
        Some(copied_group)
    );
    let CanvasObjectKind::Connector(copied_line) =
        &sheet.canvas.object(copied_connector).unwrap().kind
    else {
        panic!("expected copied connector");
    };
    assert_eq!(copied_line.from, Endpoint::Topic(copied_card));
    assert_eq!(copied_line.to, Endpoint::Object(copied_shape));
    assert_eq!(
        sheet.canvas.object(locked),
        before.sheets[0].canvas.object(locked)
    );
    assert_eq!(
        sheet.topic(locked_card),
        before.sheets[0].topic(locked_card)
    );
    assert_eq!(
        sheet.canvas.object(locked_group_object),
        before.sheets[0].canvas.object(locked_group_object)
    );
    sheet.validate().unwrap();
    let after = h.state().doc.workbook().clone();
    assert_eq!(h.state().doc.undo_label(), Some("Duplicate board items"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &after);
}

#[test]
fn board_duplication_transaction_copies_empty_frame_in_one_edit() {
    let mut sheet = board();
    let rect =
        thinoda_core::Rect::from_min_size(Vec2::new(-200.0, -100.0), Vec2::new(400.0, 200.0));
    let frame = sheet.create_board_frame("Empty frame", rect).unwrap();
    let mut h = harness(sheet);
    h.state_mut()
        .view
        .select_object(ObjectSelection::Zone(frame));
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(
            board_actions::duplicate_selection(
                &mut state.doc,
                &mut state.view,
                Vec2::new(30.0, 40.0)
            )
            .unwrap()
        );
    }
    let ObjectSelection::Zone(copy) = h.state().view.selected_object.unwrap() else {
        panic!("expected copied frame selection");
    };
    let copied = h
        .state()
        .doc
        .sheet()
        .zones
        .iter()
        .find(|zone| zone.id == copy)
        .unwrap();
    assert_ne!(copy, frame);
    assert!(copied.roots.is_empty() && copied.keep_empty);
    assert_eq!(copied.frame, rect.translate(Vec2::new(30.0, 40.0)));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
}

#[test]
fn board_duplication_transaction_is_atomic_for_locks_and_invalid_coordinates() {
    let mut sheet = board();
    let first = shape(&mut sheet, -200.0, 0.0, "Locked group");
    let second = shape(&mut sheet, 0.0, 0.0, "Group member");
    sheet
        .group_board_members(&[BoardMember::Object(first), BoardMember::Object(second)])
        .unwrap();
    sheet
        .set_board_members_locked(&[BoardMember::Object(first)], true)
        .unwrap();
    let near_edge = shape(&mut sheet, 999_930.0, 0.0, "Edge");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![second];
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(
            !board_actions::duplicate_selection(
                &mut state.doc,
                &mut state.view,
                Vec2::new(10.0, 0.0)
            )
            .unwrap()
        );
    }
    assert_eq!(h.state().view.board_selection, vec![second]);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());

    h.state_mut().view.board_selection = vec![near_edge];
    {
        let state = h.state_mut();
        assert!(
            board_actions::duplicate_selection(
                &mut state.doc,
                &mut state.view,
                Vec2::new(40.0, 0.0)
            )
            .is_err()
        );
        assert!(
            board_actions::duplicate_selection(
                &mut state.doc,
                &mut state.view,
                Vec2::new(f32::NAN, 0.0)
            )
            .is_err()
        );
    }
    assert_eq!(h.state().view.board_selection, vec![near_edge]);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
}

#[test]
fn board_duplication_transaction_copies_frames_and_rejects_locked_contents() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Framed card",
            Vec2::ZERO,
            Card::new(CardKind::Sticky, Vec2::new(100.0, 80.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 160.0, 0.0, "Grouped shape");
    sheet
        .group_board_members(&[BoardMember::Card(card), BoardMember::Object(object)])
        .unwrap();
    let rect =
        thinoda_core::Rect::from_min_size(Vec2::new(-150.0, -120.0), Vec2::new(400.0, 240.0));
    let frame = sheet.create_board_frame("Frame", rect).unwrap();
    sheet
        .set_zone_members(frame, vec![card], vec![object])
        .unwrap();
    sheet.zones[0].color = Some(thinoda_core::Color::rgb(10, 20, 30));
    sheet.zones[0].clip = true;
    let mut h = harness(sheet);
    h.state_mut()
        .view
        .select_object(ObjectSelection::Zone(frame));
    let before = h.state().doc.workbook().clone();
    let delta = Vec2::new(80.0, 40.0);
    {
        let state = h.state_mut();
        assert!(
            board_actions::duplicate_selection(&mut state.doc, &mut state.view, delta).unwrap()
        );
    }
    let sheet = h.state().doc.sheet();
    let ObjectSelection::Zone(copied_id) = h.state().view.selected_object.unwrap() else {
        panic!("expected copied frame selection");
    };
    let copied = sheet
        .zones
        .iter()
        .find(|zone| zone.id == copied_id)
        .unwrap();
    assert_ne!(copied.id, frame);
    assert_eq!(copied.frame, rect.translate(delta));
    assert_eq!(copied.name, "Frame");
    assert_eq!(copied.color, sheet.zones[0].color);
    assert!(copied.clip && copied.keep_empty);
    assert_eq!(copied.roots.len(), 1);
    assert_ne!(copied.roots[0], card);
    assert_eq!(copied.objects.len(), 1);
    assert_ne!(copied.objects[0], object);
    assert_eq!(sheet.topic(copied.roots[0]).unwrap().position, Some(delta));
    let copied_group = sheet
        .board_member_group(BoardMember::Card(copied.roots[0]))
        .unwrap();
    assert!(sheet.canvas.objects.iter().any(|item| {
        item.id != object
            && item.group == Some(copied_group)
            && item.rect.center() == Vec2::new(240.0, 40.0)
    }));
    sheet.validate().unwrap();
    assert_eq!(h.state().doc.undo_label(), Some("Duplicate board frame"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());

    {
        let state = h.state_mut();
        state
            .doc
            .edit_sheet("Lock", |sheet| {
                sheet
                    .set_board_members_locked(&[BoardMember::Object(object)], true)
                    .map_err(thinoda_core::EditError::Invalid)
            })
            .unwrap();
        state.view.select_object(ObjectSelection::Zone(frame));
    }
    let locked = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        let error =
            board_actions::duplicate_selection(&mut state.doc, &mut state.view, delta).unwrap_err();
        assert!(error.to_string().contains("locked"));
    }
    assert_eq!(h.state().doc.workbook(), &locked);
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(frame))
    );
}

#[test]
fn board_alt_drag_copies_mixed_group_on_release_and_undoes_once() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 0.0, 0.0, "Shape");
    let line = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Topic(card),
            Endpoint::Object(object),
        )))
        .unwrap();
    sheet
        .group_board_members(&[
            BoardMember::Card(card),
            BoardMember::Object(object),
            BoardMember::Object(line),
        ])
        .unwrap();
    let mut h = harness(sheet);
    let start = point(&h, Vec2::ZERO);
    click(&mut h, start, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    let end = start + vec2(80.0, 55.0);
    begin_alt_drag(&mut h, start, end);
    assert_eq!(h.state().doc.workbook(), &before);
    // The operation is latched at drag start, even if Alt is released first.
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(1);
    finish_alt_drag(&mut h, end, Modifiers::NONE);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    let sheet = h.state().doc.sheet();
    assert_eq!(
        sheet.canvas.object(object),
        before.sheets[0].canvas.object(object)
    );
    assert_eq!(sheet.topic(card), before.sheets[0].topic(card));
    assert_eq!(h.state().view.selection.len(), 1);
    assert_eq!(h.state().view.board_selection.len(), 2);
    let copied_card = h.state().view.selection[0];
    let copied_shape = h
        .state()
        .view
        .board_selection
        .iter()
        .copied()
        .find(|id| sheet.canvas.object(*id).unwrap().label() == "Shape")
        .unwrap();
    let copied_line = h
        .state()
        .view
        .board_selection
        .iter()
        .copied()
        .find(|id| sheet.canvas.object(*id).unwrap().is_connector())
        .unwrap();
    assert_eq!(
        sheet.topic(copied_card).unwrap().position,
        Some(Vec2::new(-120.0, 55.0))
    );
    assert_eq!(
        sheet.canvas.object(copied_shape).unwrap().rect.center(),
        Vec2::new(80.0, 55.0)
    );
    let CanvasObjectKind::Connector(copied) = &sheet.canvas.object(copied_line).unwrap().kind
    else {
        panic!("expected copied connector");
    };
    assert_eq!(copied.from, Endpoint::Topic(copied_card));
    assert_eq!(copied.to, Endpoint::Object(copied_shape));
    let after = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &after);
}

#[test]
fn board_alt_arrow_duplicates_in_each_direction_and_focuses_the_copy() {
    for (modifiers, key, delta) in [
        (Modifiers::ALT, Key::ArrowLeft, Vec2::new(-10.0, 0.0)),
        (Modifiers::ALT, Key::ArrowRight, Vec2::new(10.0, 0.0)),
        (Modifiers::ALT, Key::ArrowUp, Vec2::new(0.0, -10.0)),
        (Modifiers::ALT, Key::ArrowDown, Vec2::new(0.0, 10.0)),
        (
            Modifiers::ALT.plus(Modifiers::SHIFT),
            Key::ArrowRight,
            Vec2::new(40.0, 0.0),
        ),
    ] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "Keyboard copy");
        let mut h = harness(sheet);
        h.get_by_label("Rectangle: Keyboard copy").focus();
        h.run_steps(2);
        let before = h.state().doc.workbook().clone();
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        assert_eq!(h.state().view.board_selection.len(), 1);
        let copied = h.state().view.board_selection[0];
        assert_ne!(copied, id);
        assert_eq!(
            h.state()
                .doc
                .sheet()
                .canvas
                .object(copied)
                .unwrap()
                .rect
                .center(),
            delta
        );
        assert_eq!(
            h.state()
                .doc
                .sheet()
                .canvas
                .object(id)
                .unwrap()
                .rect
                .center(),
            Vec2::ZERO
        );
        assert!(
            h.get_by_label("Rectangle: Keyboard copy, Selected")
                .is_focused()
        );
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(!h.state().doc.can_undo());
    }
}

#[test]
fn board_alt_arrow_repeats_without_collapsing_a_mixed_group_selection() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Group card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 0.0, 0.0, "Group shape");
    let line = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Topic(card),
            Endpoint::Object(object),
        )))
        .unwrap();
    sheet
        .group_board_members(&[
            BoardMember::Card(card),
            BoardMember::Object(object),
            BoardMember::Object(line),
        ])
        .unwrap();
    let mut h = harness(sheet);
    let shape_point = point(&h, Vec2::ZERO);
    click(&mut h, shape_point, Modifiers::NONE);
    let original = h.state().doc.workbook().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().view.selection.len(), 1);
    assert_eq!(h.state().view.board_selection.len(), 2);
    let first_card = h.state().view.selection[0];
    let first_group = h.state().view.board_selection.clone();
    let first = h.state().doc.workbook().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().view.selection.len(), 1);
    assert_eq!(h.state().view.board_selection.len(), 2);
    let second_card = h.state().view.selection[0];
    assert_ne!(second_card, first_card);
    assert!(
        h.state()
            .view
            .board_selection
            .iter()
            .all(|id| !first_group.contains(id))
    );
    assert_eq!(
        h.state().doc.sheet().topic(second_card).unwrap().position,
        Some(Vec2::new(-200.0, 20.0))
    );
    let second = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &first);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &original);
    assert!(!h.state().doc.can_undo());
    assert!(h.state_mut().doc.redo());
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &second);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn board_alt_arrow_from_focused_handles_copies_instead_of_editing() {
    for label in ["Resize board item", "Rotate board item"] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "Handle");
        let mut h = harness(sheet);
        let start = point(&h, Vec2::ZERO);
        click(&mut h, start, Modifiers::NONE);
        h.get_by_label(label).focus();
        h.run_steps(2);
        let original = h.state().doc.sheet().canvas.object(id).unwrap().clone();
        h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
        h.run_steps(3);
        assert_eq!(h.state().doc.sheet().canvas.object(id), Some(&original));
        let copied = h.state().view.board_selection[0];
        assert_ne!(copied, id);
        assert_eq!(
            h.state().doc.sheet().canvas.object(copied).unwrap().rect,
            original.rect.translate(Vec2::new(10.0, 0.0))
        );
        assert!(h.get_by_label("Rectangle: Handle, Selected").is_focused());
    }
}

#[test]
fn board_alt_arrow_from_focused_connector_endpoint_copies_without_retargeting() {
    let mut sheet = board();
    let id = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-80.0, 0.0)),
            Endpoint::Point(Vec2::new(80.0, 0.0)),
        )))
        .unwrap();
    let mut h = harness(sheet);
    let midpoint = point(&h, Vec2::ZERO);
    click(&mut h, midpoint, Modifiers::NONE);
    h.get_by_label("Connector From").focus();
    h.run_steps(2);
    let original = h.state().doc.sheet().canvas.object(id).unwrap().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().doc.sheet().canvas.object(id), Some(&original));
    let copied = h.state().view.board_selection[0];
    assert_ne!(copied, id);
    let CanvasObjectKind::Connector(connector) =
        &h.state().doc.sheet().canvas.object(copied).unwrap().kind
    else {
        panic!("expected copied connector");
    };
    assert_eq!(connector.from, Endpoint::Point(Vec2::new(-80.0, 10.0)));
    assert_eq!(connector.to, Endpoint::Point(Vec2::new(80.0, 10.0)));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn board_alt_gestures_respect_locks_and_cancel_without_an_edit() {
    let mut sheet = board();
    let first = shape(&mut sheet, -200.0, 0.0, "Locked");
    let second = shape(&mut sheet, 0.0, 0.0, "Grouped");
    sheet
        .group_board_members(&[BoardMember::Object(first), BoardMember::Object(second)])
        .unwrap();
    sheet
        .set_board_members_locked(&[BoardMember::Object(first)], true)
        .unwrap();
    let mut h = harness(sheet);
    let start = point(&h, Vec2::ZERO);
    let end = start + vec2(70.0, 30.0);
    click(&mut h, start, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    h.run_steps(2);
    begin_alt_drag(&mut h, start, end);
    finish_alt_drag(&mut h, end, Modifiers::ALT);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);

    {
        let state = h.state_mut();
        apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(false)).unwrap();
    }
    let unlocked = h.state().doc.workbook().clone();
    begin_alt_drag(&mut h, start, end);
    h.key_press(Key::Escape);
    h.run_steps(1);
    finish_alt_drag(&mut h, end, Modifiers::ALT);
    assert_eq!(h.state().doc.workbook(), &unlocked);
    assert_eq!(h.state().doc.undo_label(), Some("Unlock"));
}

#[test]
fn board_alt_drag_cancels_when_selection_camera_tool_or_pointer_changes() {
    for change in 0..5 {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "Source");
        let other = shape(&mut sheet, 300.0, 0.0, "Other");
        let mut h = harness(sheet);
        let start = point(&h, Vec2::ZERO);
        let end = start + vec2(70.0, 30.0);
        click(&mut h, start, Modifiers::NONE);
        let before = h.state().doc.workbook().clone();
        begin_alt_drag(&mut h, start, end);
        match change {
            0 => h.state_mut().view.board_selection = vec![other],
            1 => h.state_mut().view.offset += vec2(10.0, 0.0),
            2 => h.state_mut().view.set_board_tool(BoardTool::Hand),
            3 => h.event(egui::Event::PointerGone),
            _ => h
                .state_mut()
                .doc
                .update_canvas_object("Concurrent label change", other, |object| {
                    if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
                        *label = "Changed".into();
                    }
                })
                .unwrap(),
        }
        let expected = h.state().doc.workbook().clone();
        h.run_steps(1);
        finish_alt_drag(&mut h, end, Modifiers::ALT);
        assert_eq!(
            h.state().doc.workbook(),
            &expected,
            "unexpected document change for cancellation case {change}"
        );
        assert_eq!(h.state().doc.sheet().canvas.objects.len(), 2);
        assert!(h.state().doc.sheet().canvas.object(id).is_some());
        if change == 4 {
            assert_eq!(h.state().doc.undo_label(), Some("Concurrent label change"));
            assert!(h.state_mut().doc.undo());
            assert_eq!(h.state().doc.workbook(), &before);
        }
        assert!(!h.state().doc.can_undo());
    }
}

#[test]
fn board_alt_drag_cancels_if_the_selected_frame_changes_mid_gesture() {
    let mut sheet = board();
    let first = sheet
        .create_board_frame(
            "First",
            thinoda_core::Rect::from_min_size(Vec2::new(-250.0, -100.0), Vec2::new(200.0, 200.0)),
        )
        .unwrap();
    let second = sheet
        .create_board_frame(
            "Second",
            thinoda_core::Rect::from_min_size(Vec2::new(50.0, -100.0), Vec2::new(200.0, 200.0)),
        )
        .unwrap();
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-150.0, -100.0));
    let end = start + vec2(60.0, 40.0);
    begin_alt_drag(&mut h, start, end);
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(first))
    );
    h.state_mut()
        .view
        .select_object(ObjectSelection::Zone(second));
    h.run_steps(1);
    finish_alt_drag(&mut h, end, Modifiers::ALT);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(second))
    );
    assert!(!h.state().doc.can_undo());
}

#[test]
fn board_alt_duplication_preserves_retained_pending_ink() {
    let mut sheet = board();
    let id = shape(&mut sheet, 200.0, 0.0, "Source");
    let mut h = harness(sheet);
    h.state_mut().view.ink_settings.finish.tolerance = -1.0;
    set_tool(&mut h, BoardTool::Pen);
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = start + vec2(80.0, 0.0);
    drag(&mut h, start, end);
    finish_drag(&mut h, end);
    assert!(h.state().view.has_released_ink_gesture());
    let samples = h.state().view.pending_ink_samples().to_vec();
    assert!(samples.len() >= 2);
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        state.view.set_board_tool(BoardTool::Select);
        state.view.board_selection = vec![id];
        let error = board_actions::duplicate_selection(
            &mut state.doc,
            &mut state.view,
            Vec2::new(10.0, 0.0),
        )
        .unwrap_err();
        assert!(error.to_string().contains("pending ink"));
    }
    h.ctx
        .memory_mut(|memory| memory.request_focus(MapCanvas::id()));
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.pending_ink_samples(), samples);
    assert!(h.state().view.has_released_ink_gesture());
    assert!(!h.state().doc.can_undo());
}

#[test]
fn board_alt_arrow_reports_coordinate_errors_without_losing_redo_or_selection() {
    let mut sheet = board();
    let id = shape(&mut sheet, 999_940.0, 0.0, "Edge");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state
            .doc
            .update_canvas_object("Change label", id, |object| {
                if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
                    *label = "Changed".into();
                }
            })
            .unwrap();
        assert!(state.doc.undo());
        state.view.board_selection = vec![id];
    }
    h.ctx
        .memory_mut(|memory| memory.request_focus(MapCanvas::id()));
    h.run_steps(1);
    let before = h.state().doc.workbook().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.board_selection, vec![id]);
    assert!(h.state().doc.can_redo());
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("range")
                || error.to_string().contains("coordinate")
                || error.to_string().contains("invalid")),
        "{:?}",
        h.state().errors
    );
}

#[test]
fn board_alt_drag_and_arrow_duplicate_a_persistent_empty_frame() {
    let mut sheet = board();
    let rect =
        thinoda_core::Rect::from_min_size(Vec2::new(-200.0, -100.0), Vec2::new(400.0, 200.0));
    let frame = sheet.create_board_frame("Empty", rect).unwrap();
    let mut h = harness(sheet);
    let start = point(&h, rect.min + Vec2::new(100.0, 0.0));
    let end = start + vec2(60.0, 40.0);
    let before = h.state().doc.workbook().clone();
    begin_alt_drag(&mut h, start, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_alt_drag(&mut h, end, Modifiers::ALT);
    let ObjectSelection::Zone(copied) = h.state().view.selected_object.unwrap() else {
        panic!("expected copied frame");
    };
    assert_ne!(copied, frame);
    assert_eq!(
        h.state().doc.sheet().zones[1].frame,
        rect.translate(Vec2::new(60.0, 40.0))
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());

    h.state_mut()
        .view
        .select_object(ObjectSelection::Zone(frame));
    h.ctx
        .memory_mut(|memory| memory.request_focus(MapCanvas::id()));
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(
        h.state().doc.sheet().zones[1].frame,
        rect.translate(Vec2::new(0.0, 10.0))
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn board_alt_shortcuts_leave_legacy_tree_reordering_unchanged() {
    for hidden in [false, true] {
        let mut sheet = Sheet::new("Map", "Root");
        let parent = if hidden {
            sheet.root_mode = SheetRootMode::Hidden;
            sheet.add_floating("Tree", Vec2::ZERO)
        } else {
            sheet.root
        };
        let first = sheet.add_child(parent, None, "First");
        let second = sheet.add_child(parent, None, "Second");
        let mut h = harness(sheet);
        h.state_mut().view.select_only(second);
        h.ctx
            .memory_mut(|memory| memory.request_focus(MapCanvas::id()));
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
        h.run_steps(2);
        assert_eq!(h.state().doc.sheet().children(parent), &[second, first]);
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.sheet().children(parent), &[first, second]);
        assert!(!h.state().doc.can_undo());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

fn touch(h: &mut Harness<'_, State>, phase: egui::TouchPhase, position: Pos2) {
    h.event(egui::Event::PointerMoved(position));
    h.event(egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos: position,
        force: None,
    });
    if matches!(phase, egui::TouchPhase::Start | egui::TouchPhase::End) {
        h.event(egui::Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: phase == egui::TouchPhase::Start,
            modifiers: Modifiers::NONE,
        });
    }
    h.run_steps(1);
}

fn connector<'a>(h: &'a Harness<'_, State>, id: CanvasObjectId) -> &'a CanvasConnector {
    let CanvasObjectKind::Connector(connector) =
        &h.state().doc.sheet().canvas.object(id).unwrap().kind
    else {
        panic!("expected connector");
    };
    connector
}

#[test]
fn mouse_shape_creation_and_drag_are_each_single_undoable_edits() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Diamond));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(-40.0, 20.0));
    drag(&mut h, start, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    let object = &h.state().doc.sheet().canvas.objects[0];
    assert!(matches!(
        object.kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::Diamond,
            ..
        }
    ));
    assert_eq!(
        object.rect,
        thinoda_core::Rect::from_min_size(Vec2::new(-200.0, -100.0), Vec2::new(160.0, 120.0))
    );
    let id = object.id;
    let created = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state_mut().doc.undo());
    assert!(h.state_mut().doc.redo());
    h.run_steps(2);
    set_tool(&mut h, BoardTool::Select);
    let center = point(&h, Vec2::new(-120.0, -40.0));
    let end = center + vec2(70.0, 35.0);
    drag(&mut h, center, end);
    assert_eq!(h.state().doc.workbook(), &created);
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().rect.min,
        Vec2::new(-130.0, -65.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &created);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn armed_shape_click_on_content_selects_and_shows_handles_without_creating() {
    let mut sheet = board();
    let existing = shape(&mut sheet, 0.0, 0.0, "Existing");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Ellipse));
    let before = h.state().doc.workbook().clone();
    let center = point(&h, Vec2::ZERO);
    h.hover_at(center);
    h.run_steps(2);
    assert!(h.state().view.board_input.armed_hover);
    assert_eq!(h.state().view.board_input.ghost, None);

    click(&mut h, center, Modifiers::NONE);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.board_selection, vec![existing]);
    assert_eq!(
        h.state().view.board_tool,
        BoardTool::Shape(ShapeKind::Ellipse)
    );
    assert!(h.query_by_label("Resize board item").is_some());
    assert!(h.query_by_label("Rotate board item").is_some());

    let end = center + vec2(70.0, 35.0);
    drag(&mut h, center, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(existing)
            .unwrap()
            .rect
            .min,
        Vec2::new(10.0, -5.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn armed_shape_click_on_empty_space_creates_one_undoable_shape_and_shows_a_ghost() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Existing");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Ellipse));
    let before = h.state().doc.workbook().clone();
    let empty = point(&h, Vec2::new(-360.0, -240.0));
    h.hover_at(empty);
    h.run_steps(2);
    assert!(!h.state().view.board_input.armed_hover);
    assert_eq!(h.state().view.board_input.ghost, Some(empty));

    click(&mut h, empty, Modifiers::NONE);
    let objects = &h.state().doc.sheet().canvas.objects;
    assert_eq!(objects.len(), 2);
    assert!(objects.iter().any(|object| matches!(
        object.kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::Ellipse,
            ..
        }
    )));
    assert_eq!(
        h.state().view.board_tool,
        BoardTool::Shape(ShapeKind::Ellipse)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn final_state_ghost_and_creation_preserve_the_filled_inner_ellipse() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::FinalState));
    let empty = point(&h, Vec2::new(-300.0, -200.0));
    h.hover_at(empty);
    h.run_steps(3);
    let ghost_paths: Vec<Vec<Pos2>> = h
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path)
                if path.closed && path.points.len() == 49 && path.fill.a() > 0 =>
            {
                Some(path.points.clone())
            }
            _ => None,
        })
        .collect();
    click(&mut h, empty, Modifiers::NONE);
    let object = &h.state().doc.sheet().canvas.objects[0];
    assert!(matches!(
        object.kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::FinalState,
            ..
        }
    ));
    assert_eq!(object.rect.size, Vec2::new(30.0, 30.0));
    assert_eq!(object.style.fill, Some(Color::BLACK));
    let expected = thinoda_core::board::shape_geometry(ShapeKind::FinalState, object.rect, 0.0)
        .details
        .remove(0)
        .into_iter()
        .map(|point| h.state().view.xf().pos(point))
        .collect::<Vec<_>>();
    assert!(
        ghost_paths.iter().any(|path| {
            path.iter()
                .zip(&expected)
                .all(|(actual, expected)| actual.distance(*expected) < 0.001)
        }),
        "the ghost must show the filled inner ellipse at its final inset"
    );
    assert!(h.state_mut().doc.undo());
    assert!(h.state().doc.sheet().canvas.objects.is_empty());
    assert!(h.state_mut().doc.redo());
    assert!(matches!(
        h.state().doc.sheet().canvas.objects[0].kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::FinalState,
            ..
        }
    ));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn final_state_creation_contrasts_with_the_current_board_background() {
    for (dark, background, expected) in [
        (false, None, Color::BLACK),
        (true, None, Color::WHITE),
        (true, Some(Color::WHITE), Color::BLACK),
        (false, Some(Color::BLACK), Color::WHITE),
    ] {
        let mut sheet = board();
        sheet.theme.background = background;
        let mut h = harness(sheet);
        h.state_mut().view.dark = dark;
        let settings = &h.state().doc.sheet().theme;
        let resolved =
            thinoda_core::theme::Theme::for_settings(settings).background(settings, dark);
        assert!(
            expected.contrast_on(resolved) >= 4.5,
            "{dark}, {background:?}"
        );
        set_tool(&mut h, BoardTool::Shape(ShapeKind::FinalState));
        let empty = point(&h, Vec2::new(-300.0, -200.0));
        click(&mut h, empty, Modifiers::NONE);
        let object = &h.state().doc.sheet().canvas.objects[0];
        assert_eq!(object.style.fill, Some(expected), "{dark}, {background:?}");
        assert_eq!(
            object.style.stroke,
            Some(expected),
            "{dark}, {background:?}"
        );

        let inserted = {
            let state = h.state_mut();
            state
                .view
                .insert_board_shape(&mut state.doc, ShapeKind::FinalState)
                .unwrap()
        };
        let inserted = h.state().doc.sheet().canvas.object(inserted).unwrap();
        assert_eq!(
            inserted.style.fill,
            Some(expected),
            "{dark}, {background:?}"
        );
        assert_eq!(
            inserted.style.stroke,
            Some(expected),
            "{dark}, {background:?}"
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn double_ellipse_armed_ghost_matches_the_created_inner_outline() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::DoubleEllipse));
    let empty = point(&h, Vec2::new(-300.0, -200.0));
    h.hover_at(empty);
    h.run_steps(3);
    let ghost_paths: Vec<Vec<Pos2>> = h
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) if !path.closed && path.points.len() == 49 => {
                Some(path.points.clone())
            }
            _ => None,
        })
        .collect();
    click(&mut h, empty, Modifiers::NONE);
    let object = &h.state().doc.sheet().canvas.objects[0];
    let expected = thinoda_core::board::shape_geometry_with_style(
        ShapeKind::DoubleEllipse,
        object.rect,
        object.rotation,
        object.rounding,
        object.style.effective_shape_stroke_width(),
        object.double_ellipse_margin,
    )
    .details
    .remove(0)
    .into_iter()
    .map(|point| h.state().view.xf().pos(point))
    .collect::<Vec<_>>();
    assert!(
        ghost_paths.iter().any(|path| {
            path.iter()
                .zip(&expected)
                .all(|(actual, expected)| actual.distance(*expected) < 0.001)
        }),
        "the ghost must use the final shape's absolute inset"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

/// One-finger tap with the touch and pointer events of each phase in the same
/// frame, as platform backends deliver them.
fn tap(h: &mut Harness<'_, State>, position: Pos2) {
    for (phase, pressed) in [
        (egui::TouchPhase::Start, true),
        (egui::TouchPhase::End, false),
    ] {
        h.input_mut().events.extend([
            egui::Event::PointerMoved(position),
            egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(1),
                phase,
                pos: position,
                force: None,
            },
            egui::Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.run_steps(1);
    }
    h.run_steps(2);
}

#[test]
fn armed_shape_touch_tap_selects_content_and_creates_on_empty_space() {
    let mut sheet = board();
    let existing = shape(&mut sheet, 0.0, 0.0, "Existing");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let center = point(&h, Vec2::ZERO);
    tap(&mut h, center);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.board_selection, vec![existing]);

    let empty = point(&h, Vec2::new(300.0, 220.0));
    tap(&mut h, empty);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 2);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn armed_shape_exits_with_escape_or_v_and_edits_a_selection_with_enter() {
    let mut sheet = board();
    let existing = shape(&mut sheet, 0.0, 0.0, "Existing");
    let mut h = harness(sheet);
    for key in [Key::V, Key::Escape] {
        set_tool(&mut h, BoardTool::Shape(ShapeKind::Hexagon));
        // Keep repeated clicks on the same shape out of the double-click window.
        h.run_steps(30);
        let center = point(&h, Vec2::ZERO);
        click(&mut h, center, Modifiers::NONE);
        assert_eq!(h.state().view.board_selection, vec![existing]);
        h.key_press(key);
        h.run_steps(2);
        assert_eq!(h.state().view.board_tool, BoardTool::Select, "{key:?}");
        assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);
    }

    set_tool(&mut h, BoardTool::Shape(ShapeKind::Hexagon));
    h.run_steps(30);
    let center = point(&h, Vec2::ZERO);
    click(&mut h, center, Modifiers::NONE);
    assert_eq!(h.state().view.board_selection, vec![existing]);
    let objects = h.state().doc.sheet().canvas.objects.len();
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), objects);
    assert_eq!(h.state().view.editing_board_object(), Some(existing));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn release(h: &mut Harness<'_, State>, position: Pos2) {
    h.event(egui::Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

fn object_rects(h: &Harness<'_, State>) -> Vec<thinoda_core::Rect> {
    h.state()
        .doc
        .sheet()
        .canvas
        .objects
        .iter()
        .map(|object| object.rect)
        .collect()
}

#[test]
fn library_drop_previews_then_creates_one_undoable_shape_without_changing_the_tool() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Existing");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    egui::DragAndDrop::set_payload(&h.ctx, ShapeDrop(ShapeKind::Ellipse));
    let target = point(&h, Vec2::new(-360.0, -240.0));
    h.hover_at(target);
    h.run_steps(2);
    assert_eq!(
        h.state().view.board_input.drop_ghost,
        Some((ShapeKind::Ellipse, target))
    );
    assert_eq!(h.state().doc.workbook(), &before);

    release(&mut h, target);
    let objects = &h.state().doc.sheet().canvas.objects;
    assert_eq!(objects.len(), 2);
    let created = objects.last().unwrap();
    assert!(matches!(
        created.kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::Ellipse,
            ..
        }
    ));
    let board = &h.state().doc.sheet().board;
    let expected = if board.snap {
        let grid = board.grid_size;
        Vec2::new(
            (-360.0 / grid).round() * grid,
            (-240.0 / grid).round() * grid,
        )
    } else {
        Vec2::new(-360.0, -240.0)
    };
    assert!((created.rect.center() - expected).length() < 0.01);
    assert_eq!(h.state().view.board_selection, vec![created.id]);
    assert_eq!(h.state().view.board_tool, BoardTool::Select);
    assert_eq!(h.state().view.board_input.drop_ghost, None);
    assert!(egui::DragAndDrop::payload::<ShapeDrop>(&h.ctx).is_none());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn stencil_drop_previews_then_pastes_centred_on_the_pointer_as_one_undoable_edit() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Stencil");
    let mut h = harness(sheet);
    let payload = {
        let state = h.state_mut();
        state.view.board_selection = vec![source];
        state
            .view
            .selection_board_payload(&state.doc)
            .unwrap()
            .unwrap()
    };
    h.state_mut().view.board_selection.clear();
    let before = h.state().doc.workbook().clone();
    let bounds = thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0));
    egui::DragAndDrop::set_payload(
        &h.ctx,
        StencilDrop {
            payload: std::sync::Arc::new(payload),
            bounds,
            label: "Insert stencil".into(),
            simplified: false,
        },
    );
    let target = point(&h, Vec2::new(-360.0, -240.0));
    h.hover_at(target);
    h.run_steps(2);
    assert_eq!(
        h.state().view.board_input.stencil_ghost,
        Some((bounds.size, target))
    );
    assert_eq!(h.state().doc.workbook(), &before);

    release(&mut h, target);
    let objects = &h.state().doc.sheet().canvas.objects;
    assert_eq!(objects.len(), 2);
    let created = objects.last().unwrap();
    let board = &h.state().doc.sheet().board;
    let expected = if board.snap {
        let grid = board.grid_size;
        Vec2::new(
            (-360.0 / grid).round() * grid,
            (-240.0 / grid).round() * grid,
        )
    } else {
        Vec2::new(-360.0, -240.0)
    };
    assert!((created.rect.center() - expected).length() < 0.51);
    assert_eq!(h.state().view.board_selection, vec![created.id]);
    assert_eq!(h.state().view.board_input.stencil_ghost, None);
    assert!(egui::DragAndDrop::payload::<StencilDrop>(&h.ctx).is_none());
    assert_eq!(h.state().doc.undo_label(), Some("Insert stencil"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn stencil_drop_over_obscured_targets_does_nothing() {
    let overlay = Rect::from_min_size(pos2(40.0, 40.0), vec2(120.0, 120.0));
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Stencil");
    let mut h = harness_with_overlay(sheet, Some(overlay));
    let payload = {
        let state = h.state_mut();
        state.view.board_selection = vec![source];
        state
            .view
            .selection_board_payload(&state.doc)
            .unwrap()
            .unwrap()
    };
    let before = h.state().doc.workbook().clone();
    egui::DragAndDrop::set_payload(
        &h.ctx,
        StencilDrop {
            payload: std::sync::Arc::new(payload),
            bounds: thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
            label: "Insert stencil".into(),
            simplified: false,
        },
    );
    h.hover_at(overlay.center());
    h.run_steps(2);
    assert_eq!(h.state().view.board_input.stencil_ghost, None);
    release(&mut h, overlay.center());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(egui::DragAndDrop::payload::<StencilDrop>(&h.ctx).is_none());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn library_drop_is_canceled_by_escape_or_obscured_targets() {
    let overlay = Rect::from_min_size(pos2(40.0, 40.0), vec2(120.0, 120.0));
    let mut h = harness_with_overlay(board(), Some(overlay));
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Hexagon));
    let before = h.state().doc.workbook().clone();

    egui::DragAndDrop::set_payload(&h.ctx, ShapeDrop(ShapeKind::Ellipse));
    let target = point(&h, Vec2::new(200.0, 160.0));
    h.hover_at(target);
    h.run_steps(2);
    assert!(h.state().view.board_input.drop_ghost.is_some());
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().view.board_input.drop_ghost, None);
    release(&mut h, target);
    assert_eq!(h.state().doc.workbook(), &before);
    // Escape canceled only the drag; the armed tool stays armed.
    assert_eq!(
        h.state().view.board_tool,
        BoardTool::Shape(ShapeKind::Hexagon)
    );

    egui::DragAndDrop::set_payload(&h.ctx, ShapeDrop(ShapeKind::Ellipse));
    h.hover_at(overlay.center());
    h.run_steps(2);
    assert_eq!(h.state().view.board_input.drop_ghost, None);
    release(&mut h, overlay.center());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(egui::DragAndDrop::payload::<ShapeDrop>(&h.ctx).is_none());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn inserted_shapes_land_in_free_space_beside_the_selection() {
    let mut sheet = board();
    let mut h = harness(board());
    let center = {
        let view = &h.state().view;
        view.xf().sheet(view.canvas_rect.center())
    };
    shape(&mut sheet, center.x, center.y, "Blocker");
    h.state_mut().doc = Document::new(Workbook::new(sheet));
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();

    let state = h.state_mut();
    let first = state
        .view
        .insert_board_shape(&mut state.doc, ShapeKind::Diamond)
        .unwrap();
    let second = state
        .view
        .insert_board_shape(&mut state.doc, ShapeKind::Cloud)
        .unwrap();
    assert_eq!(state.view.board_selection, vec![second]);
    assert_eq!(state.view.board_tool, BoardTool::Select);
    let sheet = state.doc.sheet();
    let rect = |id| sheet.canvas.object(id).unwrap().rect;
    let blocker = sheet.canvas.objects[0].rect;
    for id in [first, second] {
        assert!(!rect(id).expand(4.0).intersects(&blocker), "{id:?}");
    }
    assert!(!rect(first).expand(4.0).intersects(&rect(second)));
    // Same row, each one to the right of what was selected before it.
    assert!(rect(first).center().x > blocker.center().x);
    assert!(rect(second).center().x > rect(first).center().x);
    assert!((rect(second).center().y - rect(first).center().y).abs() < 0.01);
    assert!(state.doc.undo());
    assert_eq!(state.doc.sheet().canvas.objects.len(), 2);
    assert!(state.doc.undo());
    assert_eq!(state.doc.workbook(), &before);
}

#[test]
fn armed_keyboard_insert_avoids_content_at_the_viewport_centre() {
    let mut sheet = board();
    let mut h = harness(board());
    let center = {
        let view = &h.state().view;
        view.xf().sheet(view.canvas_rect.center())
    };
    shape(&mut sheet, center.x, center.y, "Blocker");
    h.state_mut().doc = Document::new(Workbook::new(sheet));
    h.run_steps(2);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Ellipse));
    h.key_press(Key::Enter);
    h.run_steps(2);
    let rects = object_rects(&h);
    assert_eq!(rects.len(), 2);
    assert!(!rects[1].expand(4.0).intersects(&rects[0]));
    assert_eq!(
        h.state().view.board_tool,
        BoardTool::Shape(ShapeKind::Ellipse)
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn touch_creates_and_moves_a_card_without_reparenting() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Sticky);
    let start = point(&h, Vec2::new(-180.0, -110.0));
    let end = point(&h, Vec2::new(0.0, 40.0));
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, start + vec2(90.0, 75.0));
    touch(&mut h, egui::TouchPhase::Move, end);
    assert!(h.state().doc.sheet().floating.is_empty());
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(3);
    let card = h.state().doc.sheet().floating[0];
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .topic(card)
            .unwrap()
            .card
            .unwrap()
            .kind,
        CardKind::Sticky
    );
    assert!(!h.state().doc.sheet().is_anchor(card));
    h.key_press(Key::Enter);
    h.run_steps(3);
    set_tool(&mut h, BoardTool::Select);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-90.0, -35.0));
    let end = start + vec2(50.0, 30.0);
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, start + vec2(25.0, 15.0));
    touch(&mut h, egui::TouchPhase::Move, end);
    assert_eq!(h.state().doc.workbook(), &before);
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().topic(card).unwrap().position,
        Some(Vec2::new(-40.0, -5.0))
    );
    assert_eq!(h.state().doc.sheet().parent(card), None);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn frame_tool_uses_persistent_empty_zone_and_localized_name() {
    let mut h = harness(board());
    h.state_mut().view.board_labels.new_frame = "Area".into();
    set_tool(&mut h, BoardTool::Frame);
    let start = point(&h, Vec2::new(-250.0, -180.0));
    let end = point(&h, Vec2::new(200.0, 160.0));
    drag(&mut h, start, end);
    finish_drag(&mut h, end);
    let frame = &h.state().doc.sheet().zones[0];
    assert_eq!(frame.name, "Area");
    assert!(frame.keep_empty && frame.roots.is_empty());
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(frame.id))
    );
    assert!(h.state_mut().doc.undo());
    assert!(h.state().doc.sheet().zones.is_empty());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn assert_drag_created(h: &Harness<'_, State>, tool: BoardTool) {
    let start = Vec2::new(-200.0, -100.0);
    let end = Vec2::new(100.0, 100.0);
    let size = end - start;
    match tool {
        BoardTool::Sticky | BoardTool::Text => {
            assert_eq!(h.state().doc.sheet().floating.len(), 1, "{tool:?}");
            let topic = h
                .state()
                .doc
                .sheet()
                .topic(h.state().doc.sheet().floating[0])
                .unwrap();
            assert_eq!(topic.position, Some((start + end) * 0.5), "{tool:?}");
            assert_eq!(topic.card.unwrap().size, size, "{tool:?}");
        }
        BoardTool::Frame => {
            assert_eq!(h.state().doc.sheet().zones.len(), 1);
            let frame = &h.state().doc.sheet().zones[0];
            assert_eq!(frame.frame.min, start);
            assert_eq!(frame.frame.size, size);
        }
        BoardTool::Shape(_) => {
            assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);
            let object = &h.state().doc.sheet().canvas.objects[0];
            assert_eq!(object.rect.min, start);
            assert_eq!(object.rect.size, size);
        }
        BoardTool::Connector => {
            assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);
            let CanvasObjectKind::Connector(connector) =
                &h.state().doc.sheet().canvas.objects[0].kind
            else {
                panic!("expected connector");
            };
            assert_eq!(connector.from, Endpoint::Point(start));
            assert_eq!(connector.to, Endpoint::Point(end));
        }
        _ => unreachable!(),
    }
}

#[test]
fn same_frame_creation_drags_are_not_lost() {
    for tool in [
        BoardTool::Sticky,
        BoardTool::Text,
        BoardTool::Shape(ShapeKind::Rectangle),
        BoardTool::Frame,
        BoardTool::Connector,
    ] {
        let mut h = harness(board());
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-200.0, -100.0));
        let end = point(&h, Vec2::new(100.0, 100.0));
        h.input_mut().events.extend([
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            egui::Event::PointerMoved(end),
            egui::Event::PointerButton {
                pos: end,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.run_steps(3);
        assert_drag_created(&h, tool);
        assert!(h.state_mut().doc.undo(), "{tool:?}");
        assert_eq!(h.state().doc.workbook(), &before, "{tool:?}");
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn release_frame_movement_after_canvas_press_is_not_lost() {
    for tool in [
        BoardTool::Sticky,
        BoardTool::Text,
        BoardTool::Shape(ShapeKind::Rectangle),
        BoardTool::Frame,
        BoardTool::Connector,
    ] {
        let mut h = harness(board());
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-200.0, -100.0));
        let end = point(&h, Vec2::new(100.0, 100.0));
        h.hover_at(start);
        h.event(egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(1);
        h.input_mut().events.extend([
            egui::Event::PointerMoved(end),
            egui::Event::PointerButton {
                pos: end,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.run_steps(3);
        assert_drag_created(&h, tool);
        assert!(h.state_mut().doc.undo(), "{tool:?}");
        assert_eq!(h.state().doc.workbook(), &before, "{tool:?}");
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn batched_creation_drag_does_not_start_on_an_overlapping_control() {
    let start = pos2(400.0, 350.0);
    let end = pos2(650.0, 500.0);
    let overlay = Rect::from_center_size(start, vec2(80.0, 80.0));
    let mut h = harness_with_overlay(board(), Some(overlay));
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    h.input_mut().events.extend([
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn batched_creation_drag_does_not_end_on_an_overlapping_control() {
    let start = pos2(400.0, 350.0);
    let end = pos2(650.0, 500.0);
    let overlay = Rect::from_center_size(end, vec2(80.0, 80.0));
    let mut h = harness_with_overlay(board(), Some(overlay));
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    h.input_mut().events.extend([
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn batched_creation_click_does_not_start_on_an_overlapping_control() {
    let start = pos2(438.0, 350.0);
    let end = pos2(442.0, 350.0);
    let overlay = Rect::from_center_size(pos2(400.0, 350.0), vec2(80.0, 80.0));
    let mut h = harness_with_overlay(board(), Some(overlay));
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    h.input_mut().events.extend([
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn batched_creation_respects_the_configured_click_distance() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    h.ctx
        .options_mut(|options| options.input_options.max_click_dist = 30.0);
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = start + vec2(15.0, 10.0);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    let objects = &h.state().doc.sheet().canvas.objects;
    assert_eq!(objects.len(), 1);
    assert_eq!(objects[0].rect.size, Vec2::new(160.0, 100.0));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn batched_creation_rejects_cancellation_and_multiple_pointers() {
    let start = pos2(400.0, 350.0);
    let end = pos2(650.0, 500.0);
    let press = egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    let release = egui::Event::PointerButton {
        pos: end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    };
    let touch = |id, phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    let cases = [
        (
            "pointer gone before release",
            vec![
                press.clone(),
                egui::Event::PointerMoved(end),
                egui::Event::PointerGone,
                release.clone(),
            ],
        ),
        (
            "touch cancellation after release",
            vec![
                press.clone(),
                touch(1, egui::TouchPhase::Start, start),
                egui::Event::PointerMoved(end),
                release.clone(),
                touch(1, egui::TouchPhase::Cancel, end),
            ],
        ),
        (
            "focus loss after release",
            vec![
                press.clone(),
                egui::Event::PointerMoved(end),
                release.clone(),
                egui::Event::WindowFocused(false),
            ],
        ),
        (
            "escape",
            vec![
                press.clone(),
                egui::Event::PointerMoved(end),
                egui::Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                release.clone(),
            ],
        ),
        (
            "second pointer button",
            vec![
                press.clone(),
                egui::Event::PointerButton {
                    pos: start,
                    button: PointerButton::Secondary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                egui::Event::PointerMoved(end),
                release.clone(),
            ],
        ),
        (
            "duplicate primary press without a touch",
            vec![
                press.clone(),
                press.clone(),
                egui::Event::PointerMoved(end),
                release.clone(),
            ],
        ),
        (
            "second touch",
            vec![
                press.clone(),
                touch(1, egui::TouchPhase::Start, start),
                touch(2, egui::TouchPhase::Start, end),
                egui::Event::PointerMoved(end),
                touch(2, egui::TouchPhase::End, end),
                release.clone(),
                egui::Event::PointerGone,
                touch(1, egui::TouchPhase::End, end),
            ],
        ),
        (
            "release outside canvas",
            vec![
                press.clone(),
                egui::Event::PointerMoved(end),
                egui::Event::PointerButton {
                    pos: pos2(-20.0, -20.0),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        ),
    ];
    for (name, events) in cases {
        let mut h = harness(board());
        set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
        let before = h.state().doc.workbook().clone();
        h.input_mut().events = events;
        h.run_steps(3);
        assert_eq!(h.state().doc.workbook(), &before, "{name}");
        assert!(!h.state_mut().doc.undo(), "{name}");
        assert!(
            h.state().errors.is_empty(),
            "{name}: {:?}",
            h.state().errors
        );
    }
}

#[test]
fn browser_touch_creation_survives_fully_batched_input() {
    for tool in [
        BoardTool::Sticky,
        BoardTool::Text,
        BoardTool::Shape(ShapeKind::Rectangle),
        BoardTool::Frame,
        BoardTool::Connector,
    ] {
        let mut h = harness(board());
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-200.0, -100.0));
        let end = point(&h, Vec2::new(100.0, 100.0));
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        h.input_mut().events.extend([
            egui::Event::PointerButton {
                pos: start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            touch(egui::TouchPhase::Start, start),
            egui::Event::PointerMoved(end),
            touch(egui::TouchPhase::Move, end),
            egui::Event::PointerButton {
                pos: end,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
            egui::Event::PointerGone,
            touch(egui::TouchPhase::End, end),
        ]);
        h.run_steps(3);
        assert_drag_created(&h, tool);
        assert!(h.state_mut().doc.undo(), "{tool:?}");
        assert_eq!(h.state().doc.workbook(), &before, "{tool:?}");
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn browser_pointer_and_touch_events_do_not_cancel_the_same_contact() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch = |phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    h.input_mut().events.push(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        touch(egui::TouchPhase::Move, end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerGone,
        touch(egui::TouchPhase::End, end),
    ]);
    h.run_steps(3);
    assert_drag_created(&h, BoardTool::Shape(ShapeKind::Rectangle));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn canceled_browser_touch_does_not_block_the_next_contact() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch = |id, phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(1, egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        touch(1, egui::TouchPhase::Move, end),
    ]);
    h.run_steps(1);
    h.input_mut()
        .events
        .push(touch(1, egui::TouchPhase::Cancel, end));
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);

    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(2, egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        touch(2, egui::TouchPhase::Move, end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerGone,
        touch(2, egui::TouchPhase::End, end),
    ]);
    h.run_steps(3);
    assert_drag_created(&h, BoardTool::Shape(ShapeKind::Rectangle));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn canceled_touch_and_next_contact_can_share_a_frame() {
    for batched_release in [false, true] {
        let mut h = harness(board());
        set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-200.0, -100.0));
        let end = point(&h, Vec2::new(100.0, 100.0));
        let touch = |id, phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.input_mut().events.extend([
            button(start, true),
            touch(1, egui::TouchPhase::Start, start),
        ]);
        h.run_steps(1);
        h.input_mut().events.extend([
            egui::Event::PointerMoved(end),
            touch(1, egui::TouchPhase::Move, end),
        ]);
        h.run_steps(1);
        h.input_mut().events.extend([
            touch(1, egui::TouchPhase::Cancel, end),
            button(start, true),
            touch(2, egui::TouchPhase::Start, start),
        ]);
        if !batched_release {
            h.run_steps(1);
            assert_eq!(h.state().doc.workbook(), &before);
        }
        h.input_mut().events.extend([
            egui::Event::PointerMoved(end),
            touch(2, egui::TouchPhase::Move, end),
            button(end, false),
            egui::Event::PointerGone,
            touch(2, egui::TouchPhase::End, end),
        ]);
        h.run_steps(3);
        assert_drag_created(&h, BoardTool::Shape(ShapeKind::Rectangle));
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn batched_touch_restart_does_not_escape_an_active_multitouch() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch = |id, phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.input_mut().events.extend([
        button(start, true),
        touch(1, egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut()
        .events
        .push(touch(2, egui::TouchPhase::Start, end));
    h.run_steps(1);
    h.input_mut().events.extend([
        touch(1, egui::TouchPhase::Cancel, start),
        button(start, true),
        touch(3, egui::TouchPhase::Start, start),
        egui::Event::PointerMoved(end),
        touch(3, egui::TouchPhase::Move, end),
        button(end, false),
        egui::Event::PointerGone,
        touch(3, egui::TouchPhase::End, end),
    ]);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.touch_navigation, Some(false));
    h.input_mut()
        .events
        .push(touch(2, egui::TouchPhase::End, end));
    h.run_steps(2);
    assert_eq!(h.state().view.touch_navigation, None);
    assert!(!h.state_mut().doc.undo());
}

#[test]
fn stray_release_after_touch_cancel_does_not_create_an_object() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch = |phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        touch(egui::TouchPhase::Cancel, end),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerGone,
    ]);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state_mut().doc.undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn touch_cancel_during_multitouch_stays_blocked_until_all_contacts_end() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch = |id, phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(id),
        phase,
        pos,
        force: None,
    };
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(1, egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    h.input_mut()
        .events
        .push(touch(2, egui::TouchPhase::Start, end));
    h.run_steps(1);
    h.input_mut()
        .events
        .push(touch(1, egui::TouchPhase::Cancel, start));
    h.run_steps(1);
    assert_eq!(h.state().view.touch_navigation, Some(false));
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch(3, egui::TouchPhase::Start, start),
        egui::Event::PointerMoved(end),
        touch(3, egui::TouchPhase::Move, end),
    ]);
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerGone,
        touch(2, egui::TouchPhase::End, end),
        touch(3, egui::TouchPhase::End, end),
    ]);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.touch_navigation, None);
    assert!(!h.state_mut().doc.undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn pending_fast_creation_rejects_camera_changes() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.state_mut().view.offset += vec2(10.0, 0.0);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("canceled"))
    );
}

#[test]
fn pending_creation_click_rejects_camera_changes() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    h.event(egui::Event::PointerMoved(start));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.state_mut().view.offset += vec2(10.0, 0.0);
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("canceled"))
    );
}

#[test]
fn pending_creation_click_rejects_a_replaced_document_at_the_same_revision() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let start = point(&h, Vec2::new(-200.0, -100.0));
    h.event(egui::Event::PointerMoved(start));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    let before = h.state().doc.workbook().clone();
    for _ in 0..2 {
        let replacement = Document::new(h.state().doc.workbook().clone());
        assert_eq!(replacement.state_id(), h.state().doc.state_id());
        h.state_mut().doc = replacement;
    }
    h.event(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("canceled"))
    );
}

#[test]
fn fast_creation_preserves_an_active_label_draft() {
    let mut sheet = board();
    let existing = shape(&mut sheet, 0.0, 0.0, "Original");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, existing));
    }
    h.run_steps(3);
    h.get_by_label("Board object label").type_text("Updated");
    h.run_steps(2);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Rectangle));
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    h.input_mut().events.push(egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(1);
    h.input_mut().events.extend([
        egui::Event::PointerMoved(end),
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 2);
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(existing)
            .unwrap()
            .label(),
        "Updated"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(existing)
            .unwrap()
            .label(),
        "Original"
    );
}

#[test]
fn browser_touch_release_commits_the_frame_before_pointer_gone() {
    let mut h = harness(board());
    set_tool(&mut h, BoardTool::Frame);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-200.0, -100.0));
    let end = point(&h, Vec2::new(100.0, 100.0));
    let touch_event = |phase, pos| egui::Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    h.input_mut().events.extend([
        egui::Event::PointerMoved(start),
        egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        touch_event(egui::TouchPhase::Start, start),
    ]);
    h.run_steps(1);
    let intermediate = start + (end - start) * 0.75;
    h.input_mut().events.extend([
        egui::Event::PointerMoved(intermediate),
        touch_event(egui::TouchPhase::Move, intermediate),
    ]);
    h.run_steps(2);
    h.input_mut().events.extend([
        egui::Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::PointerGone,
        touch_event(egui::TouchPhase::End, end),
    ]);
    h.run_steps(3);
    assert_drag_created(&h, BoardTool::Frame);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn scene_selection_multiselect_lock_z_order_and_undo() {
    let mut sheet = board();
    let bottom = shape(&mut sheet, -100.0, 0.0, "Bottom");
    let top = shape(&mut sheet, -100.0, 0.0, "Top");
    let other = shape(&mut sheet, 130.0, 0.0, "Other");
    let mut h = harness(sheet);
    let overlap = point(&h, Vec2::new(-100.0, 0.0));
    click(&mut h, overlap, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![top]);

    {
        let state = h.state_mut();
        apply_board_action(
            &mut state.doc,
            &mut state.view,
            BoardAction::ZOrder(ZOrder::Back),
        )
        .unwrap();
    }
    h.run_steps(2);
    click(&mut h, overlap, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![bottom]);

    h.state_mut().view.board_selection = vec![bottom, other];
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(true)).unwrap();
    }
    let locked = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(
            !apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::Move(Vec2::new(20.0, 0.0))
            )
            .unwrap()
        );
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Delete).unwrap());
    }
    assert_eq!(h.state().doc.workbook(), &locked);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn hierarchy_keyboard_delete_surfaces_document_policy_rejection_without_partial_edits() {
    use thinoda_core::document::{DocumentEditContext, DocumentEditValidator};
    #[derive(Debug)]
    struct KeepObjects;
    impl DocumentEditValidator for KeepObjects {
        fn validate(&self, context: DocumentEditContext<'_>) -> thinoda_core::EditResult<()> {
            let DocumentEditContext::Sheet { before, after, .. } = context else {
                return Err(thinoda_core::EditError::Invalid(
                    "Workbook edit refused".into(),
                ));
            };
            if after.canvas.objects.len() < before.canvas.objects.len() {
                Err(thinoda_core::EditError::Invalid(
                    "Bound objects must be retained".into(),
                ))
            } else {
                Ok(())
            }
        }
    }
    let (sheet, [_, _, _, first, _, _, _]) = containment_board();
    let mut h = harness(sheet);
    h.state_mut()
        .doc
        .set_edit_validator(Some(std::sync::Arc::new(KeepObjects)));
    h.get_by_label("Rectangle: First").focus();
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![first]);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert_eq!(h.state().errors.len(), 1);
    assert!(
        h.state().errors[0]
            .to_string()
            .contains("Bound objects must be retained")
    );
}

#[test]
fn hierarchy_keyboard_navigation_selects_reveals_and_focuses_without_editing_history() {
    let (mut sheet, [pool, lane, sublane, first, second, outside, empty]) = containment_board();
    sheet.canvas.object_mut(pool).unwrap().locked = true;
    let mut h = harness(sheet);
    h.state_mut()
        .doc
        .edit_sheet("Future edit", |sheet| {
            sheet.canvas.objects[0].alt_text = "Future".into();
            Ok(())
        })
        .unwrap();
    assert!(h.state_mut().doc.undo());
    h.run_steps(2);
    h.get_by_label("Container: Pool, Locked").focus();
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    let state_id = h.state().doc.state_id();
    let siblings = Modifiers::ALT.plus(Modifiers::SHIFT);
    for (modifiers, key, expected, label) in [
        (
            Modifiers::ALT,
            Key::PageUp,
            pool,
            "Container: Pool, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageDown,
            lane,
            "Container: Lane, Selected, Locked",
        ),
        (
            siblings,
            Key::PageUp,
            lane,
            "Container: Lane, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageDown,
            sublane,
            "Container: Sublane, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageDown,
            first,
            "Rectangle: First, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageDown,
            first,
            "Rectangle: First, Selected, Locked",
        ),
        (
            siblings,
            Key::PageUp,
            first,
            "Rectangle: First, Selected, Locked",
        ),
        (
            siblings,
            Key::PageDown,
            second,
            "Rectangle: Second, Selected, Locked",
        ),
        (
            siblings,
            Key::PageDown,
            second,
            "Rectangle: Second, Selected, Locked",
        ),
        (
            siblings,
            Key::PageUp,
            first,
            "Rectangle: First, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageUp,
            sublane,
            "Container: Sublane, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageUp,
            lane,
            "Container: Lane, Selected, Locked",
        ),
        (
            Modifiers::ALT,
            Key::PageUp,
            pool,
            "Container: Pool, Selected, Locked",
        ),
        (
            siblings,
            Key::PageDown,
            outside,
            "Rectangle: Outside, Selected",
        ),
        (siblings, Key::PageDown, empty, "Container: Empty, Selected"),
        (
            Modifiers::ALT,
            Key::PageDown,
            empty,
            "Container: Empty, Selected",
        ),
        (siblings, Key::PageDown, empty, "Container: Empty, Selected"),
    ] {
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
        assert_eq!(h.state().view.board_selection, vec![expected], "{label}");
        let node = h.get_by_label(label);
        assert!(node.is_focused(), "{label}");
        assert!(
            node.rect().intersects(h.state().view.canvas_rect),
            "{label}"
        );
        assert_eq!(h.state().doc.workbook(), &before);
        assert_eq!(h.state().doc.state_id(), state_id);
        assert!(!h.state().doc.is_dirty());
        assert!(!h.state().doc.can_undo());
        assert!(h.state().doc.can_redo());
    }
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.sheet().canvas.objects[0].alt_text, "Future");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn stored_collapse_hides_accessible_descendants_and_keeps_navigation_on_visible_frames() {
    let (mut sheet, [pool, lane, _, first, _, _, _]) = containment_board();
    let frame = sheet.canvas.object(pool).unwrap().rect;
    sheet
        .set_canvas_container_collapsed(
            pool,
            Some(thinoda_core::Rect::from_min_size(
                frame.min,
                Vec2::new(frame.size.x, 30.0),
            )),
        )
        .unwrap();
    let mut h = harness(sheet);
    h.run_steps(2);
    assert!(h.query_by_label("Container: Lane").is_none());
    assert!(h.query_by_label("Rectangle: First").is_none());
    let layout =
        thinoda_core::layout_sheet(h.state().doc.sheet(), &thinoda_core::ApproxMeasure, false);
    let scene = build_scene(h.state().doc.sheet(), &layout);
    assert!(scene.item(SceneId::Object(pool)).is_some());
    assert!(scene.item(SceneId::Object(lane)).is_none());
    assert!(scene.item(SceneId::Object(first)).is_none());
    h.get_by_label("Container: Pool").focus();
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::PageDown);
    h.run_steps(3);
    assert_eq!(h.state().view.board_selection, vec![pool]);
    assert!(h.get_by_label("Container: Pool, Selected").is_focused());
    assert!(
        h.get_by_label("Container: Pool, Selected")
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Collapsed")
    );
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn empty_container_controls_only_offer_supported_transforms() {
    let (mut sheet, [_, _, _, _, _, _, empty]) = containment_board();
    let mut h = harness(sheet.clone());
    h.state_mut().view.select_board_object(empty);
    h.run_steps(3);
    assert!(h.query_by_label("Resize board item").is_some());
    assert!(h.query_by_label("Rotate board item").is_none());
    let original = sheet.canvas.object(empty).unwrap().rect;
    sheet
        .set_canvas_container_collapsed(
            empty,
            Some(thinoda_core::Rect::from_min_size(
                original.min,
                Vec2::new(100.0, 30.0),
            )),
        )
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(empty);
    h.run_steps(3);
    assert!(h.query_by_label("Resize board item").is_none());
    assert!(h.query_by_label("Rotate board item").is_none());
}

fn containment_board() -> (Sheet, [CanvasObjectId; 7]) {
    let mut sheet = board();
    let pool = shape(&mut sheet, -200.0, 0.0, "Pool");
    let lane = shape(&mut sheet, -100.0, 0.0, "Lane");
    let sublane = shape(&mut sheet, 0.0, 0.0, "Sublane");
    let first = shape(&mut sheet, 200.0, 0.0, "First");
    let second = shape(&mut sheet, -3500.0, 0.0, "Second");
    let outside = shape(&mut sheet, 400.0, 0.0, "Outside");
    let empty = shape(&mut sheet, 600.0, 0.0, "Empty");
    for container in [pool, lane, sublane, empty] {
        sheet.set_canvas_container(container, true).unwrap();
    }
    sheet.reparent_canvas_objects(&[lane], Some(pool)).unwrap();
    sheet
        .reparent_canvas_objects(&[sublane], Some(lane))
        .unwrap();
    sheet
        .reparent_canvas_objects(&[first, second], Some(sublane))
        .unwrap();
    (sheet, [pool, lane, sublane, first, second, outside, empty])
}

#[test]
fn hierarchy_accessibility_describes_containment_and_inherited_locks_with_localized_labels() {
    let (mut sheet, [pool, _, _, first, second, _, _]) = containment_board();
    sheet.canvas.object_mut(pool).unwrap().locked = true;
    let mut h = harness(sheet);
    let labels = &mut h.state_mut().view.board_labels;
    labels.container = "Box".into();
    labels.parent_container = "Within".into();
    labels.contained_objects = "Members".into();
    labels.containment_hint = "Navigation help".into();
    h.run_steps(2);
    let sublane = h.get_by_label("Box: Sublane, Locked");
    let description = sublane.accesskit_node().description().unwrap();
    assert!(description.contains("Within: Lane"));
    assert!(description.contains("Members: 2"));
    assert_eq!(
        h.get_by_label("Box: Empty").accesskit_node().description(),
        Some("Expanded. Members: 0".into())
    );
    h.get_by_label("Rectangle: First, Locked").focus();
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![first]);
    let selected = h.get_by_label("Rectangle: First, Selected, Locked");
    let description = selected.accesskit_node().description().unwrap();
    assert!(description.contains("Within: Sublane"));
    assert!(description.contains("Navigation help"));
    assert!(h.query_by_label("Resize board item").is_none());
    h.state_mut().view.board_selection = vec![first, second];
    h.run_steps(2);
    assert!(
        !h.get_by_label("Rectangle: First, Selected, Locked")
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Navigation help")
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn flat_boards_do_not_activate_containment_shortcuts() {
    let mut sheet = board();
    let first = shape(&mut sheet, 0.0, 0.0, "First");
    shape(&mut sheet, 200.0, 0.0, "Second");
    let mut h = harness(sheet);
    h.get_by_label("Rectangle: First").focus();
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    for modifiers in [Modifiers::ALT, Modifiers::ALT.plus(Modifiers::SHIFT)] {
        for key in [Key::PageUp, Key::PageDown] {
            h.key_press_modifiers(modifiers, key);
            h.run_steps(2);
            assert_eq!(h.state().view.board_selection, vec![first]);
            assert!(h.get_by_label("Rectangle: First, Selected").is_focused());
            assert_eq!(h.state().doc.workbook(), &before);
        }
    }
    assert!(!h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn hierarchy_navigation_does_not_steal_controls_text_editing_or_multi_selection() {
    let (sheet, [_, _, _, first, second, _, _]) = containment_board();
    let mut h = harness(sheet);
    h.get_by_label("Rectangle: First").focus();
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    h.get_by_label("Resize board item").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT, Key::PageUp);
    h.run_steps(2);
    assert!(h.get_by_label("Resize board item").is_focused());
    assert_eq!(h.state().view.board_selection, vec![first]);

    h.get_by_label("Rectangle: First, Selected").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT.plus(Modifiers::COMMAND), Key::PageUp);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![first]);
    h.state_mut().view.board_selection = vec![first, second];
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT, Key::PageUp);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![first, second]);

    h.state_mut().view.board_selection = vec![first];
    h.run_steps(2);
    h.key_press(Key::F2);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_board_object(), Some(first));
    h.key_press_modifiers(Modifiers::ALT, Key::PageUp);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_board_object(), Some(first));
    assert_eq!(h.state().view.board_selection, vec![first]);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn hierarchy_paint_action_updates_hit_order_inside_a_container_and_undoes_once() {
    let mut sheet = board();
    let pool = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(700.0, 300.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(pool, true).unwrap();
    let bottom = shape(&mut sheet, -100.0, 0.0, "Bottom");
    let top = shape(&mut sheet, -100.0, 0.0, "Top");
    sheet
        .reparent_canvas_objects(&[bottom, top], Some(pool))
        .unwrap();
    let mut h = harness(sheet);
    let overlap = point(&h, Vec2::new(-100.0, 0.0));
    click(&mut h, overlap, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![top]);
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        apply_board_action(
            &mut state.doc,
            &mut state.view,
            BoardAction::ZOrder(ZOrder::Back),
        )
        .unwrap();
    }
    h.run_steps(2);
    click(&mut h, overlap, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![bottom]);
    assert_eq!(h.state().doc.sheet().canvas.scene.parents[&top], pool);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn fixed_connector_attachment_shift_drag_uses_release_modifiers_and_undo() {
    let mut sheet = board();
    let target = shape(&mut sheet, 300.0, 120.0, "Target");
    sheet.rotate_canvas_object(target, 90.0).unwrap();
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Point(Vec2::new(0.0, 0.0)),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let original = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Connector To").rect().center();
    let target_point =
        thinoda_core::board::rotate_around(Vec2::new(270.0, 100.0), Vec2::new(300.0, 120.0), 90.0);
    let destination = point(&h, target_point);
    drag(&mut h, handle, destination);
    assert_eq!(h.state().doc.workbook(), &original);
    finish_alt_drag(&mut h, destination, Modifiers::SHIFT);
    let current = connector(&h, edge);
    assert_eq!(current.to, Endpoint::Object(target));
    let port = current.to_port.unwrap();
    assert!((port.position.x - 0.25).abs() < 0.001, "{port:?}");
    assert!((port.position.y - 0.25).abs() < 0.001, "{port:?}");
    assert!(!port.perimeter);
    assert!(
        h.get_by_label("Connector To, Fixed attachment")
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Shift-drag")
    );
    assert!(
        h.get_by_label("Connector To, Fixed attachment")
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Alt+Shift")
    );
    let fixed = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &original);
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &fixed);
    h.run_steps(3);
    let handle = h
        .get_by_label("Connector To, Fixed attachment")
        .rect()
        .center();
    let destination = point(&h, Vec2::new(300.0, 120.0));
    drag(&mut h, handle, destination);
    finish_drag(&mut h, destination);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    assert_eq!(connector(&h, edge).to_port, None);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &fixed);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn fixed_connector_attachment_keyboard_controls_are_discoverable_and_undoable() {
    let mut sheet = board();
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Object(target),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let original = h.state().doc.workbook().clone();
    h.get_by_label("Connector To").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    let port = connector(&h, edge).to_port.unwrap();
    assert!(!port.perimeter);
    let fixed = h.state().doc.workbook().clone();
    let fixed_handle = h.get_by_label("Connector To, Fixed attachment");
    assert!(fixed_handle.is_focused());
    assert!(
        fixed_handle
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Press Enter")
    );
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    let moved = connector(&h, edge).to_port.unwrap();
    assert!((moved.position.y - port.position.y - 1.0 / 80.0).abs() < 0.001);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &fixed);
    assert!(h.state_mut().doc.redo());
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, None);
    assert!(h.state_mut().doc.undo());
    assert_eq!(connector(&h, edge).to_port, Some(moved));
    h.run_steps(3);
    h.get_by_label("Connector To, Fixed attachment").focus();
    h.run_steps(2);
    let original_connector = h.state().doc.sheet().canvas.object(edge).unwrap().clone();
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.object(edge),
        Some(&original_connector)
    );
    assert_ne!(h.state().view.board_selection[0], edge);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    assert_ne!(h.state().doc.workbook(), &original);
}

#[test]
fn fixed_connector_attachment_keyboard_nudges_projected_ports_at_the_visible_point() {
    let mut sheet = board();
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    let mut initial_connector = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-200.0, 0.0)),
        Endpoint::Object(target),
    );
    initial_connector.to_port = Some(ConnectorPort {
        position: Vec2::new(0.5, 0.5),
        offset: Vec2::ZERO,
        perimeter: true,
    });
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(initial_connector))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let endpoint = |h: &Harness<'static, State>| {
        let sheet = h.state().doc.sheet();
        let layout = thinoda_core::layout_sheet(sheet, &thinoda_core::ApproxMeasure, false);
        *thinoda_core::scene::connector_path(sheet, &layout, connector(h, edge))
            .last()
            .unwrap()
    };
    let original = endpoint(&h);
    h.get_by_label("Connector To, Fixed attachment").focus();
    h.run_steps(2);
    h.key_press(Key::ArrowLeft);
    h.run_steps(3);
    assert!((endpoint(&h) - (original + Vec2::new(-1.0, 0.0))).length() < 0.01);
    assert!(!connector(&h, edge).to_port.unwrap().perimeter);
    let moved = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &moved);
    assert!((endpoint(&h) - (original + Vec2::new(-1.0, 0.0))).length() < 0.01);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn fixed_connector_attachment_toggles_with_accessibility_click() {
    let mut sheet = board();
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Object(target),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    h.get_by_label("Connector To").click_accesskit();
    h.run_steps(3);
    assert!(connector(&h, edge).to_port.is_some());
    assert!(
        h.get_by_label("Connector To, Fixed attachment")
            .is_focused()
    );
    h.get_by_label("Connector To, Fixed attachment")
        .click_accesskit();
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn default_port(x: f32, y: f32) -> Option<ConnectorPort> {
    Some(ConnectorPort {
        position: Vec2::new(x, y),
        offset: Vec2::ZERO,
        perimeter: true,
    })
}

#[test]
fn connection_point_drag_from_hovered_shapes_creates_fixed_undoable_edges() {
    for tool in [
        BoardTool::Select,
        BoardTool::Shape(ShapeKind::RoundedRectangle),
    ] {
        let mut sheet = board();
        let source = shape(&mut sheet, -250.0, 0.0, "Source");
        let target = sheet
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Ellipse,
                thinoda_core::Rect::from_center_size(
                    Vec2::new(200.0, 100.0),
                    Vec2::new(120.0, 80.0),
                ),
            ))
            .unwrap();
        let mut h = harness(sheet);
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-190.0, 0.0));
        let end = point(&h, Vec2::new(140.0, 100.0));
        h.hover_at(point(&h, Vec2::new(-250.0, 0.0)));
        h.run_steps(3);
        let cross = point(&h, Vec2::new(-190.0, 0.0));
        assert!(h.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::LineSegment { points, .. }
                if points[0].distance(cross - vec2(2.5, 0.0)) < 0.1
                && points[1].distance(cross + vec2(2.5, 0.0)) < 0.1)
        }));
        h.hover_at(cross);
        h.run_steps(3);
        assert_eq!(
            h.output().platform_output.cursor_icon,
            egui::CursorIcon::Crosshair
        );
        assert!(h.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                if points[0].distance(cross - vec2(4.0, 0.0)) < 0.1
                && points[1].distance(cross + vec2(4.0, 0.0)) < 0.1
                && stroke.width >= 4.0)
        }));
        drag(&mut h, start, end);
        assert_eq!(h.state().doc.workbook(), &before);
        finish_drag(&mut h, end);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected one connector for {tool:?}");
        };
        let connector = connector(&h, edge);
        assert_eq!(connector.from, Endpoint::Object(source));
        assert_eq!(connector.to, Endpoint::Object(target));
        assert_eq!(connector.from_port, default_port(1.0, 0.5));
        assert_eq!(connector.to_port, default_port(0.0, 0.5));
        let after = h.state().doc.workbook().clone();
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state_mut().doc.redo());
        assert_eq!(h.state().doc.workbook(), &after);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn double_ellipse_crosses_create_fixed_connections_and_undo() {
    for tool in [BoardTool::Select, BoardTool::Connector] {
        let mut sheet = board();
        let source_rect =
            thinoda_core::Rect::from_center_size(Vec2::new(-200.0, -80.0), Vec2::new(120.0, 80.0));
        let target_rect =
            thinoda_core::Rect::from_center_size(Vec2::new(200.0, 100.0), Vec2::new(160.0, 100.0));
        let mut source = CanvasObject::shape(ShapeKind::DoubleEllipse, source_rect);
        source.rotation = 37.0;
        source.double_ellipse_margin = Some(8.5);
        let source = sheet.add_canvas_object(source).unwrap();
        let target = sheet
            .add_canvas_object(CanvasObject::shape(ShapeKind::DoubleEllipse, target_rect))
            .unwrap();
        let from_port = default_port(1.0, 1.0).unwrap();
        let to_port = default_port(0.0, 0.0).unwrap();
        let position = |rect, rotation, port| {
            thinoda_core::scene::fixed_connector_port_position(
                rect,
                rotation,
                Some((ShapeKind::DoubleEllipse, None)),
                port,
            )
        };
        let mut h = harness(sheet);
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, position(source_rect, 37.0, from_port));
        let end = point(&h, position(target_rect, 0.0, to_port));
        h.hover_at(start);
        h.run_steps(3);
        assert_eq!(
            h.output().platform_output.cursor_icon,
            egui::CursorIcon::Crosshair,
            "{tool:?}"
        );
        drag(&mut h, start, end);
        finish_drag(&mut h, end);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected one connector for {tool:?}");
        };
        let connector = connector(&h, edge);
        assert_eq!(connector.from, Endpoint::Object(source));
        assert_eq!(connector.to, Endpoint::Object(target));
        assert_eq!(connector.from_port, Some(from_port));
        assert_eq!(connector.to_port, Some(to_port));
        let after = h.state().doc.workbook().clone();
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state_mut().doc.redo());
        assert_eq!(h.state().doc.workbook(), &after);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connection_points_on_rectangular_map_topics_create_fixed_edges() {
    for central in [true, false] {
        for tool in [BoardTool::Select, BoardTool::Connector] {
            let mut sheet = if central {
                Sheet::new("Map", "Central")
            } else {
                board()
            };
            let topic = if central {
                sheet.root
            } else {
                sheet.add_floating("Floating", Vec2::new(-200.0, 0.0))
            };
            sheet.topic_mut(topic).unwrap().style.shape = Some(thinoda_core::TopicShape::Rect);
            let target = shape(&mut sheet, 300.0, 200.0, "Target");
            let mut h = harness(sheet);
            set_tool(&mut h, tool);
            let before = h.state().doc.workbook().clone();
            let rect = h.state().view.cache.as_ref().unwrap().layout.topics[&topic].rect;
            let start = point(&h, Vec2::new(rect.max().x, rect.center().y));
            let end = point(&h, Vec2::new(240.0, 200.0));
            drag(&mut h, start, end);
            finish_drag(&mut h, end);
            let [edge] = connectors(h.state().doc.sheet())[..] else {
                panic!("expected a connector for {tool:?}, central: {central}");
            };
            let connector = connector(&h, edge);
            assert_eq!(connector.from, Endpoint::Topic(topic));
            assert_eq!(connector.from_port, default_port(1.0, 0.5));
            assert_eq!(connector.to, Endpoint::Object(target));
            assert_eq!(connector.to_port, default_port(0.0, 0.5));
            assert!(h.state_mut().doc.undo());
            assert_eq!(h.state().doc.workbook(), &before);
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        }
    }
}

#[test]
fn connection_tool_supports_fixed_and_floating_click_click_attachments() {
    let mut sheet = board();
    let source = shape(&mut sheet, -250.0, 0.0, "Source");
    let target = shape(&mut sheet, 200.0, 100.0, "Target");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Connector);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-190.0, 0.0));
    let target_cross = point(&h, Vec2::new(140.0, 100.0));
    click(&mut h, start, Modifiers::NONE);
    click(&mut h, target_cross, Modifiers::NONE);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected one connector");
    };
    let edge_connector = connector(&h, edge);
    assert_eq!(
        (edge_connector.from, edge_connector.to),
        (Endpoint::Object(source), Endpoint::Object(target))
    );
    assert_eq!(edge_connector.from_port, default_port(1.0, 0.5));
    assert_eq!(edge_connector.to_port, default_port(0.0, 0.5));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(30);
    click(&mut h, start, Modifiers::NONE);
    let target_body = point(&h, Vec2::new(200.0, 100.0));
    click(&mut h, target_body, Modifiers::NONE);
    let edge = connectors(h.state().doc.sheet())[0];
    let edge_connector = connector(&h, edge);
    assert_eq!(edge_connector.from_port, default_port(1.0, 0.5));
    assert_eq!(edge_connector.to, Endpoint::Object(target));
    assert_eq!(edge_connector.to_port, None);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connection_tool_drag_snaps_rotated_points_at_multiple_zooms() {
    for zoom in [0.5, 2.0] {
        let mut sheet = board();
        let source = shape(&mut sheet, -140.0, 0.0, "Source");
        sheet.rotate_canvas_object(source, 90.0).unwrap();
        let target = shape(&mut sheet, 140.0, 0.0, "Target");
        let mut h = harness(sheet);
        h.state_mut().view.set_zoom(zoom);
        set_tool(&mut h, BoardTool::Connector);
        let start = point(&h, Vec2::new(-140.0, 60.0)) + vec2(2.0, 0.0);
        let end = point(&h, Vec2::new(80.0, 0.0)) + vec2(2.0, 0.0);
        drag(&mut h, start, end);
        finish_drag(&mut h, end);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected a connector at zoom {zoom}");
        };
        let connector = connector(&h, edge);
        assert_eq!(
            (connector.from, connector.to),
            (Endpoint::Object(source), Endpoint::Object(target))
        );
        assert_eq!(connector.from_port, default_port(1.0, 0.5));
        assert_eq!(connector.to_port, default_port(0.0, 0.5));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connection_point_gestures_cancel_cleanly_and_allow_existing_self_connections() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let from = point(&h, Vec2::new(60.0, 0.0));
    let to = point(&h, Vec2::new(0.0, -40.0));
    drag(&mut h, from, to);
    h.key_press(Key::Escape);
    h.run_steps(1);
    finish_drag(&mut h, to);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());

    h.run_steps(30);
    touch(&mut h, egui::TouchPhase::Start, from);
    touch(&mut h, egui::TouchPhase::Move, to);
    touch(&mut h, egui::TouchPhase::Cancel, to);
    touch(&mut h, egui::TouchPhase::End, to);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());

    h.run_steps(30);
    drag(&mut h, from, to);
    finish_drag(&mut h, to);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected one self-connection");
    };
    let connector = connector(&h, edge);
    assert_eq!(connector.from, Endpoint::Object(source));
    assert_eq!(connector.to, Endpoint::Object(source));
    assert_eq!(connector.from_port, default_port(1.0, 0.5));
    assert_eq!(connector.to_port, default_port(0.5, 0.0));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connection_point_drags_do_not_start_or_end_under_an_overlay() {
    let mut sheet = board();
    shape(&mut sheet, -200.0, 0.0, "Source");
    shape(&mut sheet, 200.0, 0.0, "Target");
    let probe = harness(sheet.clone());
    let source = point(&probe, Vec2::new(-140.0, 0.0));
    let target = point(&probe, Vec2::new(140.0, 0.0));
    for (tool, covered) in [
        (BoardTool::Select, source),
        (BoardTool::Select, target),
        (BoardTool::Connector, target),
    ] {
        let overlay = Rect::from_center_size(covered, vec2(80.0, 80.0));
        let mut h = harness_with_overlay(sheet.clone(), Some(overlay));
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-140.0, 0.0));
        let end = point(&h, Vec2::new(140.0, 0.0));
        assert!(overlay.contains(if covered == source { start } else { end }));
        drag(&mut h, start, end);
        finish_drag(&mut h, end);
        assert_eq!(h.state().doc.workbook(), &before, "{tool:?}, {covered:?}");
        assert!(!h.state().doc.can_undo());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn endpoint_drag_does_not_reconnect_under_an_overlay() {
    let mut sheet = board();
    shape(&mut sheet, 200.0, 0.0, "Target");
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Point(Vec2::ZERO),
        )))
        .unwrap();
    let probe = harness(sheet.clone());
    let target = point(&probe, Vec2::new(140.0, 0.0));
    let overlay = Rect::from_center_size(target, vec2(80.0, 80.0));
    let mut h = harness_with_overlay(sheet, Some(overlay));
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Connector To").rect().center();
    let target = point(&h, Vec2::new(140.0, 0.0));
    drag(&mut h, handle, target);
    finish_drag(&mut h, target);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn quick_arrow_and_outline_drags_do_not_connect_under_an_overlay() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Source");
    shape(&mut sheet, 300.0, 250.0, "Target");
    let probe = harness(sheet.clone());
    let target = point(&probe, Vec2::new(240.0, 250.0));
    let overlay = Rect::from_center_size(target, vec2(80.0, 80.0));
    for quick_arrow in [true, false] {
        let mut h = harness_with_overlay(sheet.clone(), Some(overlay));
        if quick_arrow {
            select_shape_at(&mut h, Vec2::ZERO);
        }
        let before = h.state().doc.workbook().clone();
        let start = if quick_arrow {
            arrow_center(&h, "Add connected shape to the right")
        } else {
            point(&h, Vec2::new(67.0, 0.0))
        };
        let target = point(&h, Vec2::new(240.0, 250.0));
        drag(&mut h, start, target);
        finish_drag(&mut h, target);
        assert_eq!(
            h.state().doc.workbook(),
            &before,
            "quick arrow: {quick_arrow}"
        );
        assert!(!h.state().doc.can_undo());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn selected_resize_control_takes_priority_over_a_connection_point() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let original = h.state().doc.sheet().canvas.object(source).unwrap().rect;
    let corner = h.get_by_label("Resize board item").rect().center();
    h.hover_at(corner);
    h.run_steps(2);
    assert!(!h.state().view.board_input.connection_hot);
    let end = corner + vec2(40.0, 20.0);
    drag(&mut h, corner, end);
    finish_drag(&mut h, end);
    assert!(connectors(h.state().doc.sheet()).is_empty());
    assert_ne!(
        h.state().doc.sheet().canvas.object(source).unwrap().rect,
        original
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn alt_drag_from_a_connection_point_preserves_shape_duplication() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let cross = point(&h, Vec2::new(60.0, 0.0));
    let end = cross + vec2(150.0, 80.0);
    begin_alt_drag(&mut h, cross, end);
    finish_alt_drag(&mut h, end, Modifiers::ALT);
    assert!(connectors(h.state().doc.sheet()).is_empty());
    let [copy] = h.state().view.board_selection[..] else {
        panic!("expected a selected duplicate");
    };
    assert_ne!(copy, source);
    assert!(h.state().doc.sheet().canvas.object(copy).is_some());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connection_points_reconnect_existing_endpoints_and_support_keyboard_cycles() {
    let mut sheet = board();
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Point(Vec2::ZERO),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Connector To").rect().center();
    let cross = point(&h, Vec2::new(140.0, 0.0));
    drag(&mut h, handle, cross);
    finish_drag(&mut h, cross);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    let fixed = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &fixed);
    h.run_steps(3);
    let handle = h.get_by_label("Connector To, Fixed attachment");
    assert!(
        handle
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Home/End")
    );
    handle.focus();
    h.run_steps(2);
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.25));
    h.key_press(Key::Home);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, None);
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn hierarchy_endpoint_drag_reconciles_cross_container_dependents_and_undoes_once() {
    let mut sheet = board();
    let pool = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            thinoda_core::Rect::from_center_size(Vec2::new(-200.0, 0.0), Vec2::new(480.0, 300.0)),
        ))
        .unwrap();
    let destination_pool = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            thinoda_core::Rect::from_center_size(Vec2::new(200.0, 0.0), Vec2::new(240.0, 180.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(pool, true).unwrap();
    sheet.set_canvas_container(destination_pool, true).unwrap();
    let source = shape(&mut sheet, -200.0, 0.0, "Source");
    let original_target = shape(&mut sheet, -40.0, 0.0, "Original");
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    sheet
        .reparent_canvas_objects(&[source, original_target], Some(pool))
        .unwrap();
    sheet
        .reparent_canvas_objects(&[target], Some(destination_pool))
        .unwrap();
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Object(source),
            Endpoint::Object(original_target),
        )))
        .unwrap();
    let dependent = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Object(edge),
            Endpoint::Object(source),
        )))
        .unwrap();
    assert_eq!(sheet.canvas.scene.parents[&edge], pool);
    assert_eq!(sheet.canvas.scene.parents[&dependent], pool);
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Connector To").rect().center();
    let cross = point(&h, Vec2::new(140.0, 0.0));
    drag(&mut h, handle, cross);
    finish_drag(&mut h, cross);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    assert!(
        !h.state()
            .doc
            .sheet()
            .canvas
            .scene
            .parents
            .contains_key(&edge)
    );
    assert!(
        !h.state()
            .doc
            .sheet()
            .canvas
            .scene
            .parents
            .contains_key(&dependent)
    );
    let after = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state_mut().doc.redo());
    assert_eq!(h.state().doc.workbook(), &after);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_cycles_double_ellipse_connection_points() {
    let mut sheet = board();
    let target = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::DoubleEllipse,
            thinoda_core::Rect::from_center_size(Vec2::new(200.0, 0.0), Vec2::new(120.0, 80.0)),
        ))
        .unwrap();
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Object(target),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    h.get_by_label("Connector To").focus();
    h.run_steps(2);
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.0));
    assert!(h.state_mut().doc.undo());
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_connection_point_cycle_supports_stencil_shapes() {
    let mut sheet = board();
    let target = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Triangle,
            thinoda_core::Rect::from_center_size(Vec2::new(200.0, 0.0), Vec2::new(120.0, 80.0)),
        ))
        .unwrap();
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(-200.0, 0.0)),
            Endpoint::Object(target),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![edge];
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    h.get_by_label("Connector To").focus();
    h.run_steps(2);
    h.key_press(Key::End);
    h.run_steps(2);
    assert!(connector(&h, edge).to_port.is_some());
    assert!(h.state().doc.can_undo());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
}

#[test]
fn quick_arrow_and_outline_drops_can_fix_the_destination() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let target = shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let cross = point(&h, Vec2::new(240.0, 250.0));
    drag(&mut h, arrow, cross);
    finish_drag(&mut h, cross);
    let edge = connectors(h.state().doc.sheet())[0];
    assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
    assert_eq!(connector(&h, edge).from_port, None);
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.state_mut().view.board_selection.clear();
    h.run_steps(30);
    let outline = point(&h, Vec2::new(67.0, 0.0));
    drag(&mut h, outline, cross);
    finish_drag(&mut h, cross);
    let edge = connectors(h.state().doc.sheet())[0];
    assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
    assert_eq!(connector(&h, edge).from_port, None);
    assert_eq!(connector(&h, edge).to_port, default_port(0.0, 0.5));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connector_drop_modifiers_apply_to_every_creation_gesture() {
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Modifiers::NONE
    };
    for gesture in ["cross", "tool", "arrow", "outline"] {
        for (modifiers, at_cross) in [
            (Modifiers::NONE, true),
            (Modifiers::SHIFT, false),
            (Modifiers::ALT, true),
            (shift_alt, true),
        ] {
            let mut sheet = board();
            sheet.board.snap = true;
            let source = shape(&mut sheet, 0.0, 0.0, "Source");
            let target = shape(&mut sheet, 300.0, 250.0, "Target");
            let mut h = harness(sheet);
            if gesture == "tool" {
                set_tool(&mut h, BoardTool::Connector);
            } else if gesture == "arrow" {
                select_shape_at(&mut h, Vec2::ZERO);
            }
            let before = h.state().doc.workbook().clone();
            let start = match gesture {
                "cross" | "tool" => point(&h, Vec2::new(60.0, 0.0)),
                "arrow" => arrow_center(&h, "Add connected shape to the right"),
                "outline" => point(&h, Vec2::new(67.0, 0.0)),
                _ => unreachable!(),
            };
            let target_point = if at_cross {
                Vec2::new(241.25, 251.5)
            } else {
                Vec2::new(307.0, 257.0)
            };
            let end = point(&h, target_point);
            drag(&mut h, start, end);
            h.event(egui::Event::ModifiersChanged(modifiers));
            h.run_steps(1);
            if modifiers.alt {
                assert!(
                    !h.state().view.board_input.connection_hot,
                    "{gesture}, {modifiers:?}"
                );
            }
            finish_alt_drag(&mut h, end, modifiers);
            let [edge] = connectors(h.state().doc.sheet())[..] else {
                panic!("expected one connector: {gesture}, {modifiers:?}");
            };
            let connector = connector(&h, edge);
            assert_eq!(connector.from, Endpoint::Object(source));
            assert_eq!(
                connector.from_port,
                if matches!(gesture, "cross" | "tool") {
                    default_port(1.0, 0.5)
                } else {
                    None
                },
                "{gesture}, {modifiers:?}"
            );
            if modifiers.alt && !modifiers.shift {
                assert_eq!(
                    connector.to,
                    Endpoint::Point(target_point),
                    "{gesture}, {modifiers:?}"
                );
                assert_eq!(connector.to_port, None);
            } else {
                assert_eq!(connector.to, Endpoint::Object(target));
                if modifiers.alt {
                    assert_eq!(connector.to_port, None);
                } else if at_cross {
                    assert_eq!(connector.to_port, default_port(0.0, 0.5));
                } else {
                    let port = connector.to_port.unwrap();
                    assert!((port.position.x - (67.0 / 120.0)).abs() < 0.001);
                    assert!((port.position.y - (47.0 / 80.0)).abs() < 0.001);
                    assert!(!port.perimeter);
                }
            }
            let after = h.state().doc.workbook().clone();
            assert!(h.state_mut().doc.undo());
            assert_eq!(h.state().doc.workbook(), &before);
            assert!(h.state_mut().doc.redo());
            assert_eq!(h.state().doc.workbook(), &after);
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        }
    }
}

#[test]
fn connector_endpoint_alt_drop_uses_release_modifiers_and_clears_the_fixed_port() {
    for start in [true, false] {
        let mut sheet = board();
        sheet.board.snap = true;
        let original_target = shape(&mut sheet, -200.0, 0.0, "Original");
        shape(&mut sheet, 300.0, 250.0, "Target");
        let mut initial = CanvasConnector::new(
            Endpoint::Object(original_target),
            Endpoint::Point(Vec2::ZERO),
        );
        initial.from_port = default_port(1.0, 0.5);
        if !start {
            std::mem::swap(&mut initial.from, &mut initial.to);
            std::mem::swap(&mut initial.from_port, &mut initial.to_port);
        }
        let edge = sheet
            .add_canvas_object(CanvasObject::connector(initial))
            .unwrap();
        let mut h = harness(sheet);
        h.state_mut().view.board_selection = vec![edge];
        h.run_steps(3);
        let before = h.state().doc.workbook().clone();
        let handle = h
            .get_by_label(if start {
                "Connector From, Fixed attachment"
            } else {
                "Connector To, Fixed attachment"
            })
            .rect()
            .center();
        let position = Vec2::new(241.25, 251.5);
        let end = point(&h, position);
        drag(&mut h, handle, end);
        finish_alt_drag(&mut h, end, Modifiers::ALT);
        let connector = connector(&h, edge);
        let (endpoint, port) = if start {
            (connector.from, connector.from_port)
        } else {
            (connector.to, connector.to_port)
        };
        assert_eq!(endpoint, Endpoint::Point(position));
        assert_eq!(port, None);
        let after = h.state().doc.workbook().clone();
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state_mut().doc.redo());
        assert_eq!(h.state().doc.workbook(), &after);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connector_click_click_uses_modifiers_on_each_endpoint() {
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Modifiers::NONE
    };
    for (first, last) in [
        (Modifiers::NONE, Modifiers::ALT),
        (Modifiers::NONE, Modifiers::SHIFT),
        (Modifiers::NONE, shift_alt),
        (Modifiers::ALT, Modifiers::NONE),
    ] {
        let mut sheet = board();
        sheet.board.snap = true;
        let source = shape(&mut sheet, -250.0, 0.0, "Source");
        let target = shape(&mut sheet, 200.0, 100.0, "Target");
        let mut h = harness(sheet);
        set_tool(&mut h, BoardTool::Connector);
        let before = h.state().doc.workbook().clone();
        let source_point = Vec2::new(-188.75, 1.5);
        let target_point = if last == Modifiers::SHIFT {
            Vec2::new(207.0, 107.0)
        } else {
            Vec2::new(141.25, 101.5)
        };
        let start = point(&h, source_point);
        let end = point(&h, target_point);
        click(&mut h, start, first);
        click(&mut h, end, last);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected one connector: {first:?}, {last:?}");
        };
        let connector = connector(&h, edge);
        if first.alt {
            assert_eq!(connector.from, Endpoint::Point(source_point));
            assert_eq!(connector.from_port, None);
        } else {
            assert_eq!(connector.from, Endpoint::Object(source));
            assert_eq!(connector.from_port, default_port(1.0, 0.5));
        }
        if last.alt && !last.shift {
            assert_eq!(connector.to, Endpoint::Point(target_point));
            assert_eq!(connector.to_port, None);
        } else {
            assert_eq!(connector.to, Endpoint::Object(target));
            if last.alt {
                assert_eq!(connector.to_port, None);
            } else if last.shift {
                let port = connector.to_port.unwrap();
                assert!((port.position.x - (67.0 / 120.0)).abs() < 0.001);
                assert!((port.position.y - (47.0 / 80.0)).abs() < 0.001);
                assert!(!port.perimeter);
            } else {
                assert_eq!(connector.to_port, default_port(0.0, 0.5));
            }
        }
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn shift_connector_drop_fixes_points_on_central_and_floating_topics() {
    for central in [true, false] {
        let mut sheet = if central {
            Sheet::new("Map", "Central")
        } else {
            board()
        };
        let target = if central {
            sheet.root
        } else {
            sheet.add_floating("Floating", Vec2::ZERO)
        };
        sheet.topic_mut(target).unwrap().style.shape = Some(thinoda_core::TopicShape::Rect);
        let source = shape(&mut sheet, 300.0, 200.0, "Source");
        let mut h = harness(sheet);
        let before = h.state().doc.workbook().clone();
        let target_rect = h.state().view.cache.as_ref().unwrap().layout.topics[&target].rect;
        let start = point(&h, Vec2::new(240.0, 200.0));
        let end = point(&h, target_rect.center());
        drag(&mut h, start, end);
        finish_alt_drag(&mut h, end, Modifiers::SHIFT);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected a connector, central: {central}");
        };
        let connector = connector(&h, edge);
        assert_eq!(connector.from, Endpoint::Object(source));
        assert_eq!(connector.to, Endpoint::Topic(target));
        let port = connector.to_port.unwrap();
        assert!((port.position.x - 0.5).abs() < 0.001);
        assert!((port.position.y - 0.5).abs() < 0.001);
        assert!(!port.perimeter);
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn alt_shift_connector_drop_on_empty_space_remains_unsnapped() {
    let modifiers = Modifiers {
        alt: true,
        shift: true,
        ..Modifiers::NONE
    };
    let mut sheet = board();
    sheet.board.snap = true;
    shape(&mut sheet, -200.0, 0.0, "Source");
    let mut h = harness(sheet);
    let start = point(&h, Vec2::new(-140.0, 0.0));
    let position = Vec2::new(173.25, 117.5);
    let end = point(&h, position);
    drag(&mut h, start, end);
    finish_alt_drag(&mut h, end, modifiers);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected one connector");
    };
    assert_eq!(connector(&h, edge).to, Endpoint::Point(position));
    assert_eq!(connector(&h, edge).to_port, None);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connection_cross_source_is_latched_before_alt_is_pressed() {
    for tool in [BoardTool::Select, BoardTool::Connector] {
        let mut sheet = board();
        let source = shape(&mut sheet, 0.0, 0.0, "Source");
        shape(&mut sheet, 300.0, 250.0, "Target");
        let mut h = harness(sheet);
        set_tool(&mut h, tool);
        let start = point(&h, Vec2::new(60.0, 0.0));
        let end = point(&h, Vec2::new(241.25, 251.5));
        h.hover_at(start);
        h.drag_at(start);
        h.run_steps(1);
        h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
        h.hover_at(start + (end - start) * 0.5);
        h.run_steps(2);
        h.hover_at(end);
        h.run_steps(2);
        finish_alt_drag(&mut h, end, Modifiers::ALT);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected connector, not duplicate: {tool:?}");
        };
        assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
        assert_eq!(connector(&h, edge).from_port, default_port(1.0, 0.5));
        assert_eq!(
            connector(&h, edge).to,
            Endpoint::Point(Vec2::new(241.25, 251.5))
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connection_cross_alt_press_stays_a_duplicate_if_alt_is_released_before_moving() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    let cross = point(&h, Vec2::new(60.0, 0.0));
    let end = cross + vec2(150.0, 80.0);
    h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
    h.hover_at(cross);
    h.event(egui::Event::PointerButton {
        pos: cross,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::ALT,
    });
    h.run_steps(1);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.hover_at(cross + (end - cross) * 0.5);
    h.run_steps(2);
    h.hover_at(end);
    h.run_steps(2);
    finish_drag(&mut h, end);
    assert!(connectors(h.state().doc.sheet()).is_empty());
    let [copy] = h.state().view.board_selection[..] else {
        panic!("expected a selected duplicate");
    };
    assert_ne!(copy, source);
    assert!(h.state().doc.sheet().canvas.object(copy).is_some());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn alt_drag_from_projected_shape_connection_points_duplicates() {
    for kind in [
        ShapeKind::RoundedRectangle,
        ShapeKind::Ellipse,
        ShapeKind::Diamond,
    ] {
        let mut sheet = board();
        let object = CanvasObject::shape(
            kind,
            thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        let port = default_port(0.0, 0.0).unwrap();
        let cross = thinoda_core::scene::fixed_connector_port_position(
            object.rect,
            object.rotation,
            Some((kind, object.rounding)),
            port,
        );
        let source = sheet.add_canvas_object(object).unwrap();
        let mut h = harness(sheet);
        let start = point(&h, cross);
        let end = start + vec2(160.0, 120.0);
        begin_alt_drag(&mut h, start, end);
        finish_alt_drag(&mut h, end, Modifiers::ALT);
        assert!(connectors(h.state().doc.sheet()).is_empty(), "{kind:?}");
        let [copy] = h.state().view.board_selection[..] else {
            panic!("expected a selected duplicate: {kind:?}");
        };
        assert_ne!(copy, source);
        assert!(h.state().doc.sheet().canvas.object(copy).is_some());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connector_tool_uses_press_modifiers_for_the_drag_source() {
    for modifier in [Modifiers::ALT, Modifiers::SHIFT] {
        let mut sheet = board();
        sheet.board.snap = true;
        let source = shape(&mut sheet, -250.0, 0.0, "Source");
        let target = shape(&mut sheet, 200.0, 100.0, "Target");
        let mut h = harness(sheet);
        set_tool(&mut h, BoardTool::Connector);
        let source_point = if modifier.alt {
            Vec2::new(-188.75, 1.5)
        } else {
            Vec2::new(-243.0, 7.0)
        };
        let start = point(&h, source_point);
        let end = point(&h, Vec2::new(140.0, 100.0));
        h.event(egui::Event::ModifiersChanged(modifier));
        h.hover_at(start);
        h.event(egui::Event::PointerButton {
            pos: start,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: modifier,
        });
        h.run_steps(1);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.hover_at(start + (end - start) * 0.5);
        h.run_steps(2);
        h.hover_at(end);
        h.run_steps(2);
        finish_drag(&mut h, end);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected connector: {modifier:?}");
        };
        let connector = connector(&h, edge);
        if modifier.alt {
            assert_eq!(connector.from, Endpoint::Point(source_point));
            assert_eq!(connector.from_port, None);
        } else {
            assert_eq!(connector.from, Endpoint::Object(source));
            let port = connector.from_port.unwrap();
            assert!((port.position.x - (67.0 / 120.0)).abs() < 0.001);
            assert!((port.position.y - (47.0 / 80.0)).abs() < 0.001);
            assert!(!port.perimeter);
        }
        assert_eq!(connector.to, Endpoint::Object(target));
        assert_eq!(connector.to_port, default_port(0.0, 0.5));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connector_drop_follows_the_release_modifiers_after_the_last_move() {
    for (hover_modifiers, release_modifiers) in [
        (Modifiers::ALT, Modifiers::NONE),
        (Modifiers::NONE, Modifiers::ALT),
    ] {
        let mut sheet = board();
        sheet.board.snap = true;
        shape(&mut sheet, -250.0, 0.0, "Source");
        let target = shape(&mut sheet, 200.0, 100.0, "Target");
        let mut h = harness(sheet);
        let start = point(&h, Vec2::new(-190.0, 0.0));
        let end_point = Vec2::new(141.25, 101.5);
        let end = point(&h, end_point);
        drag(&mut h, start, end);
        h.event(egui::Event::ModifiersChanged(hover_modifiers));
        h.run_steps(2);
        finish_alt_drag(&mut h, end, release_modifiers);
        let [edge] = connectors(h.state().doc.sheet())[..] else {
            panic!("expected one connector");
        };
        let connector = connector(&h, edge);
        if release_modifiers.alt {
            assert_eq!(connector.to, Endpoint::Point(end_point));
            assert_eq!(connector.to_port, None);
        } else {
            assert_eq!(connector.to, Endpoint::Object(target));
            assert_eq!(connector.to_port, default_port(0.0, 0.5));
        }
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn alt_connector_drops_over_an_overlay_are_canceled() {
    let mut sheet = board();
    shape(&mut sheet, -200.0, 0.0, "Source");
    shape(&mut sheet, 200.0, 0.0, "Target");
    let probe = harness(sheet.clone());
    let target = point(&probe, Vec2::new(140.0, 0.0));
    let overlay = Rect::from_center_size(target, vec2(80.0, 80.0));
    for tool in [BoardTool::Select, BoardTool::Connector] {
        let mut h = harness_with_overlay(sheet.clone(), Some(overlay));
        set_tool(&mut h, tool);
        let before = h.state().doc.workbook().clone();
        let start = point(&h, Vec2::new(-140.0, 0.0));
        let end = point(&h, Vec2::new(140.0, 0.0));
        drag(&mut h, start, end);
        finish_alt_drag(&mut h, end, Modifiers::ALT);
        assert_eq!(h.state().doc.workbook(), &before, "{tool:?}");
        assert!(!h.state().doc.can_undo());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn connector_click_alt_over_an_overlay_does_not_finish_the_pending_edge() {
    let mut sheet = board();
    let source = shape(&mut sheet, -200.0, 0.0, "Source");
    let target = shape(&mut sheet, 200.0, 0.0, "Target");
    let probe = harness(sheet.clone());
    let covered = point(&probe, Vec2::new(140.0, 0.0));
    let overlay = Rect::from_center_size(covered, vec2(80.0, 80.0));
    let mut h = harness_with_overlay(sheet, Some(overlay));
    set_tool(&mut h, BoardTool::Connector);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-140.0, 0.0));
    let end = point(&h, Vec2::new(140.0, 0.0));
    click(&mut h, start, Modifiers::NONE);
    click(&mut h, end, Modifiers::ALT);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    let other_end = point(&h, Vec2::new(200.0, -40.0));
    click(&mut h, other_end, Modifiers::NONE);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected the pending edge to remain usable");
    };
    assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
    assert_eq!(connector(&h, edge).to, Endpoint::Object(target));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn shift_connector_drop_on_an_unsupported_target_reports_an_error() {
    let mut sheet = board();
    shape(&mut sheet, -250.0, 0.0, "Source");
    sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Point(Vec2::new(100.0, 200.0)),
            Endpoint::Point(Vec2::new(300.0, 200.0)),
        )))
        .unwrap();
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-190.0, 0.0));
    let end = point(&h, Vec2::new(200.0, 200.0));
    drag(&mut h, start, end);
    finish_alt_drag(&mut h, end, Modifiers::SHIFT);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(!h.state().doc.can_undo());
    assert_eq!(h.state().errors.len(), 1);
    assert!(
        h.state().errors[0]
            .to_string()
            .contains("fixed connector ports require a shape or topic")
    );
}

#[test]
fn command_alt_arrow_drop_only_clones_over_empty_space() {
    let command_alt = Modifiers {
        alt: true,
        ..Modifiers::COMMAND
    };
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let target = Vec2::new(241.25, 251.5);
    let end = point(&h, target);
    drag(&mut h, arrow, end);
    finish_alt_drag(&mut h, end, command_alt);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected a connector, not a clone");
    };
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 3);
    assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
    assert_eq!(connector(&h, edge).to, Endpoint::Point(target));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(30);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let empty = point(&h, Vec2::new(320.0, -260.0));
    drag(&mut h, arrow, empty);
    finish_alt_drag(&mut h, empty, command_alt);
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    assert_ne!(clone, source);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected one connected clone");
    };
    assert_eq!(connector(&h, edge).to, Endpoint::Object(clone));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn command_alt_arrow_does_not_clone_over_a_projected_cross() {
    let modifiers = Modifiers {
        alt: true,
        ..Modifiers::COMMAND
    };
    let mut sheet = board();
    let source = shape(&mut sheet, -200.0, -100.0, "Source");
    let target = CanvasObject::shape(
        ShapeKind::RoundedRectangle,
        thinoda_core::Rect::from_center_size(Vec2::new(200.0, 100.0), Vec2::new(120.0, 80.0)),
    );
    let position = thinoda_core::scene::fixed_connector_port_position(
        target.rect,
        target.rotation,
        Some((ShapeKind::RoundedRectangle, target.rounding)),
        default_port(0.0, 0.0).unwrap(),
    );
    sheet.add_canvas_object(target).unwrap();
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::new(-200.0, -100.0));
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let end = point(&h, position);
    drag(&mut h, arrow, end);
    finish_alt_drag(&mut h, end, modifiers);
    let [edge] = connectors(h.state().doc.sheet())[..] else {
        panic!("expected one free-ended connector");
    };
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 3);
    assert_eq!(connector(&h, edge).from, Endpoint::Object(source));
    assert_eq!(connector(&h, edge).to, Endpoint::Point(position));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn arrow_drop_preview_follows_modifier_and_clone_precedence() {
    fn clone_preview(h: &Harness<'_, State>, center: Vec2) -> bool {
        let expected = [
            center + Vec2::new(-60.0, -40.0),
            center + Vec2::new(60.0, -40.0),
            center + Vec2::new(60.0, 40.0),
            center + Vec2::new(-60.0, 40.0),
        ];
        h.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Path(path)
                if path.closed
                && path.points.len() == expected.len()
                && expected.iter().all(|corner| path.points.iter()
                    .any(|vertex| vertex.distance(point(h, *corner)) < 0.1)))
        })
    }

    let command_alt = Modifiers {
        alt: true,
        ..Modifiers::COMMAND
    };
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Modifiers::NONE
    };
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Source");
    shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let target = Vec2::new(241.25, 251.5);
    let end = point(&h, target);
    drag(&mut h, arrow, end);
    let highlight = Rect::from_min_max(
        point(&h, Vec2::new(240.0, 210.0)),
        point(&h, Vec2::new(360.0, 290.0)),
    )
    .expand(3.0);
    let highlighted = |h: &Harness<'_, State>| {
        h.output()
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == highlight))
    };
    assert!(highlighted(&h));

    h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
    h.run_steps(2);
    assert!(!highlighted(&h));
    h.event(egui::Event::ModifiersChanged(shift_alt));
    h.run_steps(2);
    assert!(highlighted(&h));
    h.event(egui::Event::ModifiersChanged(command_alt));
    h.run_steps(2);
    assert!(!highlighted(&h));
    assert!(!clone_preview(&h, target));

    let empty = Vec2::new(323.0, -263.0);
    let empty_screen = point(&h, empty);
    h.hover_at(empty_screen);
    h.run_steps(2);
    assert!(clone_preview(&h, empty));
    finish_alt_drag(&mut h, empty_screen, command_alt);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn connector_creation_and_endpoint_edits_are_undoable() {
    let mut sheet = board();
    let left = shape(&mut sheet, -300.0, 0.0, "Left");
    let right = shape(&mut sheet, 80.0, 0.0, "Right");
    let target = shape(&mut sheet, 300.0, 120.0, "Target");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Connector);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::new(-300.0, 0.0));
    let end = point(&h, Vec2::new(80.0, 0.0));
    drag(&mut h, start, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    let id = h.state().view.board_selection[0];
    assert_eq!(connector(&h, id).from, Endpoint::Object(left));
    assert_eq!(connector(&h, id).to, Endpoint::Object(right));
    let created = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state_mut().doc.redo());
    h.run_steps(2);
    set_tool(&mut h, BoardTool::Select);

    let handle = h.get_by_label("Connector To").rect().center();
    let destination = point(&h, Vec2::new(300.0, 120.0));
    drag(&mut h, handle, destination);
    assert_eq!(h.state().doc.workbook(), &created);
    finish_drag(&mut h, destination);
    assert_eq!(connector(&h, id).to, Endpoint::Object(target));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &created);
    h.run_steps(2);

    h.get_by_label("Connector, From: Left, To: Right, Selected")
        .focus();
    h.run_steps(2);
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Connector From").is_focused());
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Connector To").is_focused());
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    assert!(matches!(connector(&h, id).to, Endpoint::Point(_)));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &created);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn waypoint_harness(route: ConnectorRoute) -> (Harness<'static, State>, CanvasObjectId) {
    let mut sheet = board();
    sheet.board.snap = false;
    let mut edge = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-240.0, -80.0)),
        Endpoint::Point(Vec2::new(240.0, 80.0)),
    );
    edge.route = route;
    let id = sheet
        .add_canvas_object(CanvasObject::connector(edge))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(3);
    (h, id)
}

#[test]
fn waypoint_drag_move_and_double_click_are_undoable_for_all_routes() {
    for route in ConnectorRoute::ALL
        .into_iter()
        .filter(|&route| route != ConnectorRoute::EntityRelation)
    {
        let (mut h, id) = waypoint_harness(route);
        let before = h.state().doc.workbook().clone();
        let handle = h.get_by_label("Add connector waypoint 1").rect().center();
        let destination = handle + vec2(20.0, 65.0);
        drag(&mut h, handle, destination);
        assert_eq!(h.state().doc.workbook(), &before, "{route:?}: preview");
        finish_drag(&mut h, destination);
        assert_eq!(connector(&h, id).waypoints.len(), 1, "{route:?}");
        let inserted = h.state().doc.workbook().clone();

        let handle = h.get_by_label("Connector waypoint 1").rect().center();
        let destination = handle + vec2(35.0, -30.0);
        let old = connector(&h, id).waypoints[0];
        drag(&mut h, handle, destination);
        assert_eq!(h.state().doc.workbook(), &inserted, "{route:?}: preview");
        finish_drag(&mut h, destination);
        assert_eq!(connector(&h, id).waypoints[0], old + Vec2::new(35.0, -30.0));
        let moved = h.state().doc.workbook().clone();

        let handle = h.get_by_label("Connector waypoint 1").rect().center();
        click(&mut h, handle, Modifiers::NONE);
        assert_eq!(
            h.state().doc.workbook(),
            &moved,
            "{route:?}: click is not an edit"
        );
        click(&mut h, handle, Modifiers::NONE);
        assert!(connector(&h, id).waypoints.is_empty(), "{route:?}");
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &moved);
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &inserted);
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state_mut().doc.redo());
        assert!(h.state_mut().doc.redo());
        assert!(h.state_mut().doc.redo());
        assert!(connector(&h, id).waypoints.is_empty());
        assert!(
            h.state().errors.is_empty(),
            "{route:?}: {:?}",
            h.state().errors
        );
    }
}

#[test]
fn waypoint_keyboard_controls_preserve_endpoint_tab_order_and_focus() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    let before = h.state().doc.workbook().clone();
    let connector_label =
        "Connector, From: Free point (-240, -80), To: Free point (240, 80), Selected";
    h.get_by_label(connector_label).focus();
    h.run_steps(2);
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Connector From").is_focused());
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Connector To").is_focused());
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Add connector waypoint 1").is_focused());
    assert_eq!(
        h.get_by_label("Add connector waypoint 1")
            .accesskit_node()
            .description(),
        Some("Drag, press Enter, or use arrow keys to add a waypoint.".into())
    );
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(connector(&h, id).waypoints.len(), 1);
    assert!(h.get_by_label("Connector waypoint 1").is_focused());
    assert_eq!(
        h.get_by_label("Connector waypoint 1")
            .accesskit_node()
            .description(),
        Some("Drag or use arrow keys to move; double-click or press Delete to remove.".into())
    );
    let initial = connector(&h, id).waypoints[0];
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(
        connector(&h, id).waypoints[0],
        initial + Vec2::new(1.0, 0.0)
    );
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert!(connector(&h, id).waypoints.is_empty());
    assert!(h.state().doc.sheet().canvas.object(id).is_some());
    assert!(h.get_by_label(connector_label).is_focused());
    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn waypoint_keyboard_move_offscreen_returns_focus_to_connector() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    let canvas = h.state().view.canvas_rect;
    let point = h
        .state()
        .view
        .xf()
        .sheet(pos2(canvas.right() - 1.0, canvas.center().y));
    h.state_mut()
        .doc
        .update_canvas_object("Add control", id, |object| {
            if let CanvasObjectKind::Connector(connector) = &mut object.kind {
                connector.waypoints = vec![point].into();
            }
        })
        .unwrap();
    h.run_steps(3);
    h.get_by_label("Connector waypoint 1").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(connector(&h, id).waypoints[0], point + Vec2::new(10.0, 0.0));
    assert!(
        h.get_by_label(
            "Connector, From: Free point (-240, -80), To: Free point (240, 80), Selected"
        )
        .is_focused()
    );
}

#[test]
fn waypoint_insertion_accepts_accessibility_click() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    h.get_by_label("Add connector waypoint 1").click();
    h.run_steps(3);
    assert!(connector(&h, id).waypoints.is_empty());
    let position = h.get_by_label("Add connector waypoint 1").rect().center();
    click(&mut h, position, Modifiers::NONE);
    assert!(connector(&h, id).waypoints.is_empty());
    h.get_by_label("Add connector waypoint 1").click_accesskit();
    h.run_steps(3);
    assert_eq!(connector(&h, id).waypoints.len(), 1);
    assert!(h.get_by_label("Connector waypoint 1").is_focused());

    h.get_by_label("Connector, From: Free point (-240, -80), To: Free point (240, 80), Selected")
        .focus();
    h.run_steps(2);
    h.get_by_label("Connector waypoint 1").click_accesskit();
    h.run_steps(2);
    assert!(h.get_by_label("Connector waypoint 1").is_focused());
    assert_eq!(connector(&h, id).waypoints.len(), 1);
}

#[test]
fn waypoint_drag_cancel_and_stale_document_never_commit() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    let before = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Add connector waypoint 1").rect().center();
    let destination = handle + vec2(20.0, 50.0);
    drag(&mut h, handle, destination);
    h.key_press(Key::Escape);
    h.run_steps(2);
    finish_drag(&mut h, destination);
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(3);
    let handle = h.get_by_label("Add connector waypoint 1").rect().center();
    drag(&mut h, handle, destination);
    h.state_mut()
        .doc
        .update_canvas_object("External edit", id, |object| {
            object.alt_text = "Changed".into()
        })
        .unwrap();
    let changed = h.state().doc.workbook().clone();
    h.run_steps(2);
    finish_drag(&mut h, destination);
    assert_eq!(h.state().doc.workbook(), &changed);
    assert!(connector(&h, id).waypoints.is_empty());
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("gesture canceled"))
    );
}

#[test]
fn waypoint_touch_drag_commits_once_and_touch_cancel_discards_preview() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    let before = h.state().doc.workbook().clone();
    let start = h.get_by_label("Add connector waypoint 1").rect().center();
    let end = start + vec2(30.0, 60.0);
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, end);
    assert_eq!(h.state().doc.workbook(), &before);
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(3);
    assert_eq!(connector(&h, id).waypoints.len(), 1);
    let inserted = h.state().doc.workbook().clone();
    let start = h.get_by_label("Connector waypoint 1").rect().center();
    let end = start + vec2(60.0, 0.0);
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, end);
    touch(&mut h, egui::TouchPhase::Cancel, end);
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &inserted);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn coincident_waypoints_remain_individually_keyboard_editable() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Curve);
    let location = Vec2::new(0.0, 60.0);
    h.state_mut()
        .doc
        .update_canvas_object("Add controls", id, |object| {
            if let CanvasObjectKind::Connector(connector) = &mut object.kind {
                connector.waypoints = vec![location, location].into();
            }
        })
        .unwrap();
    h.run_steps(3);
    assert!(h.query_by_label("Connector waypoint 1").is_some());
    h.get_by_label("Connector waypoint 2").focus();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(
        connector(&h, id).waypoints.as_ref(),
        &[location, location + Vec2::new(1.0, 0.0)]
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn waypoint_drag_snapping_to_its_original_position_is_a_noop() {
    let (mut h, id) = waypoint_harness(ConnectorRoute::Straight);
    h.state_mut()
        .doc
        .edit_sheet("Enable snapping", |sheet| {
            sheet.board.snap = true;
            sheet.board.grid_size = 20.0;
            sheet
                .update_canvas_object(id, |object| {
                    if let CanvasObjectKind::Connector(connector) = &mut object.kind {
                        connector.waypoints = vec![Vec2::ZERO].into();
                    }
                })
                .map_err(thinoda_core::EditError::Invalid)
        })
        .unwrap();
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let revision = h.state().doc.state_id();
    let start = h.get_by_label("Connector waypoint 1").rect().center();
    let end = start + vec2(5.0, 5.0);
    drag(&mut h, start, end);
    finish_drag(&mut h, end);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().doc.state_id(), revision);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn locked_connector_has_no_waypoint_controls() {
    let mut sheet = board();
    let mut edge = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-240.0, 0.0)),
        Endpoint::Point(Vec2::new(240.0, 0.0)),
    );
    edge.waypoints = vec![Vec2::new(0.0, 50.0)].into();
    let mut object = CanvasObject::connector(edge);
    object.locked = true;
    let id = sheet.add_canvas_object(object).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(3);
    assert!(h.query_by_label("Connector waypoint 1").is_none());
    assert!(h.query_by_label("Add connector waypoint 1").is_none());
}

#[test]
fn waypoint_limit_reports_an_error_without_changing_history() {
    let mut sheet = board();
    let mut edge = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-300.0, 0.0)),
        Endpoint::Point(Vec2::new(300.0, 0.0)),
    );
    edge.waypoints = vec![Vec2::ZERO; thinoda_core::board::MAX_CONNECTOR_WAYPOINTS].into();
    let id = sheet
        .add_canvas_object(CanvasObject::connector(edge))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let revision = h.state().doc.state_id();
    h.get_by_label("Add connector waypoint 1").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().doc.state_id(), revision);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("1024"))
    );
}

#[test]
fn waypoint_controls_respect_frame_clipping() {
    let mut sheet = board();
    let mut edge = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-180.0, 0.0)),
        Endpoint::Point(Vec2::new(180.0, 0.0)),
    );
    edge.waypoints = vec![Vec2::new(-95.0, 20.0), Vec2::new(120.0, 20.0)].into();
    let id = sheet
        .add_canvas_object(CanvasObject::connector(edge))
        .unwrap();
    let frame = sheet
        .create_board_frame(
            "Clip",
            thinoda_core::Rect::from_min_size(Vec2::new(-100.0, -100.0), Vec2::new(200.0, 200.0)),
        )
        .unwrap();
    sheet.set_zone_members(frame, vec![], vec![id]).unwrap();
    sheet.zones[0].clip = true;
    let mut h = harness(sheet);
    h.state_mut().view.select_board_object(id);
    h.run_steps(3);
    assert!(h.query_by_label("Connector waypoint 1").is_some());
    assert!(h.query_by_label("Connector waypoint 2").is_none());
    h.get_by_label("Connector waypoint 1").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    h.run_steps(3);
    assert_eq!(connector(&h, id).waypoints[0], Vec2::new(-105.0, 20.0));
    assert!(h.query_by_label("Connector waypoint 1").is_none());
    assert!(
        h.get_by_label("Connector, From: Free point (-180, 0), To: Free point (180, 0), Selected")
            .is_focused()
    );
}

#[test]
fn mixed_card_object_selection_moves_together_with_one_undo() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Note",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 150.0, 0.0, "Box");
    let mut h = harness(sheet);
    let card_point = point(&h, Vec2::new(-200.0, 0.0));
    click(&mut h, card_point, Modifiers::NONE);
    let object_point = point(&h, Vec2::new(150.0, 0.0));
    click(&mut h, object_point, Modifiers::SHIFT);
    assert_eq!(h.state().view.selection, vec![card]);
    assert_eq!(h.state().view.board_selection, vec![object]);
    let before = h.state().doc.workbook().clone();

    let end = object_point + vec2(45.0, 25.0);
    drag(&mut h, object_point, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().topic(card).unwrap().position,
        Some(Vec2::new(-155.0, 25.0))
    );
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(object)
            .unwrap()
            .rect
            .center(),
        Vec2::new(195.0, 25.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn mixed_group_click_toggle_drag_and_rubber_selection() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Grouped card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 130.0, 0.0, "Grouped shape");
    let other = sheet.add_floating("Other", Vec2::new(-400.0, 200.0));
    sheet
        .group_board_members(&[BoardMember::Card(card), BoardMember::Object(object)])
        .unwrap();
    let mut h = harness(sheet);
    let card_point = point(&h, Vec2::new(-200.0, 0.0));
    let object_point = point(&h, Vec2::new(130.0, 0.0));
    let other_point = point(&h, Vec2::new(-400.0, 200.0));

    click(&mut h, card_point, Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![card]);
    assert_eq!(h.state().view.board_selection, vec![object]);
    click(&mut h, object_point, Modifiers::SHIFT);
    assert!(h.state().view.selection.is_empty());
    assert!(h.state().view.board_selection.is_empty());
    click(&mut h, other_point, Modifiers::NONE);
    click(&mut h, object_point, Modifiers::SHIFT);
    assert!(h.state().view.selection.contains(&other));
    assert!(h.state().view.selection.contains(&card));
    assert_eq!(h.state().view.board_selection, vec![object]);
    click(&mut h, card_point, Modifiers::SHIFT);
    assert_eq!(h.state().view.selection, vec![other]);
    assert!(h.state().view.board_selection.is_empty());

    click(&mut h, card_point, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    let end = card_point + vec2(45.0, 25.0);
    drag(&mut h, card_point, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().topic(card).unwrap().position,
        Some(Vec2::new(-155.0, 25.0))
    );
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(object)
            .unwrap()
            .rect
            .center(),
        Vec2::new(175.0, 25.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    h.run_steps(2);

    let start = point(&h, Vec2::new(-275.0, -70.0));
    let end = point(&h, Vec2::new(-125.0, 70.0));
    drag(&mut h, start, end);
    finish_drag(&mut h, end);
    assert_eq!(h.state().view.selection, vec![card]);
    assert_eq!(h.state().view.board_selection, vec![object]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn mixed_group_commands_are_atomic_and_arrange_groups_as_units() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(80.0, 20.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 250.0, 80.0, "Shape");
    let other = shape(&mut sheet, -350.0, 160.0, "Other");
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![card];
    h.state_mut().view.board_selection = vec![object];
    let before_group = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(BoardAction::Group.available(&state.doc, &state.view));
        assert!(apply_board_action(&mut state.doc, &mut state.view, BoardAction::Group).unwrap());
    }
    let group = h
        .state()
        .doc
        .sheet()
        .board_member_group(BoardMember::Card(card))
        .unwrap();
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .board_member_group(BoardMember::Object(object)),
        Some(group)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before_group);
    assert!(h.state_mut().doc.redo());
    h.state_mut().view.board_selection.clear();
    let grouped = h.state().doc.workbook().clone();

    {
        let state = h.state_mut();
        assert!(
            apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::Move(Vec2::new(30.0, -20.0))
            )
            .unwrap()
        );
    }
    assert_eq!(
        h.state().doc.sheet().topic(card).unwrap().position,
        Some(Vec2::new(110.0, 0.0))
    );
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(object)
            .unwrap()
            .rect
            .center(),
        Vec2::new(280.0, 60.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &grouped);

    h.state_mut().view.board_selection = vec![other];
    let before = h.state().doc.workbook().clone();
    let card_before = h.state().doc.sheet().topic(card).unwrap().position.unwrap();
    let shape_before = h
        .state()
        .doc
        .sheet()
        .canvas
        .object(object)
        .unwrap()
        .rect
        .center();
    {
        let state = h.state_mut();
        assert!(
            apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::Arrange(crate::FloatingArrangement::Left)
            )
            .unwrap()
        );
    }
    let card_after = h.state().doc.sheet().topic(card).unwrap().position.unwrap();
    let shape_after = h
        .state()
        .doc
        .sheet()
        .canvas
        .object(object)
        .unwrap()
        .rect
        .center();
    assert_ne!(card_after, card_before);
    assert_eq!(card_after - card_before, shape_after - shape_before);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    {
        let state = h.state_mut();
        let action = Action::AlignFloating(crate::FloatingArrangement::Left);
        assert!(action.available(&state.doc, &state.view));
        assert!(apply_action(&mut state.doc, &mut state.view, action).unwrap());
        let card_after = state.doc.sheet().topic(card).unwrap().position.unwrap();
        let shape_after = state
            .doc
            .sheet()
            .canvas
            .object(object)
            .unwrap()
            .rect
            .center();
        assert_eq!(card_after - card_before, shape_after - shape_before);
        assert!(state.doc.undo());
        assert_eq!(state.doc.workbook(), &before);
    }

    h.state_mut().view.board_selection.clear();
    {
        let state = h.state_mut();
        assert!(apply_board_action(&mut state.doc, &mut state.view, BoardAction::Ungroup).unwrap());
    }
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .board_member_group(BoardMember::Card(card)),
        None
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    {
        let state = h.state_mut();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Delete).unwrap());
    }
    assert!(!h.state().doc.sheet().contains(card));
    assert!(h.state().doc.sheet().canvas.object(object).is_none());
    assert!(h.state().doc.sheet().canvas.object(other).is_some());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn partially_locked_mixed_group_blocks_edits_and_can_be_unlocked_together() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 130.0, 0.0, "Shape");
    let group = sheet
        .group_board_members(&[BoardMember::Card(card), BoardMember::Object(object)])
        .unwrap();
    sheet
        .set_board_members_locked(&[BoardMember::Object(object)], true)
        .unwrap();
    let mut h = harness(sheet);
    let card_point = point(&h, Vec2::new(-200.0, 0.0));
    click(&mut h, card_point, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    assert_eq!(h.state().view.selection, vec![card]);
    assert_eq!(h.state().view.board_selection, vec![object]);
    assert!(
        h.query_by_label("Sticky note: Card, Selected, Locked")
            .is_some()
    );
    assert!(
        h.query_by_label("Rectangle: Shape, Selected, Locked")
            .is_some()
    );
    {
        let state = h.state_mut();
        assert!(!BoardAction::Move(Vec2::new(10.0, 0.0)).available(&state.doc, &state.view));
        assert!(!BoardAction::Ungroup.available(&state.doc, &state.view));
        assert!(!Action::Delete.available(&state.doc, &state.view));
        assert!(!Action::Cut.available(&state.doc, &state.view));
        assert!(!state.view.begin_board_label(&state.doc, object));
        state.view.begin_edit(state.doc.sheet(), card, true);
        assert_eq!(state.view.editing_topic(), None);
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Delete).unwrap());
    }
    h.key_press(Key::ArrowRight);
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);

    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(2);
    let sheet = h.state().doc.sheet();
    assert!(!sheet.is_board_member_locked(BoardMember::Card(card)));
    assert!(!sheet.is_board_member_locked(BoardMember::Object(object)));
    assert!(!sheet.canvas.group(group).unwrap().locked);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_moves_deletes_and_undoes_shapes_but_respects_locks() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Keyboard");
    let mut h = harness(sheet);
    let center = point(&h, Vec2::ZERO);
    click(&mut h, center, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .rect
            .center(),
        Vec2::new(1.0, 10.0)
    );
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert!(h.state().doc.sheet().canvas.object(id).is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert!(h.state().doc.sheet().canvas.object(id).is_some());
    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.state_mut().view.board_selection = vec![id];
    {
        let state = h.state_mut();
        apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(true)).unwrap();
    }
    let locked = h.state().doc.workbook().clone();
    h.run_steps(2);
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &locked);
    assert!(!Action::StartEdit.available(&h.state().doc, &h.state().view));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn markup_labels_expose_the_visible_projection_to_accesskit() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "A **bold** `code` label");
    sheet.canvas.object_mut(id).unwrap().label_syntax = Some(
        thinoda_core::markup::MarkupSyntax::gfm(thinoda_core::markup::MarkupProfile::Label),
    );
    let h = harness(sheet);
    assert!(h.query_by_label("Rectangle: A bold code label").is_some());
    assert!(
        h.query_by_label("Rectangle: A **bold** `code` label")
            .is_none()
    );
}

#[test]
fn shape_accessibility_and_keyboard_label_editing() {
    let mut sheet = board();
    let anchor = sheet.root;
    let id = shape(&mut sheet, 0.0, 0.0, "Original");
    let mut h = harness(sheet);
    assert!(h.query_by_label("Rectangle: Original").is_some());
    assert!(
        h.query_by_label(&h.state().doc.sheet().topic(anchor).unwrap().title)
            .is_none()
    );
    h.get_by_label("Rectangle: Original").focus();
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![id]);
    assert!(Action::StartEdit.available(&h.state().doc, &h.state().view));
    h.key_press(Key::F2);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_board_object(), Some(id));
    h.get_by_label("Board object label").type_text("Updated");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "Updated"
    );
    assert!(h.query_by_label("Rectangle: Updated, Selected").is_some());
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "Original"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rotated_shape_label_editor_tracks_the_label_and_keeps_keyboard_editing() {
    let mut sheet = board();
    let mut object = CanvasObject::shape(
        ShapeKind::Triangle,
        thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
    );
    object.rotation = 90.0;
    if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
        *label = "Original".into();
    }
    let id = sheet.add_canvas_object(object).unwrap();
    let mut h = harness(sheet);
    h.get_by_label("Triangle: Original").focus();
    h.run_steps(2);
    h.key_press(Key::F2);
    h.run_steps(2);
    let object = h.state().doc.sheet().canvas.object(id).unwrap();
    let label_rect = thinoda_core::board::shape_label_rect(ShapeKind::Triangle, object.rect);
    let center = thinoda_core::board::rotate_around(
        label_rect.center(),
        object.rect.center(),
        object.rotation,
    );
    let expected = h
        .state()
        .view
        .xf()
        .rect(thinoda_core::Rect::from_center_size(
            center,
            label_rect.size,
        ))
        .expand(2.0);
    let editor = h.get_by_label("Board object label").rect();
    assert!(
        editor.min.distance(expected.min) < 1.0,
        "editor {editor:?} should start at {expected:?}"
    );
    h.get_by_label("Board object label").type_text("Updated");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "Updated"
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "Original"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn typing_on_a_selected_shape_keeps_every_character() {
    for (steps, original) in [(1, ""), (1, "Old"), (2, "Old"), (3, "T")] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, original);
        let mut h = harness(sheet);
        let name = if original.is_empty() {
            "Rectangle".to_owned()
        } else {
            format!("Rectangle: {original}")
        };
        h.get_by_label(&name).focus();
        h.run_steps(2);
        for ch in ["T", "e", "s", "t"] {
            h.input_mut().events.push(egui::Event::Text(ch.into()));
            h.run_steps(steps);
        }
        h.key_press(Key::Enter);
        h.run_steps(2);
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().label(),
            "Test",
            "steps={steps}, original={original:?}"
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn label_editor_text_contrasts_with_the_shape_fill_in_both_themes() {
    let sheet = board();
    let luminance = |c: egui::Color32| {
        0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b())
    };
    for dark in [false, true] {
        for fill in [
            Some(thinoda_core::Color::rgb(255, 245, 200)),
            Some(thinoda_core::Color::rgb(30, 40, 60)),
            None,
        ] {
            let style = thinoda_core::board::ObjectStyle {
                fill,
                ..Default::default()
            };
            let (text, background) = crate::render::board_label_colors(&sheet, &style, dark);
            assert_eq!(background.a(), 255, "the editor backdrop is opaque");
            assert!(
                (luminance(text) - luminance(background)).abs() > 100.0,
                "dark={dark}, fill={fill:?}: {text:?} on {background:?}"
            );
        }
    }
}

fn rotated_image_card(angle: f32) -> (Sheet, TopicId) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(160, 80)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let mut sheet = board();
    let mut card = Card::new(CardKind::Image, Vec2::new(340.0, 260.0));
    card.rotation = angle;
    let id = sheet.add_card("Original", Vec2::ZERO, card).unwrap();
    thinoda_core::images::set_image(
        &mut sheet,
        id,
        Some((
            thinoda_core::resources::Resource::new("test.png", "image/png", bytes.into_inner())
                .unwrap(),
            Vec2::new(160.0, 80.0),
        )),
    )
    .unwrap();
    let topic = sheet.topic_mut(id).unwrap();
    topic.todo = Some(false);
    topic.hyperlink = Some("https://example.com".into());
    (sheet, id)
}

#[test]
fn rotated_card_title_editor_tracks_the_title_and_keeps_undo() {
    for angle in [45.0_f32, 90.0, 270.0] {
        for zoom in [0.5, 1.0, 2.0] {
            let (sheet, id) = rotated_image_card(angle);
            let mut h = harness(sheet);
            h.state_mut().view.set_zoom(zoom);
            {
                let state = h.state_mut();
                state.view.select_only(id);
                state.view.begin_edit(state.doc.sheet(), id, true);
            }
            h.run_steps(3);
            let layout = {
                let state = h.state_mut();
                state.view.layout_for(&state.doc)
            };
            let topic = &layout.topics[&id];
            let center = thinoda_core::board::rotate_around(
                topic.title_rect.center(),
                topic.rect.center(),
                angle,
            );
            let expected = h
                .state()
                .view
                .xf()
                .rect(thinoda_core::Rect::from_center_size(
                    center,
                    topic.title_rect.size,
                ))
                .expand(2.0);
            let editor = h.get_by_label("Topic title").rect();
            assert!(
                editor.min.distance(expected.min) < 1.0,
                "editor {editor:?} should start at {expected:?} for {angle} degrees, {zoom} zoom"
            );
            h.get_by_label("Topic title").type_text("Updated");
            h.run_steps(2);
            h.key_press(Key::Enter);
            h.run_steps(2);
            assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "Updated");
            assert!(h.state_mut().doc.undo());
            assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "Original");
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        }
    }
}

#[test]
fn rotated_card_title_editor_keeps_ime_composition() {
    let (sheet, id) = rotated_image_card(90.0);
    let mut h = harness(sheet);
    h.ctx
        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
    {
        let state = h.state_mut();
        state.view.select_only(id);
        state.view.begin_edit(state.doc.sheet(), id, true);
    }
    h.run_steps(3);
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "nihon".into(),
        active_range_chars: None,
    }));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_topic(), Some(id));
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "Original");
    h.input_mut().events.extend([
        egui::Event::Ime(egui::ImeEvent::Commit("日本".into())),
        egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_topic(), Some(id));
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "日本");
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "Original");
}

#[test]
fn rotated_card_todo_and_link_hit_their_visible_positions() {
    for angle in [45.0_f32, 90.0, 270.0] {
        let (sheet, id) = rotated_image_card(angle);
        let mut h = harness(sheet);
        let layout = {
            let state = h.state_mut();
            state.view.layout_for(&state.doc)
        };
        let topic = &layout.topics[&id];
        let rotate = |point| thinoda_core::board::rotate_around(point, topic.rect.center(), angle);
        let todo = point(&h, rotate(topic.todo_rect.unwrap().center()));
        click(&mut h, todo, Modifiers::NONE);
        assert_eq!(h.state().doc.sheet().topic(id).unwrap().todo, Some(true));
        let link = topic
            .icons
            .iter()
            .find_map(|(icon, rect)| (*icon == Icon::Link).then_some(rect.center()))
            .expect("card link icon");
        let link = point(&h, rotate(link));
        click(&mut h, link, Modifiers::NONE);
        assert_eq!(h.state().open_links, ["https://example.com"]);
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.sheet().topic(id).unwrap().todo, Some(false));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn rotated_card_touch_cancel_does_not_activate_the_todo() {
    let (sheet, id) = rotated_image_card(90.0);
    let mut h = harness(sheet);
    let layout = {
        let state = h.state_mut();
        state.view.layout_for(&state.doc)
    };
    let topic = &layout.topics[&id];
    let todo = thinoda_core::board::rotate_around(
        topic.todo_rect.unwrap().center(),
        topic.rect.center(),
        90.0,
    );
    let todo = point(&h, todo);
    touch(&mut h, egui::TouchPhase::Start, todo);
    touch(&mut h, egui::TouchPhase::Cancel, todo);
    touch(&mut h, egui::TouchPhase::End, todo);
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().todo, Some(false));
    touch(&mut h, egui::TouchPhase::Start, todo);
    touch(&mut h, egui::TouchPhase::End, todo);
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().todo, Some(true));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().todo, Some(false));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rotated_card_double_click_does_not_edit_its_old_axis_aligned_footprint() {
    let mut sheet = board();
    let mut card = Card::new(CardKind::Sticky, Vec2::new(300.0, 100.0));
    card.rotation = 90.0;
    let id = sheet.add_card("Card", Vec2::ZERO, card).unwrap();
    let mut h = harness(sheet);
    let layout = {
        let state = h.state_mut();
        state.view.layout_for(&state.doc)
    };
    let rect = layout.topics[&id].rect;
    let ghost = rect.center() + Vec2::new(120.0, 0.0);
    assert!(rect.contains(ghost));
    assert!(!thinoda_core::board::rotated_rect_contains(
        rect, 90.0, ghost
    ));
    let ghost = point(&h, ghost);
    click(&mut h, ghost, Modifiers::NONE);
    click(&mut h, ghost, Modifiers::NONE);
    assert_ne!(h.state().view.editing_topic(), Some(id));
    assert_eq!(h.state().doc.sheet().topic(id).unwrap().title, "Card");
}

#[test]
fn rotated_card_collapse_badge_moves_with_its_card() {
    let mut sheet = board();
    let mut card = Card::new(CardKind::Sticky, Vec2::new(220.0, 120.0));
    card.rotation = 90.0;
    let id = sheet.add_card("Card", Vec2::ZERO, card).unwrap();
    sheet.add_child(id, None, "Child");
    sheet.set_collapsed(id, true).unwrap();
    let mut h = harness(sheet);
    let layout = {
        let state = h.state_mut();
        state.view.layout_for(&state.doc)
    };
    let topic = &layout.topics[&id];
    let badge = thinoda_core::board::rotate_around(topic.badge_center(), topic.rect.center(), 90.0);
    let badge = point(&h, badge);
    click(&mut h, badge, Modifiers::NONE);
    assert!(!h.state().doc.sheet().topic(id).unwrap().collapsed);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rotated_card_add_child_handle_follows_its_anchor() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::ZERO,
            Card::new(CardKind::Sticky, Vec2::new(220.0, 120.0)),
        )
        .unwrap();
    let layout = thinoda_core::layout_sheet(&sheet, &thinoda_core::ApproxMeasure, false);
    let mut view = MapView {
        canvas_rect: Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0)),
        ..Default::default()
    };
    for zoom in [0.5, 1.0, 2.0] {
        view.set_zoom(zoom);
        sheet
            .topic_mut(card)
            .unwrap()
            .card
            .as_mut()
            .unwrap()
            .rotation = 0.0;
        let original = topic_add_handles(&view, &sheet, &layout, card);
        assert_eq!(original.len(), 1);
        let pivot = view.xf().pos(layout.topics[&card].rect.center());
        for angle in [45.0_f32, 90.0, 270.0] {
            sheet
                .topic_mut(card)
                .unwrap()
                .card
                .as_mut()
                .unwrap()
                .rotation = angle;
            let actual = topic_add_handles(&view, &sheet, &layout, card);
            let rotation = egui::emath::Rot2::from_angle(angle.to_radians());
            for (original, actual) in original.iter().zip(actual) {
                let anchor = pivot + rotation * (original.anchor - pivot);
                let center = pivot + rotation * (original.center - pivot);
                assert!(actual.anchor.distance(anchor) < 0.01);
                assert!(actual.center.distance(center) < 0.01);
            }
        }
    }
}

#[test]
fn rotated_card_child_handle_remains_clickable_and_undoable() {
    for structure in [
        thinoda_core::Structure::LogicRight,
        thinoda_core::Structure::OrgUp,
    ] {
        let mut sheet = board();
        sheet.structure = structure;
        let mut card = Card::new(CardKind::Sticky, Vec2::new(220.0, 120.0));
        card.rotation = 90.0;
        let card = sheet.add_card("Card", Vec2::ZERO, card).unwrap();
        let mut h = harness(sheet);
        h.state_mut().view.show_add_controls = true;
        h.state_mut().view.select_only(card);
        h.run_steps(3);
        let before = h.state().doc.workbook().clone();
        let handle = h.get_by_label("Add child topic").rect().center();
        click(&mut h, handle, Modifiers::NONE);
        let added = h.state().view.primary().unwrap();
        assert_ne!(added, card, "{structure:?}: {:?}", h.state().errors);
        assert_eq!(h.state().doc.sheet().parent(added), Some(card));
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn image_card_accessible_name_preserves_its_kind_when_renamed() {
    let mut sheet = board();
    let id = sheet
        .add_card(
            "Diagram",
            Vec2::ZERO,
            Card::new(CardKind::Image, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let mut h = harness(sheet);
    h.get_by_label("Image card: Diagram").focus();
    h.run_steps(2);
    assert_eq!(h.state().view.primary(), Some(id));

    h.state_mut()
        .doc
        .edit_sheet("Rename image", |sheet| {
            sheet.set_title(id, "Renamed diagram")
        })
        .unwrap();
    h.run_steps(2);
    h.get_by_label("Image card: Renamed diagram, Selected");

    h.state_mut().view.board_labels.image = "Bildkarte".into();
    h.run_steps(2);
    h.get_by_label("Bildkarte: Renamed diagram, Selected");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn repeated_label_input_preserves_formatting_at_the_actual_caret() {
    for connector in [false, true] {
        for paste in [false, true] {
            for (anchor, focus) in [(1, 1), (1, 3), (3, 1)] {
                let selection = anchor != focus;
                let mut sheet = board();
                let id = if connector {
                    let mut line = CanvasConnector::new(
                        Endpoint::Point(Vec2::new(-100.0, 0.0)),
                        Endpoint::Point(Vec2::new(100.0, 0.0)),
                    );
                    line.label = "aaa".into();
                    sheet
                        .add_canvas_object(CanvasObject::connector(line))
                        .unwrap()
                } else {
                    shape(&mut sheet, 0.0, 0.0, "aaa")
                };
                let mut rich = thinoda_core::InlineText::default();
                rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
                    .unwrap();
                sheet.canvas.object_mut(id).unwrap().label_rich_text =
                    Some(std::sync::Arc::new(rich.clone()));
                let mut h = harness(sheet);
                {
                    let state = h.state_mut();
                    assert!(state.view.begin_board_label(&state.doc, id));
                }
                h.run_steps(3);
                let edit_id = MapCanvas::board_label_editor_id();
                let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(anchor),
                        egui::text::CCursor::new(focus),
                    )));
                state.store(&h.ctx, edit_id);
                let inserted = if selection { "aa" } else { "a" };
                if paste {
                    h.input_mut().events.push(egui::Event::Key {
                        key: Key::V,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    });
                }
                h.input_mut().events.push(if paste {
                    egui::Event::Paste(inserted.into())
                } else {
                    egui::Event::Text(inserted.into())
                });
                h.run_steps(2);
                h.key_press(Key::Enter);
                h.run_steps(3);
                let object = h.state().doc.sheet().canvas.object(id).unwrap();
                assert_eq!(object.label(), if selection { "aaa" } else { "aaaa" });
                let updated = object.label_rich_text.as_ref().unwrap();
                assert_eq!(
                    (updated.runs[0].start, updated.runs[0].end),
                    if selection { (1, 3) } else { (2, 3) },
                    "connector={connector}, paste={paste}, anchor={anchor}, focus={focus}"
                );
                assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
                assert!(h.state_mut().doc.undo());
                let object = h.state().doc.sheet().canvas.object(id).unwrap();
                assert_eq!(object.label(), "aaa");
                assert_eq!(object.label_rich_text.as_deref(), Some(&rich));
            }
        }
    }
}

#[test]
fn repeated_label_deletion_preserves_formatting_at_the_actual_range() {
    for connector in [false, true] {
        for key in [Key::Backspace, Key::Delete] {
            for selection in [false, true] {
                let mut sheet = board();
                let id = if connector {
                    let mut line = CanvasConnector::new(
                        Endpoint::Point(Vec2::new(-100.0, 0.0)),
                        Endpoint::Point(Vec2::new(100.0, 0.0)),
                    );
                    line.label = "aaa".into();
                    sheet
                        .add_canvas_object(CanvasObject::connector(line))
                        .unwrap()
                } else {
                    shape(&mut sheet, 0.0, 0.0, "aaa")
                };
                let mut rich = thinoda_core::InlineText::default();
                let bold_start = if selection { 2 } else { 1 };
                rich.update_range("aaa", bold_start..bold_start + 1, |style| {
                    style.bold = Some(true)
                })
                .unwrap();
                sheet.canvas.object_mut(id).unwrap().label_rich_text =
                    Some(std::sync::Arc::new(rich.clone()));
                let mut h = harness(sheet);
                {
                    let state = h.state_mut();
                    assert!(state.view.begin_board_label(&state.doc, id));
                }
                h.run_steps(3);
                let edit_id = MapCanvas::board_label_editor_id();
                let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
                let caret = if key == Key::Backspace { 1 } else { 0 };
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(if selection { 2 } else { caret }),
                        egui::text::CCursor::new(if selection { 0 } else { caret }),
                    )));
                state.store(&h.ctx, edit_id);
                h.key_press(key);
                h.run_steps(2);
                h.key_press(Key::Enter);
                h.run_steps(3);
                let object = h.state().doc.sheet().canvas.object(id).unwrap();
                assert_eq!(object.label(), if selection { "a" } else { "aa" });
                let updated = object.label_rich_text.as_ref().unwrap();
                assert_eq!(
                    (updated.runs[0].start, updated.runs[0].end),
                    (0, 1),
                    "connector={connector}, key={key:?}, selection={selection}"
                );
                assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
                assert!(h.state_mut().doc.undo());
                let object = h.state().doc.sheet().canvas.object(id).unwrap();
                assert_eq!(object.label(), "aaa");
                assert_eq!(object.label_rich_text.as_deref(), Some(&rich));
            }
        }
    }
}

#[test]
fn rich_label_local_undo_and_redo_preserve_style_positions() {
    for connector in [false, true] {
        for redo_key in [Key::Z, Key::Y] {
            let mut sheet = board();
            let id = if connector {
                let mut line = CanvasConnector::new(
                    Endpoint::Point(Vec2::new(-100.0, 0.0)),
                    Endpoint::Point(Vec2::new(100.0, 0.0)),
                );
                line.label = "aaa".into();
                sheet
                    .add_canvas_object(CanvasObject::connector(line))
                    .unwrap()
            } else {
                shape(&mut sheet, 0.0, 0.0, "aaa")
            };
            let mut rich = thinoda_core::InlineText::default();
            rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
                .unwrap();
            sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
            let mut h = harness(sheet);
            {
                let state = h.state_mut();
                assert!(state.view.begin_board_label(&state.doc, id));
            }
            h.run_steps(3);
            let edit_id = MapCanvas::board_label_editor_id();
            let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(1),
                )));
            state.store(&h.ctx, edit_id);
            h.event(egui::Event::Text("a".into()));
            h.run_steps(2);
            h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            h.run_steps(2);
            let (_, _, text, rich) = h.state().view.board_rich_label_draft().unwrap();
            assert_eq!(text, "aaa");
            let rich = rich.unwrap();
            assert_eq!((rich.runs[0].start, rich.runs[0].end), (1, 2));
            let cursor = egui::TextEdit::load_state(&h.ctx, edit_id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap();
            assert_eq!(cursor.primary.index.0, 1);
            h.key_press_modifiers(
                if redo_key == Key::Z {
                    Modifiers::COMMAND | Modifiers::SHIFT
                } else {
                    Modifiers::COMMAND
                },
                redo_key,
            );
            h.run_steps(2);
            let (_, _, text, rich) = h.state().view.board_rich_label_draft().unwrap();
            assert_eq!(text, "aaaa");
            let rich = rich.unwrap();
            assert_eq!((rich.runs[0].start, rich.runs[0].end), (2, 3));
            let cursor = egui::TextEdit::load_state(&h.ctx, edit_id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap();
            assert_eq!(cursor.primary.index.0, 2);
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        }
    }
}

#[test]
fn rich_label_undo_groups_ime_preedit_and_commit() {
    for same_frame in [false, true] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "aaa");
        let mut rich = thinoda_core::InlineText::default();
        rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
            .unwrap();
        sheet.canvas.object_mut(id).unwrap().label_rich_text =
            Some(std::sync::Arc::new(rich.clone()));
        let mut h = harness(sheet);
        h.ctx
            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        let edit_id = MapCanvas::board_label_editor_id();
        let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&h.ctx, edit_id);
        let events = [
            egui::ImeEvent::Preedit {
                text: "n".into(),
                active_range_chars: None,
            },
            egui::ImeEvent::Preedit {
                text: "ni".into(),
                active_range_chars: None,
            },
            egui::ImeEvent::Commit("日".into()),
        ];
        if same_frame {
            h.input_mut()
                .events
                .extend(events.into_iter().map(egui::Event::Ime));
            h.run_steps(1);
        } else {
            for event in events {
                h.event(egui::Event::Ime(event));
                h.run_steps(1);
            }
        }
        let (_, _, text, composed) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "a日aa");
        let composed = composed.unwrap().clone();
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "aaa", "same_frame={same_frame}");
        assert_eq!(restored, Some(&rich));
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        h.run_steps(2);
        let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "a日aa");
        assert_eq!(restored, Some(&composed));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn rich_label_undo_does_not_replace_an_active_ime_composition() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "abc");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "preedit".into(),
        active_range_chars: None,
    }));
    h.run_steps(1);
    assert_eq!(h.state().view.board_label_draft().unwrap().2, "preedit");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(1);
    assert_eq!(h.state().view.board_label_draft().unwrap().2, "preedit");
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("during rich-text composition"))
    );
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("done".into())));
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(1);
    assert_eq!(h.state().view.board_label_draft().unwrap().2, "abc");
}

#[test]
fn rich_label_mixed_ime_and_keyboard_events_keep_input_order() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "aaa");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(1),
        )));
    state.store(&h.ctx, edit_id);
    h.input_mut().events.extend([
        egui::Event::Text("x".into()),
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "a".into(),
            active_range_chars: None,
        }),
        egui::Event::Ime(egui::ImeEvent::Commit("a".into())),
        egui::Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
    ]);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "axaa");
    let rich = restored.unwrap();
    assert_eq!((rich.runs[0].start, rich.runs[0].end), (2, 3));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rich_label_mixed_ime_undo_during_composition_is_rejected() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "abc");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    h.input_mut().events.extend([
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "n".into(),
            active_range_chars: None,
        }),
        egui::Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        egui::Event::Ime(egui::ImeEvent::Commit("x".into())),
    ]);
    h.run_steps(2);
    assert_eq!(h.state().view.board_label_draft().unwrap().2, "x");
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("during rich-text composition"))
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().view.board_label_draft().unwrap().2, "abc");
}

#[test]
fn rich_label_undo_before_ime_commit_in_same_frame() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "aaa");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(1),
        )));
    state.store(&h.ctx, edit_id);
    h.event(egui::Event::Text("x".into()));
    h.run_steps(2);
    h.input_mut().events.extend([
        egui::Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "z".into(),
            active_range_chars: None,
        }),
        egui::Event::Ime(egui::ImeEvent::Commit("z".into())),
    ]);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "azaa");
    let rich = restored.unwrap();
    assert_eq!((rich.runs[0].start, rich.runs[0].end), (2, 3));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rich_label_ime_candidate_keys_keep_ordered_formatting() {
    for key in [Key::Enter, Key::Tab, Key::Escape] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "aaa");
        let mut rich = thinoda_core::InlineText::default();
        rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
            .unwrap();
        sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        let edit_id = MapCanvas::board_label_editor_id();
        let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&h.ctx, edit_id);
        h.input_mut().events.extend([
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "a".into(),
                active_range_chars: None,
            }),
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            egui::Event::Ime(egui::ImeEvent::Commit("a".into())),
        ]);
        h.run_steps(2);
        let (_, _, text, changed) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "aaaa", "key={key:?}");
        let changed = changed.unwrap();
        assert_eq!((changed.runs[0].start, changed.runs[0].end), (2, 3));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn rich_label_empty_ime_preserves_redo_when_composition_cancels() {
    for empty_preedit in [true, false] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "aaa");
        let mut rich = thinoda_core::InlineText::default();
        rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
            .unwrap();
        sheet.canvas.object_mut(id).unwrap().label_rich_text =
            Some(std::sync::Arc::new(rich.clone()));
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        let edit_id = MapCanvas::board_label_editor_id();
        let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&h.ctx, edit_id);
        h.event(egui::Event::Text("x".into()));
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "n".into(),
            active_range_chars: None,
        }));
        h.run_steps(1);
        h.event(egui::Event::Ime(if empty_preedit {
            egui::ImeEvent::Preedit {
                text: String::new(),
                active_range_chars: None,
            }
        } else {
            egui::ImeEvent::Commit(String::new())
        }));
        h.run_steps(2);
        let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "aaa", "empty_preedit={empty_preedit}");
        assert_eq!(restored, Some(&rich));
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        h.run_steps(2);
        let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "axaa", "empty_preedit={empty_preedit}");
        assert_eq!(restored.unwrap().runs[0].start, 2);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn rich_label_ime_surrounding_deletion_undoes_as_one_transaction() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "abcd");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("abcd", 2..3, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich.clone()));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(1),
        )));
    state.store(&h.ctx, edit_id);
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "n".into(),
        active_range_chars: None,
    }));
    h.run_steps(1);
    h.event(egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
        before_chars: 1,
        after_chars: 1,
    }));
    h.run_steps(1);
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("x".into())));
    h.run_steps(1);
    let (_, _, text, changed) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "xcd");
    assert_eq!(
        (changed.unwrap().runs[0].start, changed.unwrap().runs[0].end),
        (1, 2)
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "abcd");
    assert_eq!(restored, Some(&rich));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rich_label_ime_surrounding_deletion_respects_repeated_text() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "aaa");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich.clone()));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(1),
        )));
    state.store(&h.ctx, edit_id);
    h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "n".into(),
        active_range_chars: None,
    }));
    h.run_steps(1);
    h.event(egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
        before_chars: 0,
        after_chars: 1,
    }));
    h.run_steps(1);
    h.event(egui::Event::Ime(egui::ImeEvent::Commit("x".into())));
    h.run_steps(1);
    let (_, _, text, changed) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "axa");
    assert!(changed.is_none(), "{changed:?}");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "aaa");
    assert_eq!(restored, Some(&rich));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "axa");
    assert!(restored.is_none());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rich_label_batched_ime_surrounding_deletion_respects_repeated_text() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "aaa");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich.clone()));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(1),
        )));
    state.store(&h.ctx, edit_id);
    h.input_mut().events.extend([
        egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "n".into(),
            active_range_chars: None,
        }),
        egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
            before_chars: 0,
            after_chars: 1,
        }),
        egui::Event::Ime(egui::ImeEvent::Commit("x".into())),
    ]);
    h.run_steps(1);
    let (_, _, text, changed) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "axa");
    assert!(changed.is_none(), "{changed:?}");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
    assert_eq!(text, "aaa");
    assert_eq!(restored, Some(&rich));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn rich_label_ime_repeated_insertion_preserves_style_position() {
    for same_frame in [false, true] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "aaa");
        let mut rich = thinoda_core::InlineText::default();
        rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
            .unwrap();
        sheet.canvas.object_mut(id).unwrap().label_rich_text =
            Some(std::sync::Arc::new(rich.clone()));
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        let edit_id = MapCanvas::board_label_editor_id();
        let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&h.ctx, edit_id);
        let events = [
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "a".into(),
                active_range_chars: None,
            }),
            egui::Event::Ime(egui::ImeEvent::Commit("a".into())),
        ];
        if same_frame {
            h.input_mut().events.extend(events);
            h.run_steps(1);
        } else {
            for event in events {
                h.event(event);
                h.run_steps(1);
            }
        }
        let (_, _, text, changed) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "aaaa");
        let changed = changed.unwrap();
        assert_eq!((changed.runs[0].start, changed.runs[0].end), (2, 3));
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        let (_, _, text, restored) = h.state().view.board_rich_label_draft().unwrap();
        assert_eq!(text, "aaa");
        assert_eq!(restored, Some(&rich));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn inserting_a_repeated_line_break_preserves_rich_label_positions() {
    for connector in [false, true] {
        for (anchor, focus) in [(1, 1), (1, 2), (2, 1)] {
            let selection = anchor != focus;
            let mut sheet = board();
            let id = if connector {
                let mut line = CanvasConnector::new(
                    Endpoint::Point(Vec2::new(-100.0, 0.0)),
                    Endpoint::Point(Vec2::new(100.0, 0.0)),
                );
                line.label = "\n\n".into();
                sheet
                    .add_canvas_object(CanvasObject::connector(line))
                    .unwrap()
            } else {
                shape(&mut sheet, 0.0, 0.0, "\n\n")
            };
            let mut rich = thinoda_core::InlineText::default();
            rich.update_range("\n\n", 1..2, |style| style.bold = Some(true))
                .unwrap();
            rich.paragraphs.push(thinoda_core::InlineParagraph {
                index: 1,
                list: thinoda_core::ListKind::Bulleted,
            });
            sheet.canvas.object_mut(id).unwrap().label_rich_text =
                Some(std::sync::Arc::new(rich.clone()));
            let mut h = harness(sheet);
            {
                let state = h.state_mut();
                assert!(state.view.begin_board_label(&state.doc, id));
            }
            h.run_steps(3);
            let edit_id = MapCanvas::board_label_editor_id();
            let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(anchor),
                    egui::text::CCursor::new(focus),
                )));
            state.store(&h.ctx, edit_id);
            h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
            h.run_steps(2);
            h.key_press(Key::Enter);
            h.run_steps(3);
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.label(), if selection { "\n\n" } else { "\n\n\n" });
            let updated = object.label_rich_text.as_ref().unwrap();
            assert_eq!(
                (updated.runs[0].start, updated.runs[0].end),
                if selection { (1, 2) } else { (2, 3) },
                "connector={connector}, anchor={anchor}, focus={focus}"
            );
            assert_eq!(
                updated.paragraphs,
                [
                    thinoda_core::InlineParagraph {
                        index: 1,
                        list: thinoda_core::ListKind::Bulleted,
                    },
                    thinoda_core::InlineParagraph {
                        index: 2,
                        list: thinoda_core::ListKind::Bulleted,
                    },
                ]
            );
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
            assert!(h.state_mut().doc.undo());
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.label(), "\n\n");
            assert_eq!(object.label_rich_text.as_deref(), Some(&rich));
        }
    }
}

#[test]
fn cutting_repeated_label_text_preserves_formatting_on_remaining_characters() {
    for connector in [false, true] {
        for (anchor, focus) in [(0, 1), (1, 0)] {
            let mut sheet = board();
            let id = if connector {
                let mut line = CanvasConnector::new(
                    Endpoint::Point(Vec2::new(-100.0, 0.0)),
                    Endpoint::Point(Vec2::new(100.0, 0.0)),
                );
                line.label = "aaa".into();
                sheet
                    .add_canvas_object(CanvasObject::connector(line))
                    .unwrap()
            } else {
                shape(&mut sheet, 0.0, 0.0, "aaa")
            };
            let mut rich = thinoda_core::InlineText::default();
            rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
                .unwrap();
            sheet.canvas.object_mut(id).unwrap().label_rich_text =
                Some(std::sync::Arc::new(rich.clone()));
            let mut h = harness(sheet);
            {
                let state = h.state_mut();
                assert!(state.view.begin_board_label(&state.doc, id));
            }
            h.run_steps(3);
            let edit_id = MapCanvas::board_label_editor_id();
            let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(anchor),
                    egui::text::CCursor::new(focus),
                )));
            state.store(&h.ctx, edit_id);
            h.event(egui::Event::Cut);
            h.run_steps(1);
            assert!(
                h.output()
                    .platform_output
                    .commands
                    .contains(&egui::OutputCommand::CopyText("a".into()))
            );
            h.key_press(Key::Enter);
            h.run_steps(3);
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.label(), "aa");
            let updated = object.label_rich_text.as_ref().unwrap();
            assert_eq!((updated.runs[0].start, updated.runs[0].end), (0, 1));
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
            assert!(h.state_mut().doc.undo());
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.label(), "aaa");
            assert_eq!(object.label_rich_text.as_deref(), Some(&rich));
        }
    }
}

#[test]
fn same_frame_repeated_label_insertions_keep_their_positions() {
    for connector in [false, true] {
        let mut sheet = board();
        let id = if connector {
            let mut line = CanvasConnector::new(
                Endpoint::Point(Vec2::new(-100.0, 0.0)),
                Endpoint::Point(Vec2::new(100.0, 0.0)),
            );
            line.label = "aaa".into();
            sheet
                .add_canvas_object(CanvasObject::connector(line))
                .unwrap()
        } else {
            shape(&mut sheet, 0.0, 0.0, "aaa")
        };
        let mut rich = thinoda_core::InlineText::default();
        rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
            .unwrap();
        sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        let edit_id = MapCanvas::board_label_editor_id();
        let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(1),
            )));
        state.store(&h.ctx, edit_id);
        h.input_mut().events.extend([
            egui::Event::Text("a".into()),
            egui::Event::Text("a".into()),
            egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.run_steps(3);
        assert_eq!(h.state().view.editing_board_object(), None);
        let object = h.state().doc.sheet().canvas.object(id).unwrap();
        assert_eq!(object.label(), "aaaaa");
        let rich = object.label_rich_text.as_ref().unwrap();
        assert_eq!((rich.runs[0].start, rich.runs[0].end), (3, 4));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn same_frame_deletion_and_insertion_preserve_rich_edit_order() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "aaa");
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 0..1, |style| style.bold = Some(true))
        .unwrap();
    sheet.canvas.object_mut(id).unwrap().label_rich_text = Some(std::sync::Arc::new(rich));
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    let edit_id = MapCanvas::board_label_editor_id();
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(2),
        )));
    state.store(&h.ctx, edit_id);
    h.input_mut().events.extend([
        egui::Event::Key {
            key: Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::Text("a".into()),
        egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    let object = h.state().doc.sheet().canvas.object(id).unwrap();
    assert_eq!(object.label(), "aaa");
    let rich = object.label_rich_text.as_ref().unwrap();
    assert_eq!((rich.runs[0].start, rich.runs[0].end), (0, 2));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn pending_text_is_applied_before_finishing_board_labels() {
    for connector in [false, true] {
        for key in [Key::Enter, Key::Tab, Key::Escape] {
            let mut sheet = board();
            let id = if connector {
                let mut line = CanvasConnector::new(
                    Endpoint::Point(Vec2::new(-100.0, 0.0)),
                    Endpoint::Point(Vec2::new(100.0, 0.0)),
                );
                line.label = "Original".into();
                sheet
                    .add_canvas_object(CanvasObject::connector(line))
                    .unwrap()
            } else {
                shape(&mut sheet, 0.0, 0.0, "Original")
            };
            let mut h = harness(sheet);
            {
                let state = h.state_mut();
                assert!(state.view.begin_board_label(&state.doc, id));
            }
            h.run_steps(3);
            h.input_mut().events.extend([
                egui::Event::Text("Fast label".into()),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ]);
            h.run_steps(3);
            let expected = if key == Key::Escape {
                "Original"
            } else {
                "Fast label"
            };
            assert_eq!(
                h.state().doc.sheet().canvas.object(id).unwrap().label(),
                expected,
                "connector={connector}, key={key:?}"
            );
            assert_eq!(h.state().view.editing_board_object(), None);
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
            if key != Key::Escape {
                assert!(h.state_mut().doc.undo());
                assert_eq!(
                    h.state().doc.sheet().canvas.object(id).unwrap().label(),
                    "Original"
                );
            }
        }
    }
}

#[test]
fn shift_enter_inserts_a_newline_in_shape_and_connector_labels() {
    for connector in [false, true] {
        let mut sheet = board();
        let id = if connector {
            let mut line = CanvasConnector::new(
                Endpoint::Point(Vec2::new(-100.0, 0.0)),
                Endpoint::Point(Vec2::new(100.0, 0.0)),
            );
            line.label = "Original".into();
            sheet
                .add_canvas_object(CanvasObject::connector(line))
                .unwrap()
        } else {
            shape(&mut sheet, 0.0, 0.0, "Original")
        };
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        h.input_mut().events.push(egui::Event::Text("First".into()));
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
        h.run_steps(2);
        assert_eq!(
            h.state().view.board_label_draft(),
            Some((id, "Original", "First\n")),
            "connector={connector}"
        );
        h.input_mut()
            .events
            .push(egui::Event::Text("Second".into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().label(),
            "First\nSecond",
            "connector={connector}"
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        assert!(h.state_mut().doc.undo());
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().label(),
            "Original"
        );
    }
}

#[test]
fn ime_candidate_keys_do_not_finish_board_label_editing() {
    for key in [Key::Enter, Key::Tab, Key::Escape] {
        let mut sheet = board();
        let id = shape(&mut sheet, 0.0, 0.0, "Original");
        let mut h = harness(sheet);
        {
            let state = h.state_mut();
            assert!(state.view.begin_board_label(&state.doc, id));
        }
        h.run_steps(3);
        h.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "composition".into(),
            active_range_chars: None,
        }));
        h.run_steps(2);
        h.key_press(key);
        h.run_steps(2);
        assert_eq!(h.state().view.editing_board_object(), Some(id), "{key:?}");
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().label(),
            "Original"
        );
        h.input_mut().events.extend([
            egui::Event::Ime(egui::ImeEvent::Commit("Committed".into())),
            egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        h.run_steps(2);
        assert_eq!(h.state().view.editing_board_object(), Some(id));
        assert_eq!(
            h.state().view.board_label_draft(),
            Some((id, "Original", "Committed"))
        );
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().view.editing_board_object(), None);
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().label(),
            "Committed"
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn failed_same_frame_board_label_commit_keeps_text_and_focus() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Original");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(3);
    h.state_mut()
        .doc
        .update_canvas_object("Concurrent edit", id, |object| {
            if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
                *label = "External".into();
            }
        })
        .unwrap();
    h.input_mut().events.extend([
        egui::Event::Text("Pending draft".into()),
        egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "External"
    );
    assert_eq!(
        h.state().view.board_label_draft(),
        Some((id, "Original", "Pending draft"))
    );
    assert_eq!(
        h.ctx.memory(|memory| memory.focused()),
        Some(MapCanvas::board_label_editor_id())
    );
    assert!(!h.state().errors.is_empty());
}

#[test]
fn escape_and_touch_cancel_discard_in_progress_gestures() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Move");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::ZERO);
    let end = start + vec2(75.0, 40.0);
    drag(&mut h, start, end);
    h.key_press(Key::Escape);
    h.run_steps(1);
    finish_drag(&mut h, end);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().doc.sheet().canvas.object(id).is_some());

    set_tool(&mut h, BoardTool::Text);
    let start = point(&h, Vec2::new(-200.0, -180.0));
    let end = start + vec2(150.0, 100.0);
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, end);
    touch(&mut h, egui::TouchPhase::Cancel, end);
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(2);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn groups_lock_unlock_band_and_arrange_as_units() {
    let mut sheet = board();
    let first = shape(&mut sheet, -200.0, -100.0, "First");
    let second = shape(&mut sheet, -40.0, 0.0, "Second");
    let third = shape(&mut sheet, 250.0, 180.0, "Third");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![first, second];
    {
        let state = h.state_mut();
        assert!(apply_board_action(&mut state.doc, &mut state.view, BoardAction::Group).unwrap());
    }
    let group = h.state().doc.sheet().canvas.object(first).unwrap().group;
    assert!(group.is_some());
    assert_eq!(
        h.state().doc.sheet().canvas.object(second).unwrap().group,
        group
    );
    {
        let state = h.state_mut();
        assert!(
            apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(true)).unwrap()
        );
    }
    let locked = h.state().doc.workbook().clone();
    assert!(h.state().doc.sheet().canvas.is_locked(first));
    assert!(h.state().doc.sheet().canvas.is_locked(second));
    {
        let state = h.state_mut();
        assert!(!BoardAction::Rotate(15.0).available(&state.doc, &state.view));
        assert!(
            !apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::ZOrder(ZOrder::Front)
            )
            .unwrap()
        );
        assert!(
            !apply_board_action(&mut state.doc, &mut state.view, BoardAction::Ungroup).unwrap()
        );
    }
    assert_eq!(h.state().doc.workbook(), &locked);
    {
        let state = h.state_mut();
        assert!(
            apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(false)).unwrap()
        );
        assert!(
            apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::SetBand(Band::Below)
            )
            .unwrap()
        );
    }
    for id in [first, second] {
        assert_eq!(
            h.state().doc.sheet().canvas.object(id).unwrap().band,
            Band::Below
        );
        assert!(!h.state().doc.sheet().canvas.is_locked(id));
    }
    assert!(h.state_mut().doc.undo());
    assert_eq!(
        h.state().doc.sheet().canvas.object(first).unwrap().band,
        Band::Above
    );

    h.state_mut().view.board_selection = vec![first, third];
    let before_arrange = h.state().doc.workbook().clone();
    let group_delta = h
        .state()
        .doc
        .sheet()
        .canvas
        .object(second)
        .unwrap()
        .rect
        .center()
        - h.state()
            .doc
            .sheet()
            .canvas
            .object(first)
            .unwrap()
            .rect
            .center();
    {
        let state = h.state_mut();
        assert!(
            apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::Arrange(crate::FloatingArrangement::Left)
            )
            .unwrap()
        );
    }
    let after_delta = h
        .state()
        .doc
        .sheet()
        .canvas
        .object(second)
        .unwrap()
        .rect
        .center()
        - h.state()
            .doc
            .sheet()
            .canvas
            .object(first)
            .unwrap()
            .rect
            .center();
    assert_eq!(after_delta, group_delta);
    assert_ne!(h.state().doc.workbook(), &before_arrange);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before_arrange);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn shape_resize_rotation_and_invalid_commands_preserve_undo_boundaries() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Resize");
    let mut h = harness(sheet);
    let center = point(&h, Vec2::ZERO);
    click(&mut h, center, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    let handle = h.get_by_label("Resize board item").rect().center();
    let end = handle + vec2(60.0, 30.0);
    drag(&mut h, handle, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    let rect = h.state().doc.sheet().canvas.object(id).unwrap().rect;
    assert_eq!(rect.size, Vec2::new(180.0, 110.0));
    let resized = h.state().doc.workbook().clone();
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state_mut().doc.redo());
    h.run_steps(2);

    let handle = h.get_by_label("Rotate board item").rect().center();
    let center = point(&h, rect.center());
    let offset = handle - center;
    let end = center + vec2(-offset.y, offset.x);
    drag(&mut h, handle, end);
    assert_eq!(h.state().doc.workbook(), &resized);
    finish_drag(&mut h, end);
    assert!((h.state().doc.sheet().canvas.object(id).unwrap().rotation - 90.0).abs() < 0.1);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &resized);
    {
        let state = h.state_mut();
        assert!(!BoardAction::Rotate(f32::NAN).available(&state.doc, &state.view));
        assert!(
            !apply_board_action(
                &mut state.doc,
                &mut state.view,
                BoardAction::Rotate(f32::NAN)
            )
            .unwrap()
        );
    }
    assert_eq!(h.state().doc.workbook(), &resized);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn existing_image_card_has_separate_undoable_frame_and_image_resize_handles() {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(160, 80)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let mut sheet = board();
    let id = sheet
        .add_card(
            "Image",
            Vec2::ZERO,
            Card::new(CardKind::Image, Vec2::new(300.0, 240.0)),
        )
        .unwrap();
    thinoda_core::images::set_image(
        &mut sheet,
        id,
        Some((
            thinoda_core::resources::Resource::new("test.png", "image/png", bytes.into_inner())
                .unwrap(),
            Vec2::new(160.0, 80.0),
        )),
    )
    .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.select_only(id);
    h.run_steps(2);
    let before = h.state().doc.workbook().clone();
    let image_handle = h.get_by_label("Resize image").rect().center();
    let end = image_handle + vec2(40.0, 20.0);
    drag(&mut h, image_handle, end);
    finish_drag(&mut h, end);
    let topic = h.state().doc.sheet().topic(id).unwrap();
    assert_eq!(topic.image_size, Some(Vec2::new(200.0, 100.0)));
    assert_eq!(topic.card.unwrap().size, Vec2::new(300.0, 240.0));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    h.run_steps(2);

    let card_handle = h.get_by_label("Resize board item").rect().center();
    let end = card_handle + vec2(40.0, 20.0);
    drag(&mut h, card_handle, end);
    finish_drag(&mut h, end);
    let topic = h.state().doc.sheet().topic(id).unwrap();
    assert_eq!(topic.card.unwrap().size, Vec2::new(340.0, 260.0));
    assert_eq!(topic.image_size, Some(Vec2::new(160.0, 80.0)));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_tool_creation_and_failed_label_edits_keep_the_draft() {
    let mut h = harness(board());
    h.state_mut()
        .view
        .board_labels
        .shape_names
        .insert(ShapeKind::Diamond, "Localized diamond".into());
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Diamond));
    h.key_press(Key::Enter);
    h.run_steps(2);
    let id = h.state().view.board_selection[0];
    assert!(matches!(
        h.state().doc.sheet().canvas.object(id).unwrap().kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::Diamond,
            ..
        }
    ));
    set_tool(&mut h, BoardTool::Select);
    assert!(h.query_by_label("Localized diamond, Selected").is_some());
    h.key_press(Key::F2);
    h.run_steps(2);
    let too_long = "x".repeat(thinoda_core::board::MAX_BOARD_TEXT_CHARS + 1);
    h.get_by_label("Board object label").type_text(&too_long);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_board_object(), Some(id));
    assert_eq!(h.state().doc.sheet().canvas.object(id).unwrap().label(), "");
    assert!(h.state().errors.last().is_some());
    assert!(h.state().view.has_board_label_changes());
    assert_eq!(
        h.state().view.board_label_draft(),
        Some((id, "", too_long.as_str()))
    );
    assert_eq!(
        h.get_by_label("Board object label").value().as_deref(),
        Some(too_long.as_str())
    );
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().view.editing_board_object(), None);
    assert_eq!(h.state().view.board_label_draft(), None);
    assert!(!h.state().view.has_board_label_changes());
    assert_eq!(h.state().doc.sheet().canvas.object(id).unwrap().label(), "");
}

#[test]
fn board_label_draft_validates_original_document_and_survives_rejected_commits() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-200.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let id = shape(&mut sheet, 130.0, 0.0, "Original");
    sheet
        .group_board_members(&[BoardMember::Card(card), BoardMember::Object(id)])
        .unwrap();
    let mut h = harness(sheet);
    let other_sheet = h.state_mut().doc.add_sheet(board()).unwrap();
    h.state_mut().doc.set_active(0);
    {
        let state = h.state_mut();
        assert_eq!(state.view.board_label_draft(), None);
        assert!(!state.view.has_board_label_changes());
        assert_eq!(
            state.view.validated_board_label_draft(&state.doc).unwrap(),
            None
        );
        assert!(state.view.begin_board_label(&state.doc, id));
        assert_eq!(
            state.view.board_label_draft(),
            Some((id, "Original", "Original"))
        );
        assert!(!state.view.has_board_label_changes());
    }
    h.run_steps(2);
    h.get_by_label("Board object label").type_text("Draft");
    h.run_steps(2);
    {
        let state = h.state();
        assert!(state.view.has_board_label_changes());
        assert_eq!(
            state.view.validated_board_label_draft(&state.doc).unwrap(),
            Some((id, "Original", "Draft"))
        );
        let cloned = Document::new(state.doc.workbook().clone());
        assert!(state.view.validated_board_label_draft(&cloned).is_err());
    }

    h.state_mut().doc.set_active(other_sheet);
    assert!(
        h.state()
            .view
            .validated_board_label_draft(&h.state().doc)
            .is_err()
    );
    assert_eq!(
        h.state().view.board_label_draft(),
        Some((id, "Original", "Draft"))
    );
    h.state_mut().doc.set_active(0);
    h.state_mut()
        .doc
        .set_board_members_locked(&[BoardMember::Card(card)], true)
        .unwrap();
    {
        let state = h.state_mut();
        assert!(state.view.validated_board_label_draft(&state.doc).is_err());
        assert!(state.view.try_commit_board_label(&mut state.doc).is_err());
        assert_eq!(
            state.view.board_label_draft(),
            Some((id, "Original", "Draft"))
        );
        assert!(state.doc.undo());
        assert_eq!(
            state.view.validated_board_label_draft(&state.doc).unwrap(),
            Some((id, "Original", "Draft"))
        );
        assert!(state.view.try_commit_board_label(&mut state.doc).unwrap());
        assert_eq!(
            state.doc.sheet().canvas.object(id).unwrap().label(),
            "Draft"
        );
        assert_eq!(state.view.board_label_draft(), None);
        assert!(!state.view.has_board_label_changes());
    }
}

#[test]
fn connector_label_draft_is_available_for_snapshot_recovery() {
    let mut sheet = board();
    let mut connector = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-100.0, 0.0)),
        Endpoint::Point(Vec2::new(100.0, 0.0)),
    );
    connector.label = "Before".into();
    let id = sheet
        .add_canvas_object(CanvasObject::connector(connector))
        .unwrap();
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(2);
    h.get_by_label("Board object label").type_text("After");
    h.run_steps(2);
    {
        let state = h.state_mut();
        assert_eq!(
            state.view.validated_board_label_draft(&state.doc).unwrap(),
            Some((id, "Before", "After"))
        );
        assert!(state.view.try_commit_board_label(&mut state.doc).unwrap());
        assert_eq!(
            state.doc.sheet().canvas.object(id).unwrap().label(),
            "After"
        );
        assert!(state.doc.undo());
        assert_eq!(
            state.doc.sheet().canvas.object(id).unwrap().label(),
            "Before"
        );
    }
}

#[test]
fn transparent_shape_and_connector_labels_remain_editable_without_recoloring() {
    for dark in [false, true] {
        for connector in [false, true] {
            let mut sheet = board();
            let id = if connector {
                let mut edge = CanvasConnector::new(
                    Endpoint::Point(Vec2::new(-100.0, 0.0)),
                    Endpoint::Point(Vec2::new(100.0, 0.0)),
                );
                edge.label = "Before".into();
                sheet
                    .add_canvas_object(CanvasObject::connector(edge))
                    .unwrap()
            } else {
                shape(&mut sheet, 0.0, 0.0, "Before")
            };
            sheet.canvas.object_mut(id).unwrap().style.text_color =
                Some(thinoda_core::Color::TRANSPARENT);
            let mut h = harness(sheet);
            h.state_mut().view.dark = dark;
            {
                let state = h.state_mut();
                assert!(state.view.begin_board_label(&state.doc, id));
            }
            h.run_steps(2);
            h.get_by_label("Board object label").type_text("After");
            h.run_steps(2);
            h.key_press(Key::Enter);
            h.run_steps(2);
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(
                object.label(),
                "After",
                "dark={dark}, connector={connector}"
            );
            assert_eq!(
                object.style.text_color,
                Some(thinoda_core::Color::TRANSPARENT)
            );
            assert!(h.state_mut().doc.undo());
            let object = h.state().doc.sheet().canvas.object(id).unwrap();
            assert_eq!(object.label(), "Before");
            assert_eq!(
                object.style.text_color,
                Some(thinoda_core::Color::TRANSPARENT)
            );
            assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        }
    }
}

#[test]
fn connector_label_editor_tracks_asymmetric_waypoint_path() {
    let mut sheet = board();
    let mut connector = CanvasConnector::new(
        Endpoint::Point(Vec2::new(-200.0, -100.0)),
        Endpoint::Point(Vec2::new(100.0, 100.0)),
    );
    connector.waypoints = vec![Vec2::new(0.0, -100.0), Vec2::new(0.0, 100.0)].into();
    connector.label = "Before".into();
    let id = sheet
        .add_canvas_object(CanvasObject::connector(connector))
        .unwrap();
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(2);
    let expected = h
        .state()
        .view
        .xf()
        .rect(thinoda_core::Rect::from_center_size(
            Vec2::new(0.0, -50.0),
            Vec2::new(140.0, 40.0),
        ))
        .expand(2.0);
    let editor = h.get_by_label("Board object label").rect();
    assert!(
        editor.min.distance(expected.min) < 1.0,
        "editor {editor:?} should start at {expected:?}"
    );
    h.get_by_label("Board object label").type_text("After");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(
        h.state().doc.sheet().canvas.object(id).unwrap().label(),
        "After"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn changed_board_label_source_rejects_snapshot_but_retains_draft() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Original");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(state.view.begin_board_label(&state.doc, id));
    }
    h.run_steps(2);
    h.get_by_label("Board object label").type_text("Draft");
    h.run_steps(2);
    {
        let state = h.state_mut();
        state
            .doc
            .update_canvas_object("External edit", id, |object| {
                if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
                    *label = "External".into();
                }
            })
            .unwrap();
        assert!(state.view.validated_board_label_draft(&state.doc).is_err());
        assert!(state.view.try_commit_board_label(&mut state.doc).is_err());
        assert_eq!(
            state.view.board_label_draft(),
            Some((id, "Original", "Draft"))
        );
        assert!(state.doc.undo());
        assert_eq!(
            state.view.validated_board_label_draft(&state.doc).unwrap(),
            Some((id, "Original", "Draft"))
        );
    }
}

#[test]
fn external_camera_change_cancels_the_uncommitted_move() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Move");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::ZERO);
    let end = start + vec2(60.0, 30.0);
    drag(&mut h, start, end);
    h.state_mut().view.offset += vec2(10.0, 0.0);
    h.run_steps(1);
    finish_drag(&mut h, end);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("canceled"))
    );
}

#[test]
fn replacing_document_at_same_revision_does_not_commit_a_gesture_or_label_draft() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Original");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, Vec2::ZERO);
    let end = start + vec2(60.0, 30.0);
    drag(&mut h, start, end);
    for _ in 0..2 {
        let replacement = Document::new(h.state().doc.workbook().clone());
        assert_eq!(replacement.state_id(), h.state().doc.state_id());
        h.state_mut().doc = replacement;
    }
    h.run_steps(1);
    finish_drag(&mut h, end);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(
        h.state()
            .errors
            .iter()
            .any(|error| error.to_string().contains("canceled"))
    );

    h.state_mut().view.board_selection = vec![id];
    h.run_steps(2);
    h.key_press(Key::F2);
    h.run_steps(2);
    h.get_by_label("Board object label").type_text("Draft");
    h.run_steps(2);
    for _ in 0..2 {
        let replacement = Document::new(h.state().doc.workbook().clone());
        h.state_mut().doc = replacement;
    }
    {
        let state = h.state_mut();
        assert!(state.view.try_commit_board_label(&mut state.doc).is_err());
        assert_eq!(state.view.editing_board_object(), Some(id));
        assert_eq!(
            state.doc.sheet().canvas.object(id).unwrap().label(),
            "Original"
        );
    }
}

#[test]
fn persistent_frame_moves_by_touch_and_resizes_by_mouse() {
    let mut sheet = board();
    let rect =
        thinoda_core::Rect::from_min_size(Vec2::new(-250.0, -180.0), Vec2::new(400.0, 300.0));
    let id = sheet.create_board_frame("Frame", rect).unwrap();
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();
    let start = point(&h, rect.min + Vec2::new(100.0, 0.0));
    let end = start + vec2(50.0, 30.0);
    touch(&mut h, egui::TouchPhase::Start, start);
    touch(&mut h, egui::TouchPhase::Move, start + vec2(25.0, 15.0));
    touch(&mut h, egui::TouchPhase::Move, end);
    assert_eq!(h.state().doc.workbook(), &before);
    touch(&mut h, egui::TouchPhase::End, end);
    h.run_steps(2);
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(id))
    );
    let moved = h.state().doc.sheet().zones[0].frame;
    assert_eq!(moved, rect.translate(Vec2::new(50.0, 30.0)));
    let after_move = h.state().doc.workbook().clone();

    let corner = point(&h, moved.max());
    let end = corner + vec2(60.0, 40.0);
    drag(&mut h, corner, end);
    assert_eq!(h.state().doc.workbook(), &after_move);
    finish_drag(&mut h, end);
    assert_eq!(
        h.state().doc.sheet().zones[0].frame,
        thinoda_core::Rect::from_min_size(moved.min, moved.size + Vec2::new(60.0, 40.0))
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &after_move);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn frame_clipping_limits_pointer_selection_and_accessible_items() {
    let mut sheet = board();
    let hidden = sheet
        .add_card(
            "Clipped card",
            Vec2::new(400.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(100.0, 80.0)),
        )
        .unwrap();
    let frame =
        thinoda_core::Rect::from_min_size(Vec2::new(-100.0, -100.0), Vec2::new(200.0, 200.0));
    sheet
        .create_zone("Clipping frame", vec![hidden], frame)
        .unwrap();
    sheet.zones[0].clip = true;
    let object = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            thinoda_core::Rect::from_min_size(Vec2::new(-80.0, -40.0), Vec2::new(240.0, 80.0)),
        ))
        .unwrap();
    let mut h = harness(sheet);
    assert!(h.query_by_label("Sticky note: Clipped card").is_none());
    let outside = point(&h, Vec2::new(130.0, 0.0));
    click(&mut h, outside, Modifiers::NONE);
    assert!(!h.state().view.board_selection.contains(&object));
    let inside = point(&h, Vec2::ZERO);
    click(&mut h, inside, Modifiers::NONE);
    assert_eq!(h.state().view.board_selection, vec![object]);
    {
        let state = h.state_mut();
        apply_action(&mut state.doc, &mut state.view, Action::SelectAll).unwrap();
    }
    assert!(!h.state().view.selection.contains(&hidden));
    assert!(
        !h.state()
            .view
            .selection
            .contains(&h.state().doc.sheet().root)
    );
    assert!(h.state().view.board_selection.contains(&object));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn select_all_on_a_central_map_with_board_objects_includes_both_bands() {
    let mut sheet = Sheet::new("Map", "Central");
    let root = sheet.root;
    let object = shape(&mut sheet, 250.0, 0.0, "Board object");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::SelectAll).unwrap());
    }
    assert!(h.state().view.selection.contains(&root));
    assert_eq!(h.state().view.board_selection, vec![object]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn zoom_fit_unions_rotated_scene_bounds_with_layout_extents() {
    let mut sheet = board();
    let mut card = Card::new(CardKind::Sticky, Vec2::new(400.0, 80.0));
    card.rotation = 90.0;
    let card = sheet.add_card("Rotated", Vec2::ZERO, card).unwrap();
    let object = shape(&mut sheet, 700.0, 0.0, "Rotated shape");
    sheet.rotate_canvas_object(object, 45.0).unwrap();
    let mut h = harness(sheet);
    let state = h.state_mut();
    let layout = state.view.layout_for(&state.doc);
    let scene = build_scene(state.doc.sheet(), &layout);
    let bounds = fit_bounds(state.doc.sheet(), &layout);
    assert!(bounds.contains(layout.bounds.min));
    assert!(bounds.contains(layout.bounds.max()));
    for item in [SceneId::Topic(card), SceneId::Object(object)] {
        let item = scene.item(item).unwrap();
        assert!(bounds.contains(item.bounds.min), "{item:?}");
        assert!(bounds.contains(item.bounds.max()), "{item:?}");
    }
    state.view.request_fit();
    h.run_steps(2);
    let state = h.state();
    let available = state.view.canvas_rect.shrink(39.0);
    for item in [SceneId::Topic(card), SceneId::Object(object)] {
        let item = scene.item(item).unwrap();
        assert!(available.contains_rect(state.view.xf().rect(item.bounds)));
    }
}

#[test]
fn host_reveals_resolved_connector_after_sheet_switch_and_reset() {
    let mut next = board();
    shape(&mut next, -1500.0, 0.0, "Other side");
    let from = shape(&mut next, 2000.0, 0.0, "From");
    let to = shape(&mut next, 2250.0, 0.0, "To");
    let connector = next
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Object(from),
            Endpoint::Object(to),
        )))
        .unwrap();
    let stored = next.canvas.object(connector).unwrap().rect;

    let mut h = harness(board());
    {
        let state = h.state_mut();
        state.doc.add_sheet(next).unwrap();
        state.view.reset();
        state.view.set_initial_zoom(2.0);
        let before = state.view.offset;
        state.view.select_board_object(connector);
        state.view.reveal_board_object(connector);
        assert_eq!(state.view.offset, before, "reveal must wait for layout");
        assert_eq!(state.view.board_selection, vec![connector]);
        assert!(state.view.selection.is_empty());
        assert_eq!(state.view.selected_object, None);
    }
    h.run_steps(2);
    {
        let state = h.state_mut();
        let layout = state.view.layout_for(&state.doc);
        let scene = build_scene(state.doc.sheet(), &layout);
        let bounds = scene
            .item(SceneId::Object(connector))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert_ne!(stored, bounds, "connector endpoints must be resolved");
        assert!(
            state
                .view
                .canvas_rect
                .shrink(39.0)
                .contains_rect(state.view.xf().rect(bounds))
        );
    }

    {
        let state = h.state_mut();
        state
            .doc
            .move_canvas_objects(&[from, to], Vec2::new(1500.0, 300.0))
            .unwrap();
        let before = state.view.offset;
        state.view.reveal_board_object(connector);
        assert_eq!(state.view.offset, before);
    }
    h.run_steps(2);
    let state = h.state_mut();
    let layout = state.view.layout_for(&state.doc);
    let scene = build_scene(state.doc.sheet(), &layout);
    let bounds = scene
        .item(SceneId::Object(connector))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert!(
        state
            .view
            .canvas_rect
            .shrink(39.0)
            .contains_rect(state.view.xf().rect(bounds))
    );
    assert_eq!(state.view.board_selection, vec![connector]);
    assert!(state.errors.is_empty(), "{:?}", state.errors);
}

#[test]
fn host_reveal_uses_only_frame_clipped_object_bounds() {
    let mut sheet = board();
    let frame =
        thinoda_core::Rect::from_min_size(Vec2::new(900.0, -100.0), Vec2::new(200.0, 200.0));
    sheet.create_board_frame("Clip", frame).unwrap();
    sheet.zones[0].clip = true;
    let original =
        thinoda_core::Rect::from_min_size(Vec2::new(0.0, -40.0), Vec2::new(2000.0, 80.0));
    let object = sheet
        .add_canvas_object(CanvasObject::shape(ShapeKind::Rectangle, original))
        .unwrap();
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.offset = vec2(-1000.0, 0.0);
        let layout = state.view.layout_for(&state.doc);
        let scene = build_scene(state.doc.sheet(), &layout);
        let item = scene.item(SceneId::Object(object)).unwrap();
        assert_eq!(item.clip, Some(frame));
        assert!(
            state
                .view
                .canvas_rect
                .shrink(39.0)
                .contains_rect(state.view.xf().rect(item.visible_bounds().unwrap()))
        );
        assert!(
            !state
                .view
                .canvas_rect
                .contains_rect(state.view.xf().rect(original))
        );
        let before = state.view.offset;
        state.view.reveal_board_object(object);
        assert_eq!(state.view.offset, before);
    }
    let before = h.state().view.offset;
    h.run_steps(2);
    assert_eq!(h.state().view.offset, before);
    assert!(h.state().view.board_selection.is_empty());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn mixed_clipboard_copy_paste_remaps_group_and_connector_endpoints() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-100.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 80.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 100.0, 0.0, "Shape");
    let connector = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Topic(card),
            Endpoint::Object(object),
        )))
        .unwrap();
    let group = sheet
        .group_board_members(&[
            BoardMember::Card(card),
            BoardMember::Object(object),
            BoardMember::Object(connector),
        ])
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![card];
    let before = h.state().doc.workbook().clone();
    let text = {
        let state = h.state_mut();
        assert!(Action::Copy.available(&state.doc, &state.view));
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert_eq!(state.doc.workbook(), &before);
        assert!(state.view.clipboard.is_none());
        let payload = state.view.board_clipboard().unwrap();
        assert_eq!(payload.source_topic_roots(), &[card]);
        assert_eq!(payload.source_object_ids().count(), 2);
        let text = state.view.clipboard_out.take().unwrap();
        assert_eq!(text, state.view.board_clipboard().unwrap().text);
        thinoda_core::clipboard::encode_board_payload(state.view.board_clipboard().unwrap())
            .unwrap()
    };
    {
        let state = h.state_mut();
        assert!(
            state
                .view
                .paste_encoded_board(&mut state.doc, &text.replace('\n', "\r\n"))
                .unwrap()
        );
        assert_eq!(state.view.selection.len(), 1);
        assert_eq!(state.view.board_selection.len(), 2);
        let new_card = state.view.selection[0];
        let new_shape = state
            .view
            .board_selection
            .iter()
            .copied()
            .find(|id| {
                matches!(
                    state.doc.sheet().canvas.object(*id).unwrap().kind,
                    CanvasObjectKind::Shape { .. }
                )
            })
            .unwrap();
        let new_connector = state
            .view
            .board_selection
            .iter()
            .copied()
            .find(|id| {
                matches!(
                    state.doc.sheet().canvas.object(*id).unwrap().kind,
                    CanvasObjectKind::Connector(_)
                )
            })
            .unwrap();
        assert_ne!(new_card, card);
        assert_ne!(new_shape, object);
        assert_ne!(new_connector, connector);
        assert_eq!(
            state.doc.sheet().topic(new_card).unwrap().position,
            Some(Vec2::new(-60.0, 40.0))
        );
        assert_eq!(
            state
                .doc
                .sheet()
                .canvas
                .object(new_shape)
                .unwrap()
                .rect
                .center(),
            Vec2::new(140.0, 40.0)
        );
        let new_group = state
            .doc
            .sheet()
            .board_member_group(BoardMember::Card(new_card))
            .unwrap();
        assert_ne!(new_group, group);
        assert_eq!(
            state
                .doc
                .sheet()
                .board_member_group(BoardMember::Object(new_shape)),
            Some(new_group)
        );
        let CanvasObjectKind::Connector(new_connector) =
            &state.doc.sheet().canvas.object(new_connector).unwrap().kind
        else {
            panic!("expected connector");
        };
        assert_eq!(new_connector.from, Endpoint::Topic(new_card));
        assert_eq!(new_connector.to, Endpoint::Object(new_shape));
        assert!(state.doc.undo());
        assert_eq!(state.doc.workbook(), &before);
    }
}

#[test]
fn formatted_card_clipboard_actions_preserve_runs_lists_and_history() {
    let mut sheet = board();
    let title = "Aéß\nÉlan";
    let card = sheet
        .add_card(
            title,
            Vec2::new(-100.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(160.0, 100.0)),
        )
        .unwrap();
    let topic = sheet.topic_mut(card).unwrap();
    topic
        .inline_text
        .update_range(title, 0..3, |style| style.bold = Some(true))
        .unwrap();
    topic
        .inline_text
        .paragraphs
        .push(thinoda_core::InlineParagraph {
            index: 1,
            list: thinoda_core::ListKind::Bulleted,
        });
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![card];
    let before = h.state().doc.workbook().clone();
    let state = h.state_mut();
    assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
    let encoded =
        thinoda_core::clipboard::encode_board_payload(state.view.board_clipboard().unwrap())
            .unwrap();
    assert!(encoded.starts_with("THINODA-BOARD-CLIPBOARD-2\n"));
    assert!(
        state
            .view
            .paste_encoded_board(&mut state.doc, &encoded)
            .unwrap()
    );
    let pasted = state.view.selection[0];
    assert_ne!(pasted, card);
    assert_eq!(
        state.doc.sheet().topic(pasted).unwrap().inline_text,
        before.active().topic(card).unwrap().inline_text
    );
    let after = state.doc.workbook().clone();
    assert!(state.doc.undo());
    assert_eq!(state.doc.workbook(), &before);
    assert!(state.doc.redo());
    assert_eq!(state.doc.workbook(), &after);
    state.doc.workbook().validate().unwrap();
}

#[test]
fn mixed_clipboard_cut_is_atomic_and_locked_members_preserve_the_clipboard() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-100.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 80.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 100.0, 0.0, "Shape");
    let other = shape(&mut sheet, 300.0, 0.0, "Other");
    sheet
        .group_board_members(&[BoardMember::Card(card), BoardMember::Object(object)])
        .unwrap();
    sheet
        .set_board_members_locked(&[BoardMember::Object(object)], true)
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![card];
    h.state_mut().view.board_selection = vec![other];
    let locked = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let payload = state.view.board_clipboard().cloned();
        state.view.clipboard_out = None;
        assert!(!Action::Cut.available(&state.doc, &state.view));
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Cut).unwrap());
        assert_eq!(state.doc.workbook(), &locked);
        assert_eq!(state.view.board_clipboard().cloned(), payload);
        assert!(state.view.clipboard_out.is_none());
        assert!(
            apply_board_action(&mut state.doc, &mut state.view, BoardAction::Lock(false)).unwrap()
        );
        let unlocked = state.doc.workbook().clone();
        assert!(Action::Cut.available(&state.doc, &state.view));
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Cut).unwrap());
        assert!(!state.doc.sheet().contains(card));
        assert!(state.doc.sheet().canvas.object(object).is_none());
        assert!(state.doc.sheet().canvas.object(other).is_none());
        assert!(state.view.selection.is_empty());
        assert!(state.view.board_selection.is_empty());
        assert!(state.doc.undo());
        assert_eq!(state.doc.workbook(), &unlocked);
    }
}

#[test]
fn oversized_board_cut_is_rejected_before_removing_anything() {
    let mut sheet = board();
    let existing = shape(&mut sheet, -200.0, 0.0, "Previous");
    let mut cards = Vec::new();
    for (index, byte) in [0_u8, 1].into_iter().enumerate() {
        let id = sheet
            .add_card(
                &format!("Card {index}"),
                Vec2::new(index as f32 * 200.0, 0.0),
                Card::new(CardKind::Sticky, Vec2::new(120.0, 80.0)),
            )
            .unwrap();
        let resource = sheet
            .resources
            .insert(
                thinoda_core::resources::Resource::new(
                    &format!("attachment-{index}.bin"),
                    "application/octet-stream",
                    vec![byte; 6 * 1024 * 1024],
                )
                .unwrap(),
            )
            .unwrap();
        sheet.topic_mut(id).unwrap().attachment = Some(thinoda_core::attachments::Attachment {
            resource,
            name: format!("attachment-{index}.bin"),
        });
        cards.push(id);
    }
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.board_selection = vec![existing];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let previous = state.view.board_clipboard().cloned();
        state.view.clipboard_out = None;
        state.view.selection = cards;
        state.view.board_selection.clear();
        let before = state.doc.workbook().clone();
        let revision = state.doc.state_id();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Cut).is_err());
        assert_eq!(state.doc.workbook(), &before);
        assert_eq!(state.doc.state_id(), revision);
        assert_eq!(state.view.board_clipboard().cloned(), previous);
        assert!(state.view.clipboard_out.is_none());
    }
}

#[test]
fn host_clipboard_hook_defers_canvas_events_without_mutating_the_document() {
    let mut sheet = board();
    let object = shape(&mut sheet, 0.0, 0.0, "Shape");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![object];
    h.state_mut().view.host_handles_clipboard = true;
    let before = h.state().doc.workbook().clone();
    for event in [
        egui::Event::Copy,
        egui::Event::Cut,
        egui::Event::Paste("external text".into()),
    ] {
        h.event(event);
        h.run_steps(1);
    }
    assert_eq!(
        h.state().clipboard_requests,
        vec![
            Action::Copy,
            Action::Cut,
            Action::Paste(Some("external text".into()))
        ]
    );
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().view.clipboard_out.is_none());
}

#[test]
fn host_clipboard_hook_does_not_intercept_a_focused_label_editor() {
    let mut sheet = board();
    let object = shape(&mut sheet, 0.0, 0.0, "Shape");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.host_handles_clipboard = true;
        assert!(state.view.begin_board_label(&state.doc, object));
    }
    h.run_steps(2);
    h.event(egui::Event::Copy);
    h.run_steps(1);
    assert!(h.state().clipboard_requests.is_empty());
    assert!(h.state().view.editing_board_object().is_some());
}

#[test]
fn board_duplicate_does_not_replace_clipboard_and_can_cross_views() {
    let mut sheet = board();
    let id = shape(&mut sheet, 100.0, 0.0, "Shape");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![id];
    let before = h.state().doc.workbook().clone();
    let payload = {
        let state = h.state_mut();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let payload = state.view.board_clipboard().unwrap().clone();
        assert!(state.view.clipboard_out.take().is_some());
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Duplicate).unwrap());
        assert_eq!(state.view.board_clipboard(), Some(&payload));
        assert!(state.view.clipboard_out.is_none());
        assert_ne!(state.view.board_selection[0], id);
        assert!(state.doc.undo());
        assert_eq!(state.doc.workbook(), &before);
        payload
    };
    let mut target = harness(board());
    let encoded = thinoda_core::clipboard::encode_board_payload(&payload).unwrap();
    target.state_mut().view.set_board_clipboard(Some(payload));
    target.state_mut().view.reset();
    {
        let state = target.state_mut();
        assert!(state.view.board_clipboard().is_some());
        state.view.invalidate_clipboard();
        assert!(
            state
                .view
                .paste_encoded_board(&mut state.doc, &encoded)
                .unwrap()
        );
        assert_eq!(state.view.board_selection.len(), 1);
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
        assert_eq!(state.doc.sheet().canvas.objects[0].label(), "Shape");
        assert!(state.doc.undo());
        assert!(state.doc.sheet().canvas.objects.is_empty());
    }
}

#[test]
fn hidden_board_plain_text_paste_creates_floating_roots_and_is_undoable() {
    let mut sheet = board();
    let shape = shape(&mut sheet, 0.0, 0.0, "Shape");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![shape];
    let before = h.state().doc.workbook().clone();
    {
        let state = h.state_mut();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert!(
            apply_action(
                &mut state.doc,
                &mut state.view,
                Action::Paste(Some("New root\n\tChild\nOther root".into()))
            )
            .unwrap()
        );
        let roots = &state.view.selection;
        assert_eq!(roots.len(), 2);
        assert!(roots.iter().all(|id| state.doc.sheet().is_floating(*id)));
        assert_eq!(state.doc.sheet().topic(roots[0]).unwrap().title, "New root");
        let child = state.doc.sheet().children(roots[0])[0];
        assert_eq!(state.doc.sheet().topic(child).unwrap().title, "Child");
        assert_eq!(
            state.doc.sheet().topic(roots[1]).unwrap().title,
            "Other root"
        );
        assert!(state.view.board_clipboard().is_none());
        assert!(
            state
                .doc
                .sheet()
                .children(state.doc.sheet().root)
                .is_empty()
        );
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
        assert!(state.doc.undo());
        assert_eq!(state.doc.workbook(), &before);
    }
}

#[test]
fn board_clipboard_copy_event_rich_paste_and_duplicate_shortcut_work() {
    let mut sheet = board();
    let id = shape(&mut sheet, 0.0, 0.0, "Shape");
    let mut h = harness(sheet);
    let center = point(&h, Vec2::ZERO);
    click(&mut h, center, Modifiers::NONE);
    let before = h.state().doc.workbook().clone();
    h.event(egui::Event::Copy);
    h.run_steps(2);
    let encoded =
        thinoda_core::clipboard::encode_board_payload(h.state().view.board_clipboard().unwrap())
            .unwrap();
    {
        let state = h.state_mut();
        assert!(
            state
                .view
                .paste_encoded_board(&mut state.doc, &encoded)
                .unwrap()
        );
    }
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 2);
    assert_eq!(h.state().view.board_selection.len(), 1);
    assert_ne!(h.state().view.board_selection[0], id);
    h.key_press_modifiers(Modifiers::COMMAND, Key::D);
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 3);
    assert!(h.state_mut().doc.undo());
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn unverified_identical_text_never_reuses_a_stale_board_payload() {
    let mut sheet = board();
    let shape = shape(&mut sheet, 0.0, 0.0, "Identical text");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.board_selection = vec![shape];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let external_text = state.view.board_clipboard().unwrap().text.clone();
        assert!(
            apply_action(
                &mut state.doc,
                &mut state.view,
                Action::Paste(Some(external_text))
            )
            .unwrap()
        );
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
        assert_eq!(state.view.selection.len(), 1);
        assert_eq!(
            state
                .doc
                .sheet()
                .topic(state.view.selection[0])
                .unwrap()
                .title,
            "Identical text"
        );
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.clipboard_out.is_none());
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Paste(None)).unwrap());
    }
}

#[test]
fn plain_text_with_a_board_prefix_is_pasted_as_external_text() {
    let mut h = harness(board());
    let text = "THINODA-BOARD-CLIPBOARD-1\n{not a board payload";
    {
        let state = h.state_mut();
        assert!(
            apply_action(
                &mut state.doc,
                &mut state.view,
                Action::Paste(Some(text.into()))
            )
            .unwrap()
        );
        assert_eq!(state.view.selection.len(), 2);
        assert_eq!(
            state
                .doc
                .sheet()
                .topic(state.view.selection[0])
                .unwrap()
                .title,
            "THINODA-BOARD-CLIPBOARD-1"
        );
        assert_eq!(
            state
                .doc
                .sheet()
                .topic(state.view.selection[1])
                .unwrap()
                .title,
            "{not a board payload"
        );
    }
}

#[test]
fn central_map_plain_text_paste_does_not_restore_stale_board_selection() {
    let mut sheet = Sheet::new("Map", "Root");
    let root = sheet.root;
    let object = shape(&mut sheet, 0.0, 0.0, "Identical text");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.board_selection = vec![object];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let text = state.view.board_clipboard().unwrap().text.clone();
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Paste(Some(text))).unwrap());
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.board_selection.is_empty());
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
        assert_eq!(state.doc.sheet().children(root), state.view.selection);
        assert_eq!(
            state
                .doc
                .sheet()
                .topic(state.view.selection[0])
                .unwrap()
                .title,
            "Identical text"
        );
    }
}

#[test]
fn identical_external_text_does_not_reuse_legacy_topic_content() {
    let mut sheet = Sheet::new("Map", "Root");
    let root = sheet.root;
    let original = sheet.add_child(root, None, "Same text");
    sheet.topic_mut(original).unwrap().style.bold = Some(true);
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.select_only(original);
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let external_text = state.view.clipboard.as_ref().unwrap().text.clone();
        state.view.select_only(root);
        assert!(
            apply_action(
                &mut state.doc,
                &mut state.view,
                Action::Paste(Some(external_text))
            )
            .unwrap()
        );
        assert!(state.view.clipboard.is_none());
        assert_eq!(state.view.selection.len(), 1);
        let pasted = state.doc.sheet().topic(state.view.selection[0]).unwrap();
        assert_eq!(pasted.title, "Same text");
        assert_eq!(pasted.style.bold, None);
    }
}

#[test]
fn invalid_encoded_board_payload_rejects_without_reusing_old_content() {
    let mut sheet = board();
    let shape = shape(&mut sheet, 0.0, 0.0, "Shape");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.board_selection = vec![shape];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        let before = state.doc.workbook().clone();
        assert!(
            state
                .view
                .paste_encoded_board(&mut state.doc, "THINODA-BOARD-CLIPBOARD-1\n{")
                .is_err()
        );
        assert_eq!(state.doc.workbook(), &before);
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.clipboard.is_none());
        assert!(state.view.clipboard_out.is_none());
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Paste(None)).unwrap());
    }
}

#[test]
fn invalid_board_payload_does_not_commit_a_pending_title_draft() {
    let mut sheet = board();
    let shape = shape(&mut sheet, 0.0, 0.0, "Shape");
    let topic = sheet.add_floating("Original", Vec2::new(200.0, 0.0));
    let mut h = harness(sheet);
    let state = h.state_mut();
    state.view.board_selection = vec![shape];
    assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
    let mut payload = state.view.board_clipboard().unwrap().clone();
    payload.text.clear();
    state
        .view
        .begin_edit_with(state.doc.sheet(), topic, "Draft");
    let before = state.doc.workbook().clone();

    assert!(
        state
            .view
            .paste_board_payload(&mut state.doc, payload)
            .is_err()
    );
    assert_eq!(state.doc.workbook(), &before);
    assert_eq!(state.view.editing_text(), Some("Draft"));
    assert!(state.view.board_clipboard().is_none());
}

#[test]
fn external_clipboard_change_invalidates_internal_and_pending_content() {
    let mut sheet = board();
    let object = shape(&mut sheet, 0.0, 0.0, "Board item");
    let mut board_view = harness(sheet);
    {
        let state = board_view.state_mut();
        state.view.board_selection = vec![object];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert!(state.view.board_clipboard().is_some());
        assert!(state.view.clipboard_out.is_some());
        state.view.invalidate_clipboard();
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.clipboard.is_none());
        assert!(state.view.clipboard_out.is_none());
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Paste(None)).unwrap());
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
    }

    let mut sheet = Sheet::new("Map", "Root");
    let root = sheet.root;
    let child = sheet.add_child(root, None, "Map topic");
    let mut map_view = harness(sheet);
    {
        let state = map_view.state_mut();
        state.view.select_only(child);
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert!(state.view.clipboard.is_some());
        assert!(state.view.clipboard_out.is_some());
        state.view.invalidate_clipboard();
        assert!(state.view.clipboard.is_none());
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.clipboard_out.is_none());
        state.view.select_only(root);
        assert!(!apply_action(&mut state.doc, &mut state.view, Action::Paste(None)).unwrap());
        assert_eq!(state.doc.sheet().children(root), [child]);
    }
}

#[test]
fn central_map_copy_replaces_stale_board_clipboard_and_stays_legacy() {
    let mut sheet = Sheet::new("Map", "Root");
    let root = sheet.root;
    let child = sheet.add_child(root, None, "Map topic");
    let object = shape(&mut sheet, 250.0, 100.0, "Shape");
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.board_selection = vec![object];
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert!(state.view.board_clipboard().is_some());
        state.view.select_only(child);
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Copy).unwrap());
        assert!(state.view.board_clipboard().is_none());
        assert!(state.view.clipboard.is_some());
        let text = state.view.clipboard_out.take();
        state.view.select_only(root);
        assert!(apply_action(&mut state.doc, &mut state.view, Action::Paste(text)).unwrap());
        let children = state.doc.sheet().children(root);
        assert_eq!(children.len(), 2);
        assert_eq!(
            state.doc.sheet().topic(children[1]).unwrap().title,
            "Map topic"
        );
        assert_eq!(state.doc.sheet().canvas.objects.len(), 1);
    }
}

#[test]
fn localized_generated_names_and_hidden_tree_navigation() {
    let mut sheet = board();
    let root = sheet.add_floating("Tree", Vec2::new(-200.0, 0.0));
    let child = sheet.add_child(root, None, "Child");
    let object = shape(&mut sheet, 250.0, 0.0, "");
    let mut h = harness(sheet);
    h.state_mut()
        .view
        .board_labels
        .shape_names
        .insert(ShapeKind::Rectangle, "Localized rectangle".into());
    h.run_steps(2);
    assert!(h.query_by_label("Localized rectangle").is_some());
    h.get_by_label("Localized rectangle").focus();
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![object]);
    let layout = {
        let state = h.state_mut();
        state.view.layout_for(&state.doc)
    };
    let child_center = layout.rect(child).unwrap().center();
    let root_center = layout.rect(root).unwrap().center();
    let direction = if root_center.x < child_center.x {
        Key::ArrowLeft
    } else {
        Key::ArrowRight
    };
    let child_point = point(&h, child_center);
    click(&mut h, child_point, Modifiers::NONE);
    assert_eq!(h.state().view.selection, vec![child]);
    h.key_press(direction);
    h.run_steps(2);
    assert_eq!(h.state().view.selection, vec![root]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_tab_order_reaches_frames_objects_and_their_controls() {
    let mut sheet = board();
    let frame = sheet
        .create_board_frame(
            "Area",
            thinoda_core::Rect::from_min_size(Vec2::new(-300.0, -250.0), Vec2::new(600.0, 500.0)),
        )
        .unwrap();
    let first = shape(&mut sheet, -100.0, -100.0, "First");
    let second = shape(&mut sheet, 100.0, 120.0, "Second");
    let mut h = harness(sheet);
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert_eq!(
        h.state().view.selected_object,
        Some(ObjectSelection::Zone(frame))
    );
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![first]);
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Resize board item").is_focused());
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Rotate board item").is_focused());
    for label in [
        "Add connected shape above",
        "Add connected shape to the right",
        "Add connected shape below",
        "Add connected shape to the left",
    ] {
        h.key_press(Key::Tab);
        h.run_steps(2);
        assert!(h.get_by_label(label).is_focused(), "{label}");
    }
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert_eq!(h.state().view.board_selection, vec![second]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn focusing_group_member_updates_later_accessible_labels_in_same_frame() {
    let mut sheet = board();
    let focused = shape(&mut sheet, -200.0, -180.0, "Group focus");
    let peer = shape(&mut sheet, 0.0, 120.0, "Group peer");
    let previous = shape(&mut sheet, 250.0, 200.0, "Previous");
    let card = sheet
        .add_card(
            "Group card",
            Vec2::new(-200.0, 40.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    sheet
        .group_board_members(&[
            BoardMember::Object(focused),
            BoardMember::Object(peer),
            BoardMember::Card(card),
        ])
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![previous];
    h.run_steps(2);

    h.get_by_label("Rectangle: Group focus").focus();
    h.run_steps(1);

    assert_eq!(h.state().view.selection, vec![card]);
    assert!(h.state().view.board_selection.contains(&focused));
    assert!(h.state().view.board_selection.contains(&peer));
    assert!(!h.state().view.board_selection.contains(&previous));
    assert!(
        h.query_by_label("Sticky note: Group card, Selected")
            .is_some()
    );
    assert!(
        h.query_by_label("Rectangle: Group peer, Selected")
            .is_some()
    );
    assert!(h.query_by_label("Rectangle: Previous").is_some());
}

#[test]
fn keyboard_tab_can_leave_board_in_both_directions() {
    let mut sheet = board();
    shape(&mut sheet, -100.0, 0.0, "First");
    shape(&mut sheet, 100.0, 0.0, "Last");
    let mut doc = Document::new(Workbook::new(sheet));
    doc.mark_saved();
    let mut h = Harness::builder()
        .with_size(vec2(1200.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, state: &mut State| {
                let _ = ui.button("Before board");
                ui.allocate_ui(vec2(1000.0, 700.0), |ui| {
                    if let Some(error) = MapCanvas::show(ui, &mut state.doc, &mut state.view).error
                    {
                        state.errors.push(error);
                    }
                });
                let _ = ui.button("After board");
            },
            State {
                doc,
                view: MapView {
                    show_add_controls: false,
                    ..Default::default()
                },
                errors: Vec::new(),
                clipboard_requests: Vec::new(),
                open_links: Vec::new(),
            },
        );
    h.run_steps(3);

    h.get_by_label("Rectangle: First").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_label("Before board").is_focused());

    h.get_by_label("Rectangle: Last").focus();
    h.run_steps(2);
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Resize board item").is_focused());
    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(h.get_by_label("Rotate board item").is_focused());
    for _ in 0..4 {
        h.key_press(Key::Tab);
        h.run_steps(2);
    }
    assert!(
        h.get_by_label("Add connected shape to the left")
            .is_focused()
    );
    h.key_press(Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_label("After board").is_focused());

    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_label("Rectangle: Last, Selected").is_focused());
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run_steps(2);
    assert!(
        h.get_by_label("Add connected shape to the left")
            .is_focused()
    );
    assert_eq!(
        h.state().view.board_selection,
        vec![h.state().doc.sheet().canvas.objects[0].id]
    );

    {
        let state = h.state_mut();
        state.doc.replace(Workbook::new(board()));
        state.view.reset();
        state.view.set_board_tool(BoardTool::Sticky);
    }
    h.run_steps(3);
    h.get_by_label("Mind map canvas").focus();
    h.run_steps(2);
    h.key_press(Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_label("After board").is_focused());
    h.get_by_label("Mind map canvas").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_label("Before board").is_focused());
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn keyboard_group_lock_ungroup_and_hand_pan() {
    let mut sheet = board();
    let first = shape(&mut sheet, -150.0, 0.0, "First");
    let second = shape(&mut sheet, 150.0, 0.0, "Second");
    let mut h = harness(sheet);
    let start = point(&h, Vec2::new(-150.0, 0.0));
    let end = point(&h, Vec2::new(150.0, 0.0));
    click(&mut h, start, Modifiers::NONE);
    click(&mut h, end, Modifiers::SHIFT);
    assert_eq!(h.state().view.board_selection, vec![first, second]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::G);
    h.run_steps(2);
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(first)
            .unwrap()
            .group
            .is_some()
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(2);
    assert!(h.state().doc.sheet().canvas.is_locked(first));
    assert!(h.state().doc.sheet().canvas.is_locked(second));
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(2);
    assert!(!h.state().doc.sheet().canvas.is_locked(first));
    h.key_press_modifiers(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::G);
    h.run_steps(2);
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(first)
            .unwrap()
            .group
            .is_none()
    );
    assert!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(second)
            .unwrap()
            .group
            .is_none()
    );

    set_tool(&mut h, BoardTool::Hand);
    let before = h.state().doc.workbook().clone();
    let offset = h.state().view.offset;
    let start = point(&h, Vec2::new(0.0, 200.0));
    let end = start + vec2(80.0, -30.0);
    drag(&mut h, start, end);
    finish_drag(&mut h, end);
    assert_eq!(h.state().view.offset, offset + vec2(80.0, -30.0));
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn connector_ends(sheet: &Sheet, id: CanvasObjectId) -> (Endpoint, Endpoint) {
    let CanvasObjectKind::Connector(connector) = &sheet.canvas.object(id).unwrap().kind else {
        panic!("not a connector");
    };
    (connector.from, connector.to)
}

fn connectors(sheet: &Sheet) -> Vec<CanvasObjectId> {
    sheet
        .canvas
        .objects
        .iter()
        .filter(|object| object.is_connector())
        .map(|object| object.id)
        .collect()
}

/// Selects the shape at `at` and waits out the double-click window.
fn select_shape_at(h: &mut Harness<'_, State>, at: Vec2) {
    let target = point(h, at);
    click(h, target, Modifiers::NONE);
    h.run_steps(30);
}

fn arrow_center(h: &Harness<'_, State>, label: &str) -> Pos2 {
    h.get_by_label(label).rect().center()
}

#[test]
fn direction_arrow_click_chains_a_connected_clone_in_one_undo() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    assert_eq!(h.state().view.board_selection, vec![source]);
    let before = h.state().doc.workbook().clone();

    let arrow = arrow_center(&h, "Add connected shape to the right");
    click(&mut h, arrow, Modifiers::NONE);

    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 3);
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    assert_ne!(clone, source);
    let object = sheet.canvas.object(clone).unwrap();
    assert_eq!(object.rect.center(), Vec2::new(200.0, 0.0));
    let CanvasObjectKind::Shape { label, shape, .. } = &object.kind else {
        panic!("clone is not a shape");
    };
    assert!(label.is_empty());
    assert_eq!(*shape, ShapeKind::Rectangle);
    let edges = connectors(&sheet);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(clone))
    );
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn direction_arrow_click_connects_to_a_neighbour_without_cloning() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let neighbour = shape(&mut sheet, 200.0, 0.0, "Neighbour");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);

    let arrow = arrow_center(&h, "Add connected shape to the right");
    click(&mut h, arrow, Modifiers::NONE);

    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 3);
    let edges = connectors(&sheet);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(neighbour))
    );
    assert_eq!(h.state().view.board_selection, vec![neighbour]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn direction_arrow_clone_skips_occupied_positions() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Source");
    // Blocks the first slot without being the neighbour hit at its centre.
    let mut blocker = CanvasObject::shape(
        ShapeKind::Rectangle,
        thinoda_core::Rect::from_center_size(Vec2::new(200.0, 60.0), Vec2::new(40.0, 40.0)),
    );
    blocker.locked = true;
    sheet.add_canvas_object(blocker).unwrap();
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);

    let arrow = arrow_center(&h, "Add connected shape to the right");
    click(&mut h, arrow, Modifiers::NONE);

    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let sheet = h.state().doc.sheet();
    assert_eq!(
        sheet.canvas.object(clone).unwrap().rect.center(),
        Vec2::new(400.0, 0.0)
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn direction_arrow_modifiers_clone_only_or_connect_only() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();

    let arrow = arrow_center(&h, "Add connected shape below");
    assert!(
        h.get_by_label("Add connected shape below")
            .accesskit_node()
            .description()
            .unwrap()
            .contains("Alt+Shift")
    );
    click(&mut h, arrow, Modifiers::COMMAND);
    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 2);
    assert!(connectors(&sheet).is_empty());
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    assert_eq!(
        sheet.canvas.object(clone).unwrap().rect.center(),
        Vec2::new(0.0, 160.0)
    );
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(30);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape below");
    click(&mut h, arrow, Modifiers::SHIFT);
    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 2);
    let edges = connectors(&sheet);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (
            Endpoint::Object(source),
            Endpoint::Point(Vec2::new(0.0, 120.0))
        )
    );
    assert_eq!(h.state().view.board_selection, vec![edges[0]]);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn direction_arrow_drag_connects_shapes_free_points_and_ctrl_clones() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let target = shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();

    let arrow = arrow_center(&h, "Add connected shape to the right");
    let end = point(&h, Vec2::new(300.0, 250.0));
    drag(&mut h, arrow, end);
    finish_drag(&mut h, end);
    let sheet = h.state().doc.sheet().clone();
    let edges = connectors(&sheet);
    assert_eq!(edges.len(), 1);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(target))
    );
    assert_eq!(h.state().view.board_selection, vec![edges[0]]);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(30);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape to the right");
    let empty = point(&h, Vec2::new(320.0, -260.0));
    drag(&mut h, arrow, empty);
    finish_drag(&mut h, empty);
    let sheet = h.state().doc.sheet().clone();
    let edges = connectors(&sheet);
    assert_eq!(sheet.canvas.objects.len(), 3);
    let (from, to) = connector_ends(&sheet, edges[0]);
    assert_eq!(from, Endpoint::Object(source));
    assert!(matches!(to, Endpoint::Point(_)), "{to:?}");
    assert!(h.state_mut().doc.undo());

    h.run_steps(30);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape to the right");
    h.event(egui::Event::ModifiersChanged(Modifiers::COMMAND));
    drag(&mut h, arrow, empty);
    h.event(egui::Event::PointerButton {
        pos: empty,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::COMMAND,
    });
    h.run_steps(1);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 4);
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let center = sheet.canvas.object(clone).unwrap().rect.center();
    assert!(
        (center - Vec2::new(320.0, -260.0)).length() < 20.0,
        "{center:?}"
    );
    let edges = connectors(&sheet);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(clone))
    );
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn dragging_from_a_shape_outline_draws_a_connector_and_the_body_still_moves() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let target = shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    let before = h.state().doc.workbook().clone();

    // Just outside the right edge (x = 60), beyond the body's hit tolerance.
    let band = point(&h, Vec2::new(67.0, 0.0));
    h.hover_at(band);
    h.run_steps(2);
    assert_eq!(h.state().view.board_input.outline_hover, Some(source));
    let end = point(&h, Vec2::new(300.0, 250.0));
    drag(&mut h, band, end);
    assert_eq!(h.state().doc.workbook(), &before);
    finish_drag(&mut h, end);
    let sheet = h.state().doc.sheet().clone();
    let edges = connectors(&sheet);
    assert_eq!(edges.len(), 1);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(target))
    );
    assert_eq!(h.state().view.board_selection, vec![edges[0]]);
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    h.run_steps(30);
    let empty = point(&h, Vec2::new(320.0, -260.0));
    drag(&mut h, band, empty);
    finish_drag(&mut h, empty);
    let sheet = h.state().doc.sheet().clone();
    let edges = connectors(&sheet);
    assert_eq!(sheet.canvas.objects.len(), 3);
    let (from, to) = connector_ends(&sheet, edges[0]);
    assert_eq!(from, Endpoint::Object(source));
    assert!(matches!(to, Endpoint::Point(_)), "{to:?}");
    assert!(h.state_mut().doc.undo());

    // Inside the body a drag still moves the shape.
    h.run_steps(30);
    let body = point(&h, Vec2::new(30.0, 0.0));
    drag(&mut h, body, body + vec2(50.0, 0.0));
    finish_drag(&mut h, body + vec2(50.0, 0.0));
    let sheet = h.state().doc.sheet();
    assert!(connectors(sheet).is_empty());
    assert_eq!(
        sheet.canvas.object(source).unwrap().rect.center(),
        Vec2::new(50.0, 0.0)
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn outline_drag_onto_a_connector_attaches_edge_to_edge() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let left = shape(&mut sheet, -300.0, 300.0, "Left");
    let right = shape(&mut sheet, 300.0, 300.0, "Right");
    let edge = sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Object(left),
            Endpoint::Object(right),
        )))
        .unwrap();
    let mut h = harness(sheet);

    // Below the bottom edge (y = 40), then onto the middle of the edge.
    let band = point(&h, Vec2::new(0.0, 47.0));
    let end = point(&h, Vec2::new(0.0, 300.0));
    drag(&mut h, band, end);
    finish_drag(&mut h, end);
    let sheet = h.state().doc.sheet().clone();
    let added: Vec<_> = connectors(&sheet)
        .into_iter()
        .filter(|id| *id != edge)
        .collect();
    let [added] = added[..] else {
        panic!("expected one new connector");
    };
    assert_eq!(
        connector_ends(&sheet, added),
        (Endpoint::Object(source), Endpoint::Object(edge))
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn armed_shapes_treat_the_outline_band_as_content() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    set_tool(&mut h, BoardTool::Shape(ShapeKind::Ellipse));
    let band = point(&h, Vec2::new(67.0, 0.0));
    h.hover_at(band);
    h.run_steps(2);
    assert!(h.state().view.board_input.armed_hover);
    assert_eq!(h.state().view.board_input.ghost, None);
    assert_eq!(h.state().view.board_input.outline_hover, Some(source));
    click(&mut h, band, Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 1);

    let end = point(&h, Vec2::new(300.0, 0.0));
    h.run_steps(30);
    drag(&mut h, band, end);
    finish_drag(&mut h, end);
    let sheet = h.state().doc.sheet();
    let edges = connectors(sheet);
    assert_eq!(edges.len(), 1);
    assert_eq!(connector_ends(sheet, edges[0]).0, Endpoint::Object(source));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn direction_arrow_keyboard_and_touch_activation() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    h.get_by_label("Add connected shape below").focus();
    h.run_steps(2);
    assert!(h.get_by_label("Add connected shape below").is_focused());
    h.key_press(Key::Enter);
    h.run_steps(2);
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let sheet = h.state().doc.sheet().clone();
    assert_eq!(
        sheet.canvas.object(clone).unwrap().rect.center(),
        Vec2::new(0.0, 160.0)
    );
    assert_eq!(
        connector_ends(&sheet, connectors(&sheet)[0]),
        (Endpoint::Object(source), Endpoint::Object(clone))
    );
    // Focus follows the new shape so Enter can keep chaining.
    let focused = h
        .query_all_by_label("Add connected shape below")
        .find(|node| node.is_focused())
        .expect("focused arrow");
    assert!(focused.rect().center().y > point(&h, Vec2::new(0.0, 200.0)).y);
    // Leave the source so only the selection keeps its arrows.
    h.hover_at(point(&h, Vec2::new(-500.0, -400.0)));
    h.run_steps(3);
    assert!(h.get_by_label("Add connected shape below").is_focused());
    h.key_press(Key::Enter);
    h.run_steps(2);
    let [second] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    assert_eq!(
        h.state()
            .doc
            .sheet()
            .canvas
            .object(second)
            .unwrap()
            .rect
            .center(),
        Vec2::new(0.0, 320.0)
    );

    h.run_steps(30);
    let arrow = arrow_center(&h, "Add connected shape to the left");
    tap(&mut h, arrow);
    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 7);
    let [left] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    assert_eq!(
        sheet.canvas.object(left).unwrap().rect.center(),
        Vec2::new(-200.0, 320.0)
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn hover_arrows_show_on_eligible_unselected_shapes() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Plain");
    let locked = shape(&mut sheet, 400.0, 0.0, "Locked");
    sheet.canvas.object_mut(locked).unwrap().locked = true;
    let first = shape(&mut sheet, 0.0, 300.0, "Grouped A");
    let second = shape(&mut sheet, 200.0, 300.0, "Grouped B");
    sheet.group_canvas_objects(&[first, second]).unwrap();
    let mut tiny = CanvasObject::shape(
        ShapeKind::Ellipse,
        thinoda_core::Rect::from_center_size(Vec2::new(-300.0, 0.0), Vec2::new(20.0, 20.0)),
    );
    tiny.alt_text = "Tiny".into();
    sheet.add_canvas_object(tiny).unwrap();
    let mut h = harness(sheet);
    let label = "Add connected shape to the right";

    for at in [
        Vec2::new(400.0, 0.0),
        Vec2::new(0.0, 300.0),
        Vec2::new(-300.0, 0.0),
    ] {
        let target = point(&h, at);
        h.hover_at(target);
        h.run_steps(3);
        assert!(h.query_by_label(label).is_none(), "{at:?}");
    }

    let plain = point(&h, Vec2::ZERO);
    h.hover_at(plain);
    h.run_steps(3);
    assert!(h.state().view.board_selection.is_empty());
    let arrow = arrow_center(&h, label);
    // Moving towards the arrow keeps it visible.
    h.hover_at(arrow);
    h.run_steps(3);
    assert!(h.query_by_label(label).is_some());
    click(&mut h, arrow, Modifiers::NONE);
    assert_eq!(h.state().doc.sheet().canvas.objects.len(), 7);
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));

    // The hovered source and the selected clone both show arrows until the pointer leaves.
    assert_eq!(h.query_all_by_label("Add connected shape above").count(), 2);
    h.hover_at(point(&h, Vec2::new(0.0, -400.0)));
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Add connected shape above").count(), 1);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn tile_open(h: &Harness<'_, State>) -> bool {
    h.query_by_label("Diamond").is_some()
}

#[test]
fn quick_picker_opens_on_arrow_hover_and_inserts_the_chosen_shape() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();

    let arrow = arrow_center(&h, "Add connected shape to the right");
    h.hover_at(arrow);
    h.run_steps(10);
    assert!(!tile_open(&h), "the picker waits for the pointer to rest");
    h.run_steps(40);
    assert!(tile_open(&h));
    // The source's own kind comes first.
    assert!(h.query_by_label("Rectangle").is_some());

    // Leaving both the arrow and the picker closes it without editing.
    h.hover_at(point(&h, Vec2::new(-500.0, -400.0)));
    h.run_steps(3);
    assert!(!tile_open(&h));
    assert_eq!(h.state().doc.workbook(), &before);

    h.hover_at(arrow);
    h.run_steps(50);
    assert!(tile_open(&h));
    let tile = h.get_by_label("Diamond").rect().center();
    h.hover_at(tile);
    h.run_steps(3);
    assert!(tile_open(&h), "moving into the picker keeps it open");
    assert_eq!(
        h.state().view.board_input.quick.as_ref().unwrap().preview,
        Some(ShapeKind::Diamond)
    );
    click(&mut h, tile, Modifiers::NONE);
    h.run_steps(2);
    assert!(!tile_open(&h));

    let sheet = h.state().doc.sheet().clone();
    assert_eq!(sheet.canvas.objects.len(), 3);
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let object = sheet.canvas.object(clone).unwrap();
    assert_eq!(object.rect.center(), Vec2::new(200.0, 0.0));
    let CanvasObjectKind::Shape { shape, label, .. } = &object.kind else {
        panic!("clone is not a shape");
    };
    assert_eq!(*shape, ShapeKind::Diamond);
    assert!(label.is_empty());
    assert_eq!(
        connector_ends(&sheet, connectors(&sheet)[0]),
        (Endpoint::Object(source), Endpoint::Object(clone))
    );
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn quick_shape_picker_preserves_rounding_only_for_the_same_kind() {
    use thinoda_core::{DrawioRectangleStencil, ShapeRounding};

    let rounding = ShapeRounding {
        radius: 25.0,
        stencil: DrawioRectangleStencil::Mockup,
        ..Default::default()
    };
    for (chosen, expected) in [("Rectangle", Some(rounding)), ("Diamond", None)] {
        let mut sheet = board();
        let source = shape(&mut sheet, 0.0, 0.0, "Source");
        sheet.canvas.object_mut(source).unwrap().rounding = Some(rounding);
        let mut h = harness(sheet);
        select_shape_at(&mut h, Vec2::ZERO);
        let before = h.state().doc.workbook().clone();
        let arrow = arrow_center(&h, "Add connected shape to the right");
        h.hover_at(arrow);
        h.run_steps(50);
        let tile = h.get_by_label(chosen).rect().center();
        h.hover_at(tile);
        h.run_steps(3);
        click(&mut h, tile, Modifiers::NONE);
        h.run_steps(2);
        let [clone] = h.state().view.board_selection[..] else {
            panic!("expected one selected shape");
        };
        assert_eq!(
            h.state().doc.sheet().canvas.object(clone).unwrap().rounding,
            expected,
            "{chosen}"
        );
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn quick_shape_picker_preserves_rectangle_sides_only_for_the_same_kind() {
    use thinoda_core::RectangleSides;

    let sides = RectangleSides {
        top: false,
        right: true,
        bottom: true,
        left: false,
    };
    for (chosen, expected) in [("Rectangle", Some(sides)), ("Diamond", None)] {
        let mut sheet = board();
        let source = shape(&mut sheet, 0.0, 0.0, "Source");
        sheet.canvas.object_mut(source).unwrap().rectangle_sides = Some(sides);
        let mut h = harness(sheet);
        select_shape_at(&mut h, Vec2::ZERO);
        let before = h.state().doc.workbook().clone();
        let arrow = arrow_center(&h, "Add connected shape to the right");
        h.hover_at(arrow);
        h.run_steps(50);
        let tile = h.get_by_label(chosen).rect().center();
        h.hover_at(tile);
        h.run_steps(3);
        click(&mut h, tile, Modifiers::NONE);
        h.run_steps(2);
        let [clone] = h.state().view.board_selection[..] else {
            panic!("expected one selected shape");
        };
        assert_eq!(
            h.state()
                .doc
                .sheet()
                .canvas
                .object(clone)
                .unwrap()
                .rectangle_sides,
            expected,
            "{chosen}"
        );
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn quick_shape_picker_preserves_double_ellipse_inset_only_for_the_same_kind() {
    for (chosen, expected) in [("Double ellipse", Some(8.5)), ("Diamond", None)] {
        let mut sheet = board();
        let mut object = CanvasObject::shape(
            ShapeKind::DoubleEllipse,
            thinoda_core::Rect::from_center_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        object.double_ellipse_margin = Some(8.5);
        sheet.add_canvas_object(object).unwrap();
        let mut h = harness(sheet);
        select_shape_at(&mut h, Vec2::ZERO);
        let before = h.state().doc.workbook().clone();
        let arrow = arrow_center(&h, "Add connected shape to the right");
        h.hover_at(arrow);
        h.run_steps(50);
        let tile = h.get_by_label(chosen).rect().center();
        h.hover_at(tile);
        h.run_steps(3);
        click(&mut h, tile, Modifiers::NONE);
        h.run_steps(2);
        let [clone] = h.state().view.board_selection[..] else {
            panic!("expected one selected shape");
        };
        assert_eq!(
            h.state()
                .doc
                .sheet()
                .canvas
                .object(clone)
                .unwrap()
                .double_ellipse_margin,
            expected,
            "{chosen}"
        );
        assert!(h.state_mut().doc.undo());
        assert_eq!(h.state().doc.workbook(), &before);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}

#[test]
fn quick_picker_opens_on_press_and_hold_without_clicking_the_arrow() {
    let mut sheet = board();
    shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();

    let arrow = arrow_center(&h, "Add connected shape below");
    h.hover_at(arrow);
    h.event(egui::Event::PointerButton {
        pos: arrow,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(45);
    assert!(tile_open(&h));
    h.event(egui::Event::PointerButton {
        pos: arrow,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
    assert!(tile_open(&h), "releasing the hold keeps the picker open");
    assert_eq!(h.state().doc.workbook(), &before);

    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!tile_open(&h));
    assert_eq!(h.state().doc.workbook(), &before);
    assert_eq!(h.state().view.board_selection.len(), 1);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn quick_picker_keyboard_navigation_inserts_and_escape_refocuses_the_arrow() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    // Keep the pointer away so only the keyboard drives the picker.
    h.hover_at(point(&h, Vec2::new(-500.0, -400.0)));
    h.run_steps(3);
    let before = h.state().doc.workbook().clone();
    let label = "Add connected shape below";

    h.get_by_label(label).focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    h.run_steps(3);
    assert!(tile_open(&h));
    assert!(h.get_by_label("Rectangle").is_focused());
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!tile_open(&h));
    assert!(h.get_by_label(label).is_focused());
    assert_eq!(h.state().doc.workbook(), &before);

    h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    h.run_steps(3);
    for _ in 0..2 {
        h.key_press(Key::ArrowRight);
        h.run_steps(2);
    }
    assert!(h.get_by_label("Ellipse").is_focused());
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    assert!(h.get_by_label("Cylinder").is_focused());
    h.key_press(Key::ArrowUp);
    h.run_steps(2);
    assert!(h.get_by_label("Ellipse").is_focused());
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(!tile_open(&h));

    let sheet = h.state().doc.sheet().clone();
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let object = sheet.canvas.object(clone).unwrap();
    assert_eq!(object.rect.center(), Vec2::new(0.0, 160.0));
    assert!(matches!(
        object.kind,
        CanvasObjectKind::Shape {
            shape: ShapeKind::Ellipse,
            ..
        }
    ));
    assert_eq!(
        connector_ends(&sheet, connectors(&sheet)[0]),
        (Endpoint::Object(source), Endpoint::Object(clone))
    );
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));
    // Focus follows the new shape's arrow, ready to chain.
    let focused = h
        .query_all_by_label(label)
        .find(|node| node.is_focused())
        .expect("focused arrow");
    assert!(focused.rect().center().y > point(&h, Vec2::new(0.0, 200.0)).y);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn quick_picker_outside_click_closes_without_acting_on_the_board() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);
    let before = h.state().doc.workbook().clone();
    h.get_by_label("Add connected shape above").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    h.run_steps(3);
    assert!(tile_open(&h));

    let outside = point(&h, Vec2::new(-400.0, 300.0));
    click(&mut h, outside, Modifiers::NONE);
    h.run_steps(3);
    assert!(!tile_open(&h));
    assert_eq!(h.state().view.board_selection, vec![source]);
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn quick_picker_keeps_its_arrow_clickable_and_draggable() {
    let mut sheet = board();
    let source = shape(&mut sheet, 0.0, 0.0, "Source");
    let target = shape(&mut sheet, 300.0, 250.0, "Target");
    let mut h = harness(sheet);
    select_shape_at(&mut h, Vec2::ZERO);

    let arrow = arrow_center(&h, "Add connected shape to the right");
    h.hover_at(arrow);
    h.run_steps(45);
    assert!(tile_open(&h));
    let end = point(&h, Vec2::new(300.0, 250.0));
    drag(&mut h, arrow, end);
    finish_drag(&mut h, end);
    assert!(!tile_open(&h));
    let sheet = h.state().doc.sheet().clone();
    let edges = connectors(&sheet);
    assert_eq!(edges.len(), 1);
    assert_eq!(
        connector_ends(&sheet, edges[0]),
        (Endpoint::Object(source), Endpoint::Object(target))
    );
    assert!(h.state_mut().doc.undo());

    h.run_steps(30);
    select_shape_at(&mut h, Vec2::ZERO);
    let arrow = arrow_center(&h, "Add connected shape above");
    h.hover_at(arrow);
    h.run_steps(45);
    assert!(tile_open(&h));
    click(&mut h, arrow, Modifiers::NONE);
    h.run_steps(3);
    assert!(!tile_open(&h));
    let [clone] = h.state().view.board_selection[..] else {
        panic!("expected one selected clone");
    };
    let object = h.state().doc.sheet().canvas.object(clone).unwrap();
    assert_eq!(object.rect.center(), Vec2::new(0.0, -160.0));
    assert_eq!(h.state().doc.undo_label(), Some("Add connected shape"));
    // Still resting on the clicked arrow does not reopen the picker.
    h.run_steps(60);
    assert!(!tile_open(&h));
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn link(
    sheet: &mut Sheet,
    from: CanvasObjectId,
    to: CanvasObjectId,
    bends: &[Vec2],
) -> CanvasObjectId {
    let mut connector = CanvasConnector::new(Endpoint::Object(from), Endpoint::Object(to));
    connector.waypoints = bends.to_vec().into();
    sheet
        .add_canvas_object(CanvasObject::connector(connector))
        .unwrap()
}

fn center_of(h: &Harness<'_, State>, id: CanvasObjectId) -> Vec2 {
    h.state()
        .doc
        .sheet()
        .canvas
        .object(id)
        .unwrap()
        .rect
        .center()
}

fn bends(h: &Harness<'_, State>, id: CanvasObjectId) -> usize {
    let CanvasObjectKind::Connector(connector) =
        &h.state().doc.sheet().canvas.object(id).unwrap().kind
    else {
        panic!("not a connector");
    };
    connector.waypoints.len()
}

fn lay_out(h: &mut Harness<'_, State>, kind: thinoda_core::graph_layout::GraphLayout) -> bool {
    let state = h.state_mut();
    let available = BoardAction::Layout(kind).available(&state.doc, &state.view);
    let applied =
        apply_board_action(&mut state.doc, &mut state.view, BoardAction::Layout(kind)).unwrap();
    assert_eq!(available, applied, "{kind:?}");
    applied
}

#[test]
fn automatic_layout_follows_connectors_resets_bends_and_undoes_once() {
    use thinoda_core::graph_layout::GraphLayout;
    let mut sheet = board();
    let root = shape(&mut sheet, 300.0, 300.0, "Root");
    let left = shape(&mut sheet, -400.0, 50.0, "Left");
    let right = shape(&mut sheet, 500.0, -200.0, "Right");
    let leaf = shape(&mut sheet, 0.0, 0.0, "Leaf");
    let pinned = shape(&mut sheet, 900.0, 900.0, "Pinned");
    let selected_edge = link(&mut sheet, root, left, &[]);
    let bent = link(&mut sheet, root, right, &[Vec2::new(700.0, 700.0)]);
    link(&mut sheet, left, leaf, &[]);
    let locked_edge = link(&mut sheet, right, leaf, &[Vec2::new(-900.0, -900.0)]);
    sheet
        .set_canvas_objects_locked(&[pinned, locked_edge], true)
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![leaf, right, selected_edge, root, left, pinned];
    let before = h.state().doc.workbook().clone();
    let pinned_center = center_of(&h, pinned);

    assert!(lay_out(&mut h, GraphLayout::TreeDown));
    let [root_c, left_c, right_c, leaf_c] = [root, left, right, leaf].map(|id| center_of(&h, id));
    assert!(left_c.y > root_c.y && right_c.y > root_c.y && leaf_c.y > left_c.y);
    assert!((root_c.x - (left_c.x + right_c.x) / 2.0).abs() < 0.5);
    assert_eq!(
        center_of(&h, pinned),
        pinned_center,
        "locked items are skipped like Align"
    );
    assert_eq!(bends(&h, bent), 0, "bends between moved items are reset");
    assert_eq!(
        bends(&h, locked_edge),
        1,
        "locked connectors keep their bends"
    );
    assert_eq!(h.state().doc.undo_label(), Some("Lay out board items"));
    assert!(h.state_mut().doc.undo());
    assert_eq!(h.state().doc.workbook(), &before);

    for kind in GraphLayout::ALL {
        assert!(lay_out(&mut h, kind), "{kind:?}");
        let rects: Vec<_> = [root, left, right, leaf]
            .map(|id| h.state().doc.sheet().canvas.object(id).unwrap().rect)
            .into();
        for (a, first) in rects.iter().enumerate() {
            for second in &rects[a + 1..] {
                assert!(!first.intersects(second), "{kind:?}");
            }
        }
        assert!(h.state_mut().doc.undo());
    }
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn automatic_layout_moves_groups_and_containers_rigidly() {
    use thinoda_core::graph_layout::GraphLayout;
    let mut sheet = board();
    let first = shape(&mut sheet, -300.0, 0.0, "First");
    let second = shape(&mut sheet, -100.0, 40.0, "Second");
    let single = shape(&mut sheet, 400.0, 400.0, "Single");
    sheet
        .group_board_members(&[BoardMember::Object(first), BoardMember::Object(second)])
        .unwrap();
    link(&mut sheet, single, second, &[]);
    let mut h = harness(sheet);
    // Selecting one member and a lone connector still yields two units.
    h.state_mut().view.board_selection = vec![first, single];
    let offset = center_of(&h, second) - center_of(&h, first);
    assert!(lay_out(&mut h, GraphLayout::FlowRight));
    assert_eq!(center_of(&h, second) - center_of(&h, first), offset);
    assert!(center_of(&h, single).x < center_of(&h, first).x.min(center_of(&h, second).x));

    let (sheet, [pool, _, _, child, _, outside, _]) = containment_board();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![child, pool];
    assert!(
        !BoardAction::Layout(GraphLayout::Circle).available(&h.state().doc, &h.state().view),
        "a container and its own child are one item"
    );
    h.state_mut().view.board_selection = vec![child, pool, outside];
    let inside = center_of(&h, child) - center_of(&h, pool);
    assert!(lay_out(&mut h, GraphLayout::Circle));
    assert_eq!(center_of(&h, child) - center_of(&h, pool), inside);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn automatic_layout_needs_two_items_besides_connectors() {
    use thinoda_core::graph_layout::GraphLayout;
    let mut sheet = board();
    let only = shape(&mut sheet, 0.0, 0.0, "Only");
    let other = shape(&mut sheet, 300.0, 0.0, "Other");
    let edge = link(&mut sheet, only, other, &[]);
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![only, edge];
    assert!(!lay_out(&mut h, GraphLayout::Organic));
    assert!(!h.state().doc.can_undo());
}

#[test]
fn automatic_layout_keeps_floating_branches_apart_with_their_subtopics() {
    use thinoda_core::graph_layout::GraphLayout;
    let mut sheet = Sheet::new("Map", "Root");
    let first = sheet.add_floating("First", Vec2::new(600.0, 0.0));
    for index in 0..3 {
        sheet.add_child(first, None, format!("Child {index}"));
    }
    let second = sheet.add_floating("Second", Vec2::new(640.0, 30.0));
    sheet
        .add_canvas_object(CanvasObject::connector(CanvasConnector::new(
            Endpoint::Topic(first),
            Endpoint::Topic(second),
        )))
        .unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![first, second];
    assert!(lay_out(&mut h, GraphLayout::TreeRight));
    let state = h.state_mut();
    let layout = state.view.layout_for(&state.doc);
    let scene = thinoda_core::build_scene(state.doc.sheet(), &layout);
    let branch = |root: TopicId| {
        state
            .doc
            .sheet()
            .subtree_ids(root)
            .into_iter()
            .filter_map(|id| scene.item(SceneId::Topic(id)).map(|item| item.bounds))
            .reduce(|a, b| a.union(&b))
            .unwrap()
    };
    let (first_branch, second_branch) = (branch(first), branch(second));
    assert!(!first_branch.intersects(&second_branch));
    assert!(
        second_branch.min.x >= first_branch.max().x,
        "the edge points right"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn distribute(h: &mut Harness<'_, State>, arrangement: crate::FloatingArrangement) -> bool {
    let state = h.state_mut();
    let action = Action::AlignFloating(arrangement);
    let available = action.available(&state.doc, &state.view);
    let applied = crate::apply_action(&mut state.doc, &mut state.view, action).unwrap();
    assert_eq!(available, applied, "{arrangement:?}");
    applied
}

#[test]
fn matrix_distribution_builds_rows_skips_locked_items_and_undoes_once() {
    use crate::FloatingArrangement::DistributeMatrixRows;
    let mut sheet = board();
    let a = shape(&mut sheet, 0.0, 0.0, "A");
    let b = shape(&mut sheet, 300.0, 10.0, "B");
    let c = shape(&mut sheet, 10.0, 200.0, "C");
    let d = shape(&mut sheet, 290.0, 190.0, "D");
    let pinned = shape(&mut sheet, 900.0, 900.0, "Pinned");
    sheet.set_canvas_objects_locked(&[pinned], true).unwrap();
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![d, pinned, c, b, a];
    let before = h.state().doc.workbook().clone();

    assert!(distribute(&mut h, DistributeMatrixRows));
    // 120x80 cells with 40 units of spacing, anchored at the original top left.
    assert_eq!(center_of(&h, a), Vec2::new(0.0, 0.0));
    assert_eq!(center_of(&h, b), Vec2::new(160.0, 0.0));
    assert_eq!(center_of(&h, c), Vec2::new(0.0, 120.0));
    assert_eq!(center_of(&h, d), Vec2::new(160.0, 120.0));
    assert_eq!(center_of(&h, pinned), Vec2::new(900.0, 900.0));
    assert_eq!(h.state().doc.undo_label(), Some("Distribute as matrix"));
    let state = h.state_mut();
    let action = Action::AlignFloating(DistributeMatrixRows);
    assert!(
        !crate::apply_action(&mut state.doc, &mut state.view, action).unwrap(),
        "a settled matrix is a no-op"
    );

    // Reassign D to a new last row by moving it, then distribute again.
    h.state_mut().view.board_selection = vec![d];
    let state = h.state_mut();
    assert!(
        apply_board_action(
            &mut state.doc,
            &mut state.view,
            BoardAction::Move(Vec2::new(-150.0, 380.0)),
        )
        .unwrap()
    );
    h.state_mut().view.board_selection = vec![a, b, c, d];
    assert!(distribute(&mut h, DistributeMatrixRows));
    assert_eq!(center_of(&h, b), Vec2::new(160.0, 0.0));
    assert_eq!(center_of(&h, d), Vec2::new(0.0, 240.0));

    while h.state_mut().doc.undo() {}
    assert_eq!(h.state().doc.workbook(), &before);
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

#[test]
fn matrix_distribution_orders_columns_or_balances_cells() {
    use crate::FloatingArrangement::{
        DistributeMatrixAuto, DistributeMatrixColumns, DistributeMatrixRows,
    };
    let mut sheet = board();
    let ids = [0.0, 1.0, 2.0, 3.0].map(|i| shape(&mut sheet, i * 100.0, i * 300.0, "Step"));
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = ids.to_vec();
    let distinct = |h: &Harness<'_, State>, axis: fn(Vec2) -> f32| {
        let mut values: Vec<_> = ids.iter().map(|id| axis(center_of(h, *id))).collect();
        values.sort_by(f32::total_cmp);
        values.dedup();
        values.len()
    };

    assert!(distribute(&mut h, DistributeMatrixColumns));
    assert_eq!((distinct(&h, |p| p.x), distinct(&h, |p| p.y)), (4, 1));
    assert!(h.state_mut().doc.undo());
    assert!(distribute(&mut h, DistributeMatrixRows));
    assert_eq!((distinct(&h, |p| p.x), distinct(&h, |p| p.y)), (1, 4));
    assert!(h.state_mut().doc.undo());
    assert!(distribute(&mut h, DistributeMatrixAuto));
    assert_eq!((distinct(&h, |p| p.x), distinct(&h, |p| p.y)), (2, 2));
    // Auto fills cells in reading order by stable item identity.
    assert!(center_of(&h, ids[0]).x < center_of(&h, ids[1]).x);
    assert!(center_of(&h, ids[1]).y < center_of(&h, ids[2]).y);
}

#[test]
fn matrix_distribution_mixes_topics_with_shapes_and_requires_floating_topics() {
    use crate::FloatingArrangement::DistributeMatrixAuto;
    let mut sheet = Sheet::new("Map", "Root");
    let floating = sheet.add_floating("Floating", Vec2::new(600.0, 0.0));
    let child = sheet.add_child(floating, None, "Child");
    let other = sheet.add_floating("Other", Vec2::new(900.0, 400.0));
    let object = shape(&mut sheet, 500.0, 600.0, "Shape");
    let mut h = harness(sheet);
    h.state_mut().view.selection = vec![floating, child];
    assert!(
        !distribute(&mut h, DistributeMatrixAuto),
        "an attached topic blocks it"
    );
    h.state_mut().view.selection = vec![floating];
    assert!(
        !distribute(&mut h, DistributeMatrixAuto),
        "one item has no matrix"
    );

    h.state_mut().view.selection = vec![other, floating];
    h.state_mut().view.board_selection = vec![object];
    let measure = |h: &mut Harness<'_, State>| {
        h.run();
        let state = h.state_mut();
        let layout = state.view.layout_for(&state.doc);
        let scene = thinoda_core::build_scene(state.doc.sheet(), &layout);
        let rect = |id| scene.item(id).unwrap().bounds;
        (
            rect(SceneId::Topic(child)).center() - rect(SceneId::Topic(floating)).center(),
            [
                rect(SceneId::Topic(floating)).union(&rect(SceneId::Topic(child))),
                rect(SceneId::Topic(other)),
                rect(SceneId::Object(object)),
            ],
        )
    };
    let (offset, _) = measure(&mut h);
    assert!(distribute(&mut h, DistributeMatrixAuto));
    let (moved, rects) = measure(&mut h);
    assert_eq!(moved, offset, "a floating topic carries its branch");
    for (index, first) in rects.iter().enumerate() {
        for second in &rects[index + 1..] {
            assert!(!first.intersects(second));
        }
    }
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}

fn keyboard_requested(h: &Harness<'static, State>) -> bool {
    h.output().platform_output.ime.is_some()
}

#[test]
fn selection_keyboard_tracks_focus_without_exposing_document_text() {
    let mut sheet = board();
    let object = shape(&mut sheet, 0.0, 0.0, "Text on the board");
    let mut h = harness(sheet);
    h.state_mut().view.keyboard_follows_selection = true;
    h.state_mut().view.select_board_object(object);
    h.run_steps(2);
    let first = h.output().platform_output.ime.clone().unwrap();
    assert!(first.surrounding_text.available().is_none());
    h.run_steps(2);
    assert_eq!(h.output().platform_output.ime.as_ref(), Some(&first));

    h.state_mut().view.board_selection.clear();
    h.run_steps(2);
    assert!(!keyboard_requested(&h));
    h.state_mut().view.select_board_object(object);
    h.run_steps(2);
    let next = h.output().platform_output.ime.as_ref().unwrap();
    assert_eq!(first.owner, next.owner);
    assert_ne!(first.context_generation, next.context_generation);
}

#[test]
fn touch_keyboard_follows_a_single_text_capable_selection() {
    let mut sheet = board();
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(-300.0, 0.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let object = shape(&mut sheet, 200.0, 0.0, "Shape");
    let mut h = harness(sheet);
    h.state_mut().view.board_selection = vec![object];
    h.run_steps(2);
    assert!(
        !keyboard_requested(&h),
        "desktop keeps IME off for a selection"
    );

    h.state_mut().view.keyboard_follows_selection = true;
    for (topics, objects, expected) in [
        (vec![card], vec![], true),
        (vec![], vec![object], true),
        (vec![], vec![], false),
        (vec![card], vec![object], false),
    ] {
        let state = h.state_mut();
        state.view.selection = topics.clone();
        state.view.board_selection = objects.clone();
        h.run_steps(2);
        assert_eq!(keyboard_requested(&h), expected, "{topics:?} {objects:?}");
    }
}

#[test]
fn touch_keyboard_stays_up_while_typing_seeds_and_enter_commits() {
    let mut sheet = board();
    let object = shape(&mut sheet, 0.0, 0.0, "Original");
    let card = sheet
        .add_card(
            "Card",
            Vec2::new(0.0, 300.0),
            Card::new(CardKind::Sticky, Vec2::new(120.0, 100.0)),
        )
        .unwrap();
    let mut h = harness(sheet);
    {
        let state = h.state_mut();
        state.view.keyboard_follows_selection = true;
        state.view.board_selection = vec![object];
    }
    h.run_steps(2);
    assert!(keyboard_requested(&h));
    h.input_mut().events.push(egui::Event::Text("S".into()));
    h.run_steps(1);
    assert_eq!(h.state().view.editing_board_object(), Some(object));
    assert!(
        keyboard_requested(&h),
        "no resign between selection and edit"
    );
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("eeded".into()));
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("x".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(
        h.state().doc.sheet().canvas.object(object).unwrap().label(),
        "Seeded\nx"
    );
    assert_eq!(h.state().view.editing_board_object(), None);
    assert!(
        keyboard_requested(&h),
        "selection keeps the keyboard after commit"
    );
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);

    {
        let state = h.state_mut();
        state.view.board_selection.clear();
        state.view.selection = vec![card];
    }
    h.run_steps(2);
    assert!(keyboard_requested(&h));
    h.input_mut().events.push(egui::Event::Text("T".into()));
    h.run_steps(1);
    assert_eq!(h.state().view.editing_topic(), Some(card));
    assert!(
        keyboard_requested(&h),
        "no resign between topic selection and edit"
    );
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().doc.sheet().topic(card).unwrap().title, "T");
    assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
}
