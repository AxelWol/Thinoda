use super::*;
use egui::{Key, Modifiers, PointerButton, Role, accesskit::Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use thinoda_core::{
    Rect as BoardRect, Sheet, Vec2,
    clipboard::{
        copy_board_selection, decode_board_payload, encode_board_payload, paste_board_selection,
    },
    layout::{ApproxMeasure, layout_sheet},
    templates,
};

fn app_with_shape() -> (ThinodaApp, CanvasObjectId) {
    let mut app = ThinodaApp::headless();
    app.settings.ai.enabled = false;
    app.settings.show_format_panel = false;
    app.new_doc(templates::instantiate("blank-canvas"));
    let doc = app.doc_mut().unwrap();
    let mut object = CanvasObject::shape(
        ShapeKind::Rectangle,
        BoardRect::from_center_size(Vec2::new(0.0, 0.0), Vec2::new(160.0, 90.0)),
    );
    object.alt_text = "Keep shape description".into();
    object.style.opacity = 0.75;
    let id = doc.doc.add_canvas_object(object).unwrap();
    doc.view.select_board_object(id);
    (app, id)
}

fn app_with_card(kind: thinoda_core::CardKind) -> (ThinodaApp, thinoda_core::TopicId) {
    let mut app = ThinodaApp::headless();
    app.settings.ai.enabled = false;
    app.settings.show_format_panel = false;
    app.new_doc(templates::instantiate("blank-canvas"));
    let doc = app.doc_mut().unwrap();
    let id = doc
        .doc
        .add_card(
            "Card",
            Vec2::ZERO,
            thinoda_core::Card::new(kind, Vec2::new(180.0, 120.0)),
        )
        .unwrap();
    doc.view.select_only(id);
    (app, id)
}

fn harness(app: ThinodaApp) -> Harness<'static, ThinodaApp> {
    harness_with_size(app, vec2(1000.0, 700.0))
}

fn harness_with_size(app: ThinodaApp, size: egui::Vec2) -> Harness<'static, ThinodaApp> {
    let mut harness = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_context_setup(|ctx| {
            ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        })
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    harness.run_steps(6);
    open_compact_menu(&mut harness);
    harness
}

fn object(app: &ThinodaApp, id: CanvasObjectId) -> CanvasObject {
    app.doc()
        .unwrap()
        .doc
        .sheet()
        .canvas
        .object(id)
        .unwrap()
        .clone()
}

fn shape_kind(app: &ThinodaApp, id: CanvasObjectId) -> ShapeKind {
    let CanvasObjectKind::Shape { shape, .. } = object(app, id).kind else {
        panic!("expected shape");
    };
    shape
}

fn menu_rect(h: &Harness<'_, ThinodaApp>) -> Option<egui::Rect> {
    let id = thinoda_canvas::format_menu::area_id(&h.ctx);
    h.ctx.memory(|memory| memory.area_rect(id))
}

fn menu_content_rect(h: &Harness<'_, ThinodaApp>) -> Option<egui::Rect> {
    let slot = thinoda_canvas::format_menu::area_id(&h.ctx).with("compact_popup");
    h.ctx
        .data(|data| data.get_temp::<egui::Id>(slot))
        .filter(|_| thinoda_canvas::format_menu::compact_open(&h.ctx))
        .and_then(|id| h.ctx.memory(|memory| memory.area_rect(id)))
        .or_else(|| menu_rect(h))
}

fn open_compact_menu(h: &mut Harness<'_, ThinodaApp>) {
    if thinoda_canvas::format_menu::compact_open(&h.ctx) {
        return;
    }
    let Some(rect) = menu_rect(h) else { return };
    let opened = if let Some(button) = h
        .query_all_by_role_and_label(Role::Button, "Format")
        .find(|node| rect.contains_rect(node.rect()))
    {
        button.click();
        true
    } else {
        false
    };
    if opened {
        h.run_steps(5);
    }
}

fn popup_containing(h: &Harness<'_, ThinodaApp>, rect: egui::Rect) -> (egui::Id, egui::Rect) {
    let menu = thinoda_canvas::format_menu::area_id(&h.ctx);
    h.ctx.memory(|memory| {
        memory
            .areas()
            .visible_layer_ids()
            .iter()
            .filter(|layer| layer.id != menu && layer.order == egui::Order::Foreground)
            .filter_map(|layer| memory.area_rect(layer.id).map(|area| (layer.id, area)))
            .filter(|(_, area)| area.contains_rect(rect))
            .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
            .expect("visible bounded popup containing its controls")
    })
}

fn click(h: &mut Harness<'_, ThinodaApp>, role: Role, label: &str) {
    open_compact_menu(h);
    if h.query_by_role_and_label(role, label).is_none() {
        let section = if matches!(label, "Edit label" | "More formatting options") {
            "Actions"
        } else if label == "Text Color" {
            "Text"
        } else {
            "Style"
        };
        h.get_by_role_and_label(Role::Button, section).click();
        h.run_steps(4);
    }
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(4);
    h.get_by_role_and_label(role, label).click();
    h.run_steps(4);
}

fn close_popup(h: &mut Harness<'_, ThinodaApp>) {
    if egui::Popup::is_any_open(&h.ctx) {
        h.key_press(Key::Escape);
        h.run_steps(3);
    }
}

fn expand_custom_color(h: &mut Harness<'_, ThinodaApp>) {
    h.get_by_label("Custom color").scroll_to_me();
    h.run_steps(4);
    h.get_by_label("Custom color").click();
    h.run_steps(6);
}

fn undo(h: &mut Harness<'_, ThinodaApp>) {
    assert!(h.state_mut().doc_mut().unwrap().doc.undo());
    h.run_steps(2);
}

#[test]
fn shape_sections_are_bounded_and_reset_for_a_new_selection_owner() {
    for size in [vec2(320.0, 240.0), vec2(1000.0, 700.0)] {
        let (mut app, first) = app_with_shape();
        let second = app
            .doc_mut()
            .unwrap()
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Ellipse,
                BoardRect::from_center_size(Vec2::new(220.0, 0.0), Vec2::new(100.0, 70.0)),
            ))
            .unwrap();
        let mut h = harness_with_size(app, size);
        assert!(
            h.query_by_role_and_label(Role::Button, "Change shape")
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(Role::Button, "Text Color")
                .is_none()
        );
        let before = h.state().doc().unwrap().doc.workbook().clone();
        click(&mut h, Role::Button, "Change shape");
        h.get_by_role_and_label(Role::Button, "Text").focus();
        h.key_press(egui::Key::Space);
        h.run_steps(4);
        assert!(h.query_by_role_and_label(Role::Button, "Diamond").is_none());
        assert!(
            h.query_by_role_and_label(Role::Button, "Change shape")
                .is_none()
        );
        let menu = menu_rect(&h).unwrap();
        let content = menu_content_rect(&h).unwrap();
        assert!(
            h.state()
                .doc()
                .unwrap()
                .view
                .canvas_rect()
                .contains_rect(menu)
        );
        for (role, label) in [
            (Role::Button, "Text"),
            (Role::Button, "Style"),
            (Role::Button, "Arrange"),
            (Role::Button, "Actions"),
            (Role::Button, "Bold"),
            (Role::ComboBox, "Font Family"),
            (Role::SpinButton, "Font Size"),
            (Role::Button, "Text Color"),
        ] {
            let rect = h.get_by_role_and_label(role, label).rect();
            assert!(
                content.contains_rect(rect),
                "{size:?}: {label}: {rect:?} {content:?}"
            );
        }
        click(&mut h, Role::Button, "Text Color");
        h.state_mut()
            .doc_mut()
            .unwrap()
            .view
            .select_board_object(second);
        h.run_steps(6);
        open_compact_menu(&mut h);
        assert!(
            h.query_by_role_and_label(Role::Button, "Text Color · Auto")
                .is_none()
        );
        assert!(
            h.query_by_role_and_label(Role::Button, "Change shape")
                .is_some()
        );
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        assert_eq!(object(h.state(), first).style.text_color, None);
    }
}

#[test]
fn rich_label_keyboard_undo_stays_in_the_draft() {
    let (mut app, id) = app_with_shape();
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("aaa", 1..2, |style| style.bold = Some(true))
        .unwrap();
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Set label", id, |object| {
            object.set_label("aaa").unwrap();
            object.label_rich_text = Some(std::sync::Arc::new(rich.clone()));
        })
        .unwrap();
    let mut h = harness(app);
    {
        let doc = h.state_mut().doc_mut().unwrap();
        assert!(doc.view.begin_board_label(&doc.doc, id));
    }
    h.run_steps(3);
    let edit_id = thinoda_canvas::MapCanvas::board_label_editor_id();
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
    let doc = h.state().doc().unwrap();
    let (_, _, text, restored) = doc.view.board_rich_label_draft().unwrap();
    assert_eq!(text, "aaa");
    assert_eq!(restored, Some(&rich));
    assert_eq!(doc.doc.sheet().canvas.object(id).unwrap().label(), "aaa");
}

#[test]
fn selected_shape_options_overlay_a_stationary_canvas_and_toolbox() {
    for size in [vec2(320.0, 240.0), vec2(1000.0, 700.0)] {
        let (mut app, id) = app_with_shape();
        app.doc_mut().unwrap().view.board_selection.clear();
        let mut h = harness_with_size(app, size);
        let canvas = h.state().doc().unwrap().view.canvas_rect();
        let rail_id = egui::Id::unique("thinoda_board_toolbar");
        let rail = h.ctx.memory(|memory| memory.area_rect(rail_id)).unwrap();

        h.state_mut()
            .doc_mut()
            .unwrap()
            .view
            .select_board_object(id);
        h.run_steps(8);
        let strip = menu_rect(&h).expect("selected shape uses the shared selection menu");
        assert_eq!(h.state().doc().unwrap().view.canvas_rect(), canvas);
        let visible = h.ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .iter()
                .any(|layer| layer.id == rail_id)
        });
        if visible {
            assert!(
                !h.ctx
                    .memory(|memory| memory.area_rect(rail_id))
                    .unwrap()
                    .intersects(strip)
            );
        } else {
            assert_eq!(size.x, 320.0);
        }
        assert!(canvas.contains_rect(strip), "{size:?}: {strip:?}");
        if size.x > 320.0 {
            assert_eq!(h.ctx.memory(|memory| memory.area_rect(rail_id)), Some(rail));
        }
        open_compact_menu(&mut h);
        let content = menu_content_rect(&h).unwrap();
        let shape_button = h.get_by_role_and_label(Role::Button, "Change shape").rect();
        assert!(
            content.contains_rect(shape_button),
            "{size:?}: {shape_button:?}"
        );

        let before = h.state().doc().unwrap().doc.workbook().clone();
        let blank = egui::pos2(strip.left() + 8.0, strip.top() + 5.0);
        h.event(egui::Event::PointerMoved(blank));
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: blank,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        assert_eq!(h.state().doc().unwrap().view.board_selection, [id]);
    }
}

#[test]
fn armed_shape_tool_keeps_contextual_actions_and_repeat_placement() {
    let (mut app, id) = app_with_shape();
    let tool = BoardTool::Shape(ShapeKind::Ellipse);
    app.doc_mut().unwrap().view.set_board_tool(tool);
    let mut h = harness(app);
    let canvas = h.state().doc().unwrap().view.canvas_rect();

    click(&mut h, Role::Button, "Change shape");
    click(&mut h, Role::Button, "Diamond");
    assert_eq!(shape_kind(h.state(), id), ShapeKind::Diamond);
    close_popup(&mut h);
    click(&mut h, Role::Button, "Text Color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    assert_eq!(
        object(h.state(), id).style.text_color,
        Some(Color::rgb(0x2e, 0x7c, 0xf6))
    );
    assert_eq!(h.state().doc().unwrap().view.board_tool, tool);
    assert_eq!(h.state().doc().unwrap().doc.sheet().canvas.objects.len(), 1);
    if h.query_by_label("Text Color · Auto").is_none() {
        click(&mut h, Role::Button, "Text Color");
    }
    assert!(h.query_by_label("Text Color · Auto").is_some());

    let strip = menu_rect(&h).unwrap();
    for (point, expected_objects) in [
        (egui::pos2(strip.left() + 8.0, strip.top() + 5.0), 1),
        (egui::pos2(canvas.right() - 60.0, canvas.bottom() - 60.0), 2),
    ] {
        h.event(egui::Event::PointerMoved(point));
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: point,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.run_steps(1);
        }
        h.run_steps(4);
        assert_eq!(
            h.state().doc().unwrap().doc.sheet().canvas.objects.len(),
            expected_objects
        );
        if expected_objects == 1 {
            assert_eq!(h.state().doc().unwrap().view.board_selection, [id]);
            assert!(h.query_by_label("Text Color · Auto").is_none());
        }
    }

    let doc = h.state().doc().unwrap();
    assert_eq!(doc.view.board_tool, tool);
    assert_eq!(doc.doc.sheet().canvas.objects.len(), 2);
    let selected = doc.view.board_selection[0];
    assert_ne!(selected, id);
    assert_eq!(shape_kind(h.state(), selected), ShapeKind::Ellipse);
    assert!(h.query_by_label("Text Color · Auto").is_none());
    assert!(
        h.query_by_role_and_label(Role::Button, "Change shape")
            .is_some()
    );
}

#[test]
fn shape_options_keep_their_popup_on_a_tiny_canvas() {
    let (app, id) = app_with_shape();
    let mut h = harness_with_size(app, vec2(320.0, 170.0));
    let canvas = h.state().doc().unwrap().view.canvas_rect();
    assert!(!board_toolbar_fits_below_context(canvas), "{canvas:?}");
    let rail_id = egui::Id::unique("thinoda_board_toolbar");
    let rail_visible = |h: &Harness<'_, ThinodaApp>| {
        h.ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .iter()
                .any(|layer| layer.id == rail_id)
        })
    };
    assert!(!rail_visible(&h));
    click(&mut h, Role::Button, "Fill color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    assert_eq!(
        object(h.state(), id).style.fill,
        Some(Color::rgb(0x2e, 0x7c, 0xf6))
    );
    assert_eq!(h.state().doc().unwrap().view.canvas_rect(), canvas);

    h.state_mut()
        .doc_mut()
        .unwrap()
        .view
        .board_selection
        .clear();
    h.run_steps(6);
    assert!(rail_visible(&h));
    assert!(h.query_by_label("Text Color · Auto").is_none());
}

#[test]
fn text_color_menu_initially_exposes_its_custom_picker() {
    for size in [vec2(320.0, 240.0), vec2(1000.0, 700.0)] {
        let (app, _) = app_with_shape();
        let mut h = harness_with_size(app, size);
        click(&mut h, Role::Button, "Text Color");
        h.run_steps(12);
        let header = h.get_by_label("Custom color").rect();
        let (_, popup) = popup_containing(&h, header);
        assert!(
            popup.contains_rect(header),
            "{size:?}: custom picker header {header:?} is clipped by {popup:?}"
        );
    }
}

#[test]
fn expanded_shape_color_mixers_fit_roomy_viewports_without_scrolling() {
    for (size, (label, none, popup_index)) in [vec2(1200.0, 900.0), vec2(320.0, 900.0)]
        .into_iter()
        .flat_map(|size| {
            [
                ("Fill color", "Fill color · No fill", 1),
                ("Outline color", "Outline color · Auto", 2),
                ("Text Color", "Text Color · Auto", 4),
            ]
            .map(move |choice| (size, choice))
        })
    {
        let (app, id) = app_with_shape();
        let mut h = harness_with_size(app, size);
        // Keep the picker alive during collapse, as in the animated application.
        h.ctx.all_styles_mut(|style| style.animation_time = 0.15);
        let before = object(h.state(), id);
        let revision = h.state().doc().unwrap().doc.state_id();
        click(&mut h, Role::Button, label);
        assert_eq!(object(h.state(), id), before, "{label}: opening menu");
        let popup_id = if label == "Text Color" {
            popup_containing(&h, h.get_by_label("Custom color").rect()).0
        } else {
            h.ctx
                .data(|data| {
                    data.get_temp::<ConnectorPopups>(connector_popup_slot(egui::ViewportId::ROOT))
                })
                .unwrap()
                .ids[popup_index]
        };
        let collapsed = h.ctx.memory(|memory| memory.area_rect(popup_id)).unwrap();
        h.get_by_label("Custom color").click();
        h.run_steps(20);
        let popup = h.ctx.memory(|memory| memory.area_rect(popup_id)).unwrap();
        let header = h.get_by_label("Custom color").rect();
        let first = h.get_by_role_and_label(Role::Button, none).rect();
        let channels: Vec<_> = h
            .query_all_by_role(Role::SpinButton)
            .filter_map(|control| {
                control
                    .value()
                    .filter(|value| {
                        ["R ", "G ", "B ", "A "]
                            .iter()
                            .any(|p| value.starts_with(p))
                    })
                    .map(|value| (value.to_owned(), control.rect()))
            })
            .collect();
        assert_eq!(channels.len(), 4, "{label}: {channels:?}");
        assert!(
            popup.height() > collapsed.height(),
            "{label}: {collapsed:?} {popup:?}"
        );
        assert!(
            popup.contains_rect(first),
            "{label}: first={first:?}, popup={popup:?}"
        );
        assert!(
            popup.contains_rect(header),
            "{label}: header={header:?}, popup={popup:?}"
        );
        for (channel, rect) in channels {
            assert!(
                popup.contains_rect(rect),
                "{label}: {channel}={rect:?}, popup={popup:?}"
            );
        }
        assert!(
            h.ctx.content_rect().contains_rect(popup),
            "{label}: {popup:?}"
        );
        assert_eq!(object(h.state(), id), before, "{label}: expanding mixer");

        h.get_by_label("Custom color").click();
        h.run_steps(20);
        let recollapsed = h.ctx.memory(|memory| memory.area_rect(popup_id)).unwrap();
        assert!(
            recollapsed.height() < popup.height(),
            "{label}: {recollapsed:?}"
        );
        close_popup(&mut h);
        click(&mut h, Role::Button, label);
        assert!(
            !h.query_all_by_role(Role::SpinButton)
                .any(|control| { control.value().is_some_and(|value| value.starts_with("A ")) }),
            "{label}: collapsed mixer unexpectedly reopened"
        );
        h.get_by_label("Custom color").click();
        h.run_steps(20);
        let reopened = h.ctx.memory(|memory| memory.area_rect(popup_id)).unwrap();
        let alpha = h
            .query_all_by_role(Role::SpinButton)
            .find(|control| control.value().is_some_and(|value| value.starts_with("A ")))
            .unwrap();
        assert!(
            reopened.contains_rect(alpha.rect()),
            "{label}: {reopened:?}"
        );
        assert_eq!(object(h.state(), id), before, "{label}: reopening mixer");
        assert_eq!(h.state().doc().unwrap().doc.state_id(), revision);
    }
}

#[test]
fn expanded_shape_color_mixer_fits_in_every_supported_language() {
    const CHILD: &str = "THINODA_TEST_COLOR_MIXER_LOCALES";
    if std::env::var_os(CHILD).is_none() {
        // The application's active locale is process-wide.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("expanded_shape_color_mixer_fits_in_every_supported_language")
            .arg("--test-threads=1")
            .env(CHILD, "1")
            .output()
            .expect("run locale test in a separate process");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "isolated locale test failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    struct RestoreLanguage(i18n::Lang);
    impl Drop for RestoreLanguage {
        fn drop(&mut self) {
            i18n::set_lang(self.0);
        }
    }

    let _restore = RestoreLanguage(i18n::lang());
    for language in i18n::Lang::ALL {
        for size in [vec2(1200.0, 700.0), vec2(320.0, 900.0)] {
            let (app, _) = app_with_shape();
            i18n::set_lang(language);
            let mut h = harness_with_size(app, size);
            let label = i18n::t_in(language, "Fill color");
            let first_label = format!("{label} · {}", i18n::t_in(language, "No fill"));
            click(&mut h, Role::Button, label);
            let popup_id = h
                .ctx
                .data(|data| {
                    data.get_temp::<ConnectorPopups>(connector_popup_slot(egui::ViewportId::ROOT))
                })
                .unwrap()
                .ids[1];
            h.get_by_label(i18n::t_in(language, "Custom color")).click();
            h.run_steps(20);
            let popup = h.ctx.memory(|memory| memory.area_rect(popup_id)).unwrap();
            let first = h.get_by_role_and_label(Role::Button, &first_label).rect();
            let header = h.get_by_label(i18n::t_in(language, "Custom color")).rect();
            let alpha = h
                .query_all_by_role(Role::SpinButton)
                .find(|control| control.value().is_some_and(|value| value.starts_with("A ")))
                .expect("custom color alpha channel");
            assert!(
                h.ctx.content_rect().contains_rect(popup)
                    && popup.contains_rect(first)
                    && popup.contains_rect(header)
                    && popup.contains_rect(alpha.rect()),
                "{language:?} {size:?}: first={first:?}, header={header:?}, alpha={:?}, popup={popup:?}",
                alpha.rect()
            );
        }
    }
}

#[test]
fn shape_options_and_text_color_are_translated_in_every_supported_language() {
    for language in i18n::Lang::ALL {
        for key in ["Shape options", "Text Color"] {
            let translation = i18n::t_in(language, key);
            assert!(!translation.is_empty(), "{language:?}: {key}");
            if language != i18n::Lang::En {
                assert_ne!(translation, key, "{language:?}");
            }
        }
    }
}

#[test]
fn shape_text_color_preserves_alpha_and_supports_auto_undo_redo() {
    let (mut app, id) = app_with_shape();
    let original = Color::rgba(100, 120, 140, 96);
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Set text color", id, |object| {
            object.style.text_color = Some(original);
        })
        .unwrap();
    let mut h = harness(app);
    let before = object(h.state(), id);
    click(&mut h, Role::Button, "Text Color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    let blue = Color::rgba(0x2e, 0x7c, 0xf6, 96);
    assert_eq!(object(h.state(), id).style.text_color, Some(blue));
    close_popup(&mut h);
    click(&mut h, Role::Button, "Text Color");
    click(&mut h, Role::Button, "Text Color · Auto");
    let mut auto = before.clone();
    auto.style.text_color = None;
    assert_eq!(object(h.state(), id), auto);
    close_popup(&mut h);
    undo(&mut h);
    assert_eq!(object(h.state(), id).style.text_color, Some(blue));
    undo(&mut h);
    assert_eq!(object(h.state(), id), before);
    assert!(h.state_mut().doc_mut().unwrap().doc.redo());
    assert_eq!(object(h.state(), id).style.text_color, Some(blue));
}

#[test]
fn keyboard_undo_redo_works_after_closing_shape_color_picker() {
    for tool in [BoardTool::Select, BoardTool::Shape(ShapeKind::Rectangle)] {
        let (mut app, id) = app_with_shape();
        app.doc_mut().unwrap().view.set_board_tool(tool);
        let mut h = harness(app);
        click(&mut h, Role::Button, "Text Color");
        click(&mut h, Role::ColorWell, "#2E7CF6");
        close_popup(&mut h);
        assert_eq!(
            object(h.state(), id).style.text_color,
            Some(Color::rgb(0x2e, 0x7c, 0xf6))
        );

        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(object(h.state(), id).style.text_color, None, "{tool:?}");

        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        h.run_steps(3);
        assert_eq!(
            object(h.state(), id).style.text_color,
            Some(Color::rgb(0x2e, 0x7c, 0xf6)),
            "{tool:?}"
        );
    }
}

#[test]
fn shape_toolbar_history_shortcuts_follow_the_active_keymap() {
    let (mut app, id) = app_with_shape();
    app.settings.keymaps.duplicate_active("Toolbar").unwrap();
    for (command, shift) in [("edit.undo", false), ("edit.redo", true)] {
        app.settings.keymaps.profiles[0].bindings.insert(
            command.into(),
            vec![thinoda_platform::keymaps::KeyBinding {
                key: "U".into(),
                command: true,
                shift,
                ..Default::default()
            }],
        );
    }
    let mut h = harness(app);
    click(&mut h, Role::Button, "Text Color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    close_popup(&mut h);
    let blue = Some(Color::rgb(0x2e, 0x7c, 0xf6));

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(object(h.state(), id).style.text_color, blue);
    h.key_press_modifiers(Modifiers::COMMAND, Key::U);
    h.run_steps(3);
    assert_eq!(object(h.state(), id).style.text_color, None);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::U);
    h.run_steps(3);
    assert_eq!(object(h.state(), id).style.text_color, blue);
}

#[test]
fn shape_toolbar_history_shortcuts_do_not_undo_document_behind_color_draft() {
    let (mut app, id) = app_with_shape();
    let original = Color::rgba(100, 120, 140, 96);
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Set text color", id, |object| {
            object.style.text_color = Some(original);
        })
        .unwrap();
    let mut h = harness(app);
    click(&mut h, Role::Button, "Text Color");
    expand_custom_color(&mut h);
    h.run_steps(5);
    h.query_all_by_role(Role::SpinButton)
        .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
        .unwrap()
        .click();
    h.run_steps(2);
    let before = h.state().doc().unwrap().doc.state_id();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("200".into()));
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().doc().unwrap().doc.state_id(), before);
    assert_eq!(object(h.state(), id).style.text_color, Some(original));
}

#[test]
fn custom_shape_text_color_keyboard_edit_is_atomic_and_escape_cancels() {
    for accept in [false, true] {
        let (mut app, id) = app_with_shape();
        let original = Color::rgba(100, 120, 140, 96);
        app.doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Set text color", id, |object| {
                object.style.text_color = Some(original);
            })
            .unwrap();
        let mut h = harness(app);
        click(&mut h, Role::Button, "Text Color");
        expand_custom_color(&mut h);
        h.run_steps(5);
        h.query_all_by_role(Role::SpinButton)
            .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
            .unwrap()
            .scroll_to_me();
        h.run_steps(4);
        h.query_all_by_role(Role::SpinButton)
            .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
            .unwrap()
            .click();
        h.run_steps(2);
        let before = h.state().doc().unwrap().doc.state_id();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("200".into()));
        h.run_steps(3);
        assert_eq!(h.state().doc().unwrap().doc.state_id(), before);
        h.key_press(if accept { Key::Enter } else { Key::Escape });
        h.run_steps(5);
        if accept {
            assert_eq!(
                object(h.state(), id).style.text_color,
                Some(Color::rgba(200, 120, 140, 96))
            );
            undo(&mut h);
        } else {
            assert_eq!(h.state().doc().unwrap().doc.state_id(), before);
            assert!(!h.ctx.text_edit_focused());
        }
        assert_eq!(object(h.state(), id).style.text_color, Some(original));
        assert_eq!(h.state().doc().unwrap().view.board_selection, [id]);
    }
}

#[test]
fn custom_shape_color_can_explicitly_choose_the_automatic_value() {
    let (app, id) = app_with_shape();
    let mut h = harness(app);
    click(&mut h, Role::Button, "Outline color");
    expand_custom_color(&mut h);
    h.run_steps(5);
    let channels: [u8; 4] = ["R ", "G ", "B ", "A "].map(|prefix| {
        h.query_all_by_role(Role::SpinButton)
            .find_map(|control| {
                control.value().and_then(|value| {
                    value
                        .strip_prefix(prefix)
                        .and_then(|value| value.parse().ok())
                })
            })
            .expect("custom color channel")
    });
    let original = Color::rgba(channels[0], channels[1], channels[2], channels[3]);
    assert_eq!(object(h.state(), id).style.stroke, None);

    h.query_all_by_role(Role::SpinButton)
        .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
        .unwrap()
        .click();
    h.run_steps(2);
    for value in [original.r.wrapping_add(1), original.r] {
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text(value.to_string()));
        h.run_steps(3);
    }
    assert_eq!(object(h.state(), id).style.stroke, None);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert_eq!(object(h.state(), id).style.stroke, Some(original));
    undo(&mut h);
    assert_eq!(object(h.state(), id).style.stroke, None);
}

#[test]
fn stale_shape_text_color_drafts_close_without_changing_either_shape() {
    for reason in [
        "selection",
        "revision",
        "tool",
        "armed-tool",
        "connector-tool",
        "modal",
    ] {
        let (mut app, first) = app_with_shape();
        let second = app
            .doc_mut()
            .unwrap()
            .doc
            .add_canvas_object(CanvasObject::shape(
                ShapeKind::Ellipse,
                BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(60.0, 40.0)),
            ))
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Set text color", first, |object| {
                object.style.text_color = Some(Color::rgb(100, 120, 140));
            })
            .unwrap();
        let mut h = harness(app);
        click(&mut h, Role::Button, "Text Color");
        h.get_by_label("Custom color").click();
        h.run_steps(5);
        h.query_all_by_role(Role::SpinButton)
            .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
            .unwrap()
            .scroll_to_me();
        h.run_steps(4);
        h.query_all_by_role(Role::SpinButton)
            .find(|control| control.value().is_some_and(|value| value.starts_with("R ")))
            .unwrap()
            .click();
        h.run_steps(2);
        let initial = h.state().doc().unwrap().doc.state_id();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("200".into()));
        h.run_steps(3);
        assert_eq!(h.state().doc().unwrap().doc.state_id(), initial, "{reason}");
        match reason {
            "selection" => h
                .state_mut()
                .doc_mut()
                .unwrap()
                .view
                .select_board_object(second),
            "revision" => h
                .state_mut()
                .doc_mut()
                .unwrap()
                .doc
                .edit_sheet("Other edit", |sheet| {
                    sheet.board.snap = !sheet.board.snap;
                    Ok(())
                })
                .unwrap(),
            "tool" => h
                .state_mut()
                .doc_mut()
                .unwrap()
                .view
                .set_board_tool(BoardTool::Pen),
            "armed-tool" => h
                .state_mut()
                .doc_mut()
                .unwrap()
                .view
                .set_board_tool(BoardTool::Shape(ShapeKind::Ellipse)),
            "connector-tool" => h
                .state_mut()
                .doc_mut()
                .unwrap()
                .view
                .set_board_tool(BoardTool::Connector),
            "modal" => h.state_mut().dialogs.settings = true,
            _ => unreachable!(),
        }
        let before = h.state().doc().unwrap().doc.state_id();
        h.run_steps(5);
        assert!(
            h.query_by_role_and_label(Role::Button, "Text Color · Auto")
                .is_none(),
            "{reason}"
        );
        assert!(!h.ctx.text_edit_focused(), "{reason}");
        assert_eq!(h.state().doc().unwrap().doc.state_id(), before, "{reason}");
        if reason == "connector-tool" {
            // Enter creates a connector in this tool; disarm it before retrying the draft key.
            h.key_press(Key::Escape);
            h.run_steps(3);
        }
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().doc().unwrap().doc.state_id(), before, "{reason}");
        assert_eq!(
            object(h.state(), first).style.text_color,
            Some(Color::rgb(100, 120, 140)),
            "{reason}"
        );
        assert_eq!(object(h.state(), second).style.text_color, None, "{reason}");
    }
}

#[test]
fn shape_text_color_is_keyboard_reachable_in_compact_light_and_dark_windows() {
    for dark in [false, true] {
        for size in [vec2(320.0, 240.0), vec2(640.0, 360.0)] {
            let (mut app, id) = app_with_shape();
            app.settings.theme = if dark {
                thinoda_platform::settings::ThemeMode::Dark
            } else {
                thinoda_platform::settings::ThemeMode::Light
            };
            let mut h = harness_with_size(app, size);
            let canvas = h.state().doc().unwrap().view.canvas_rect();
            click(&mut h, Role::Button, "Text");
            h.get_by_role_and_label(Role::Button, "Text Color").focus();
            h.run_steps(6);
            let rect = h.get_by_role_and_label(Role::Button, "Text Color").rect();
            let bounds = if thinoda_canvas::format_menu::compact_open(&h.ctx) {
                h.ctx.content_rect()
            } else {
                canvas
            };
            assert!(bounds.contains_rect(rect), "{size:?}: {rect:?}");
            h.key_press(Key::Enter);
            h.run_steps(4);
            h.get_by_role_and_label(Role::ColorWell, "#2E7CF6").focus();
            h.run_steps(5);
            h.key_press(Key::Space);
            h.run_steps(4);
            assert_eq!(
                object(h.state(), id).style.text_color,
                Some(Color::rgb(0x2e, 0x7c, 0xf6))
            );
            close_popup(&mut h);
            assert_eq!(h.state().doc().unwrap().view.board_selection, [id]);
            assert_eq!(h.state().doc().unwrap().view.canvas_rect(), canvas);
        }
    }
}

#[test]
fn automatic_shape_text_picker_matches_canvas_contrast_without_changing_the_document() {
    for (fill, expected) in [(Color::BLACK, Color::WHITE), (Color::WHITE, Color::BLACK)] {
        let (mut app, id) = app_with_shape();
        app.doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Set fill", id, |object| {
                object.style.fill = Some(fill);
            })
            .unwrap();
        let mut h = harness(app);
        let before = h.state().doc().unwrap().doc.state_id();
        click(&mut h, Role::Button, "Text Color");
        assert_eq!(
            h.get_by_role_and_label(Role::Button, "Text Color · Auto")
                .accesskit_node()
                .toggled(),
            Some(Toggled::True)
        );
        expand_custom_color(&mut h);
        h.run_steps(6);
        let red = h
            .query_all_by_role(Role::SpinButton)
            .find_map(|control| control.value().filter(|value| value.starts_with("R ")))
            .expect("custom color red channel");
        assert_eq!(red, format!("R {}", expected.r));
        assert_eq!(h.state().doc().unwrap().doc.state_id(), before);
        assert_eq!(object(h.state(), id).style.text_color, None);
    }
}

#[test]
fn shape_text_color_survives_native_clipboard_drawio_and_svg() {
    let (mut app, id) = app_with_shape();
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Set label", id, |object| {
            let CanvasObjectKind::Shape { label, .. } = &mut object.kind else {
                unreachable!()
            };
            *label = "Colored shape".into();
            object.style.opacity = 1.0;
        })
        .unwrap();
    let mut h = harness(app);
    click(&mut h, Role::Button, "Text Color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    let color = Some(Color::rgb(0x2e, 0x7c, 0xf6));
    let workbook = h.state().doc().unwrap().doc.workbook();
    let native =
        thinoda_io::export_bytes(workbook, thinoda_io::Format::Thinoda, &Default::default())
            .unwrap();
    assert_eq!(
        thinoda_io::import_bytes(thinoda_io::Format::Thinoda, &native).unwrap(),
        *workbook
    );
    let sheet = workbook.active();
    let layout = layout_sheet(sheet, &ApproxMeasure, false);
    let payload = copy_board_selection(sheet, &layout, &[], &[id])
        .unwrap()
        .unwrap();
    let payload = decode_board_payload(&encode_board_payload(&payload).unwrap()).unwrap();
    let mut destination = Sheet::new("Paste", "Root");
    let pasted = paste_board_selection(&mut destination, &payload, Vec2::new(10.0, 20.0)).unwrap();
    assert_eq!(
        destination
            .canvas
            .object(pasted.objects[0])
            .unwrap()
            .style
            .text_color,
        color
    );

    let drawio =
        thinoda_io::export_bytes(workbook, thinoda_io::Format::DrawIo, &Default::default())
            .unwrap();
    assert!(String::from_utf8_lossy(&drawio).contains("fontColor=#2E7CF6"));
    let reopened =
        thinoda_io::import_bytes_with_report(thinoda_io::Format::DrawIo, &drawio).unwrap();
    let shape = reopened
        .workbook
        .active()
        .canvas
        .objects
        .iter()
        .find(|object| object.label() == "Colored shape")
        .unwrap();
    assert_eq!(shape.style.text_color, color);

    let svg = String::from_utf8(
        thinoda_io::export_bytes(workbook, thinoda_io::Format::Svg, &Default::default()).unwrap(),
    )
    .unwrap();
    let end = svg.find(">Colored shape</text>").unwrap();
    let start = svg[..end].rfind("<text ").unwrap();
    assert!(svg[start..end].contains("fill=\"#2E7CF6\""));
}

#[test]
fn every_shape_kind_accepts_text_color_even_when_the_label_is_empty() {
    let (app, id) = app_with_shape();
    let mut h = harness(app);
    for kind in ShapeKind::ALL {
        h.state_mut()
            .doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Set kind", id, |object| {
                object.kind = CanvasObjectKind::Shape {
                    shape: kind,
                    label: String::new(),
                };
                object.style.text_color = None;
            })
            .unwrap();
        h.run_steps(3);
        click(&mut h, Role::Button, "Text Color");
        click(&mut h, Role::ColorWell, "#2E7CF6");
        let current = object(h.state(), id);
        assert_eq!(current.label(), "", "{kind:?}");
        assert_eq!(current.style.text_color, Some(Color::rgb(0x2e, 0x7c, 0xf6)));
        close_popup(&mut h);
    }
}

#[test]
fn selected_shape_controls_edit_shape_fill_and_outline_as_single_undo_steps() {
    for expanded in [false, true] {
        let (app, id) = app_with_shape();
        let mut h = harness(app);
        if expanded {
            click(&mut h, Role::Button, "Expand board toolbar");
        }
        assert!(h.query_by_label("Connector route").is_none());
        let original = object(h.state(), id);
        let initial = h.state().doc().unwrap().doc.state_id();

        click(&mut h, Role::Button, "Change shape");
        click(&mut h, Role::Button, "Diamond");
        assert_eq!(shape_kind(h.state(), id), ShapeKind::Diamond);
        close_popup(&mut h);

        click(&mut h, Role::Button, "Fill color");
        click(&mut h, Role::ColorWell, "#2E7CF6");
        assert_eq!(
            object(h.state(), id).style.fill,
            Some(Color::rgb(0x2e, 0x7c, 0xf6))
        );
        close_popup(&mut h);

        click(&mut h, Role::Button, "Outline color");
        click(&mut h, Role::ColorWell, "#2E7CF6");
        assert_eq!(
            object(h.state(), id).style.stroke,
            Some(Color::rgb(0x2e, 0x7c, 0xf6))
        );
        close_popup(&mut h);

        click(&mut h, Role::Button, "Outline width");
        click(&mut h, Role::Button, "Outline width: 8");
        assert_eq!(object(h.state(), id).style.stroke_width, 8.0);
        close_popup(&mut h);

        click(&mut h, Role::Button, "Fill color");
        click(&mut h, Role::Button, "Fill color · No fill");
        assert_eq!(object(h.state(), id).style.fill, None);
        close_popup(&mut h);

        let edited = object(h.state(), id);
        assert_eq!(edited.rect, original.rect);
        assert_eq!(edited.alt_text, original.alt_text);
        assert_eq!(edited.style.opacity, original.style.opacity);

        // Shape, fill, outline color, outline width and "No fill" are five undo steps.
        for _ in 0..5 {
            undo(&mut h);
        }
        assert_eq!(h.state().doc().unwrap().doc.state_id(), initial);
        assert_eq!(object(h.state(), id), original);
    }
}

#[test]
fn outline_width_pins_the_automatic_outline_color() {
    let (app, id) = app_with_shape();
    let auto = app.shape_context().unwrap().properties.auto_stroke;
    assert_eq!(object(&app, id).style.stroke, None);
    let mut h = harness(app);
    click(&mut h, Role::Button, "Outline width");
    click(&mut h, Role::Button, "Outline width: 8");
    let style = object(h.state(), id).style;
    assert_eq!(style.stroke, Some(auto));
    assert_eq!(style.stroke_width, 8.0);
    close_popup(&mut h);

    // An explicit outline color is never overwritten by a width change.
    click(&mut h, Role::Button, "Outline color");
    click(&mut h, Role::ColorWell, "#2E7CF6");
    close_popup(&mut h);
    click(&mut h, Role::Button, "Outline width");
    click(&mut h, Role::Button, "Outline width: 2");
    let style = object(h.state(), id).style;
    assert_eq!(style.stroke, Some(Color::rgb(0x2e, 0x7c, 0xf6)));
    assert_eq!(style.stroke_width, 2.0);
}

#[test]
fn outline_auto_restores_the_inherited_outline() {
    let (mut app, id) = app_with_shape();
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Outline", id, |object| {
            object.style.stroke = Some(Color::rgb(20, 40, 60));
        })
        .unwrap();
    let mut h = harness(app);
    click(&mut h, Role::Button, "Outline color");
    click(&mut h, Role::Button, "Outline color · Auto");
    assert_eq!(object(h.state(), id).style.stroke, None);
    undo(&mut h);
    assert_eq!(
        object(h.state(), id).style.stroke,
        Some(Color::rgb(20, 40, 60))
    );
}

#[test]
fn locked_grouped_and_mixed_shape_selections_cannot_be_edited() {
    for case in ["locked", "group", "mixed"] {
        let (mut app, id) = app_with_shape();
        let doc = app.doc_mut().unwrap();
        if case == "locked" {
            doc.doc.set_canvas_objects_locked(&[id], true).unwrap();
        } else {
            let other = doc
                .doc
                .add_canvas_object(if case == "mixed" {
                    CanvasObject::connector(thinoda_core::CanvasConnector::new(
                        thinoda_core::Endpoint::Point(Vec2::new(300.0, 0.0)),
                        thinoda_core::Endpoint::Point(Vec2::new(400.0, 0.0)),
                    ))
                } else {
                    CanvasObject::shape(
                        ShapeKind::Ellipse,
                        BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(60.0, 40.0)),
                    )
                })
                .unwrap();
            if case == "mixed" {
                doc.view.board_selection.push(other);
            } else {
                doc.doc
                    .edit_sheet("Group", |sheet| {
                        sheet
                            .group_board_members(&[
                                BoardMember::Object(id),
                                BoardMember::Object(other),
                            ])
                            .map_err(thinoda_core::EditError::Invalid)?;
                        Ok(())
                    })
                    .unwrap();
            }
        }
        if case == "mixed" {
            assert!(app.shape_context().is_none());
            continue;
        }
        let context = app.shape_context().unwrap();
        assert!(!context.enabled, "{case}");
        let before = app.doc().unwrap().doc.workbook().clone();
        assert!(
            app.apply_shape_change(&context.target, ShapeChange::Fill(Some(Color::WHITE)))
                .is_err()
        );
        assert!(app.edit_board_label(&context.target).is_err());
        assert_eq!(app.doc().unwrap().doc.workbook(), &before);
        let h = harness(app);
        for label in ["Change shape", "Fill color", "Text", "Edit label"] {
            assert!(
                h.query_by_role_and_label(Role::Button, label).is_none(),
                "{case}: {label}"
            );
        }
        assert!(h.query_by_role_and_label(Role::Button, "Actions").is_some());
    }
}

#[test]
fn shape_options_edit_every_selected_shape_with_one_undo() {
    let (mut app, id) = app_with_shape();
    let doc = app.doc_mut().unwrap();
    let mut ellipse = CanvasObject::shape(
        ShapeKind::Ellipse,
        BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(60.0, 40.0)),
    );
    ellipse.style.fill = Some(Color::rgb(1, 2, 3));
    let other = doc.doc.add_canvas_object(ellipse).unwrap();
    doc.view.board_selection.push(other);
    let original = object(&app, id).style.fill;
    let context = app.shape_context().unwrap();
    assert!(context.enabled);
    assert!(context.properties.mixed_shape);
    assert!(app.single_board_object().is_none());
    let red = Some(Color::rgb(200, 10, 10));
    let target = app
        .apply_shape_change(&context.target, ShapeChange::Fill(red))
        .unwrap();
    let target = app
        .apply_shape_change(&target, ShapeChange::Shape(ShapeKind::Rectangle))
        .unwrap();
    for id in [id, other] {
        assert_eq!(object(&app, id).style.fill, red);
        assert_eq!(shape_kind(&app, id), ShapeKind::Rectangle);
    }
    assert!(app.doc_mut().unwrap().doc.undo());
    assert_eq!(shape_kind(&app, other), ShapeKind::Ellipse);
    assert!(app.doc_mut().unwrap().doc.undo());
    assert_eq!(object(&app, id).style.fill, original);
    assert_eq!(object(&app, other).style.fill, Some(Color::rgb(1, 2, 3)));
    assert!(
        app.apply_shape_change(&target, ShapeChange::Fill(red))
            .is_err()
    );

    let mut h = harness(app);
    h.get_by_label("Shape options (2)");
    for label in ["Change shape", "Fill color", "Outline color"] {
        let control = h.get_by_role_and_label(Role::Button, label);
        assert!(!control.accesskit_node().is_disabled(), "{label}");
    }
    click(&mut h, Role::Button, "Text");
    assert!(
        !h.get_by_role_and_label(Role::Button, "Text Color")
            .accesskit_node()
            .is_disabled()
    );
    click(&mut h, Role::Button, "Actions");
    assert!(
        h.get_by_role_and_label(Role::Button, "Edit label")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn a_locked_shape_in_a_multi_selection_disables_the_shape_options() {
    let (mut app, id) = app_with_shape();
    let doc = app.doc_mut().unwrap();
    let other = doc
        .doc
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Ellipse,
            BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(60.0, 40.0)),
        ))
        .unwrap();
    doc.doc.set_canvas_objects_locked(&[other], true).unwrap();
    doc.view.board_selection.push(other);
    let context = app.shape_context().unwrap();
    assert!(!context.enabled);
    let before = app.doc().unwrap().doc.workbook().clone();
    assert!(
        app.apply_shape_change(&context.target, ShapeChange::Fill(Some(Color::WHITE)))
            .is_err()
    );
    assert_eq!(app.doc().unwrap().doc.workbook(), &before);
    assert_eq!(
        object(&app, id).style.fill,
        before.sheets[0].canvas.object(id).unwrap().style.fill
    );
}

#[test]
fn shape_toolbar_preserves_or_clears_rounding_as_the_kind_changes() {
    use thinoda_core::{DrawioRectangleStencil, ShapeRounding};

    let (mut app, id) = app_with_shape();
    let rounding = ShapeRounding {
        radius: 18.0,
        stencil: DrawioRectangleStencil::Misc,
        ..Default::default()
    };
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Rounding", id, |object| object.rounding = Some(rounding))
        .unwrap();
    let target = app.shape_context().unwrap().target;
    let target = app
        .apply_shape_change(&target, ShapeChange::Shape(ShapeKind::Rectangle))
        .unwrap();
    assert_eq!(object(&app, id).rounding, Some(rounding));
    app.apply_shape_change(&target, ShapeChange::Shape(ShapeKind::Ellipse))
        .unwrap();
    assert_eq!(shape_kind(&app, id), ShapeKind::Ellipse);
    assert_eq!(object(&app, id).rounding, None);
    assert!(app.doc_mut().unwrap().doc.undo());
    assert_eq!(shape_kind(&app, id), ShapeKind::Rectangle);
    assert_eq!(object(&app, id).rounding, Some(rounding));
}

#[test]
fn stale_shape_targets_are_rejected() {
    let (mut app, id) = app_with_shape();
    let target = app.shape_context().unwrap().target;
    app.doc_mut()
        .unwrap()
        .doc
        .update_canvas_object("Move", id, |object| {
            object.rect = object.rect.translate(Vec2::new(10.0, 0.0));
        })
        .unwrap();
    let state = app.doc().unwrap().doc.state_id();
    assert!(
        app.apply_shape_change(&target, ShapeChange::Shape(ShapeKind::Star))
            .is_err()
    );
    assert!(
        app.apply_shape_change(&target, ShapeChange::Fill(Some(Color::WHITE)))
            .is_err()
    );
    assert!(app.edit_board_label(&target).is_err());
    assert_eq!(app.doc().unwrap().doc.state_id(), state);
    let fresh = app.shape_context().unwrap().target;
    assert!(
        app.apply_shape_change(&fresh, ShapeChange::Shape(ShapeKind::Star))
            .is_ok()
    );
    assert_eq!(shape_kind(&app, id), ShapeKind::Star);
}

#[test]
fn changing_selection_closes_open_shape_popups() {
    let (mut app, id) = app_with_shape();
    let other = app
        .doc_mut()
        .unwrap()
        .doc
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Ellipse,
            BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(60.0, 40.0)),
        ))
        .unwrap();
    let mut h = harness(app);
    for (next, control, item) in [
        (other, "Fill color", "Fill color · No fill"),
        (id, "Text Color", "Text Color · Auto"),
    ] {
        click(&mut h, Role::Button, control);
        assert!(h.query_by_label(item).is_some());
        h.state_mut()
            .doc_mut()
            .unwrap()
            .view
            .select_board_object(next);
        h.run_steps(4);
        assert!(h.query_by_label(item).is_none());
        assert!(h.query_by_label("Change shape").is_some());
    }
}

#[test]
fn edit_label_starts_inline_editing_and_format_shortcut_toggles_the_panel() {
    let (app, id) = app_with_shape();
    let mut h = harness(app);
    click(&mut h, Role::Button, "Edit label");
    assert_eq!(
        h.state().doc().unwrap().view.editing_board_object(),
        Some(id)
    );
    close_popup(&mut h);

    assert!(!h.state().settings.show_format_panel);
    click(&mut h, Role::Button, "More formatting options");
    assert!(h.state().settings.show_format_panel);
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "More formatting options")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    click(&mut h, Role::Button, "More formatting options");
    assert!(!h.state().settings.show_format_panel);
}

#[test]
fn connectors_get_the_same_label_and_format_shortcuts() {
    let (mut app, _) = app_with_shape();
    let doc = app.doc_mut().unwrap();
    let id = doc
        .doc
        .add_canvas_object(CanvasObject::connector(thinoda_core::CanvasConnector::new(
            thinoda_core::Endpoint::Point(Vec2::new(-120.0, 200.0)),
            thinoda_core::Endpoint::Point(Vec2::new(120.0, 240.0)),
        )))
        .unwrap();
    doc.view.select_board_object(id);
    let mut h = harness(app);
    assert!(h.query_by_label("Change shape").is_none());
    assert!(h.query_by_label("Connector route").is_some());
    click(&mut h, Role::Button, "Edit label");
    assert_eq!(
        h.state().doc().unwrap().view.editing_board_object(),
        Some(id)
    );
}

#[cfg(feature = "gpu-tests")]
#[test]
fn shape_context_visual_previews() {
    let Some(directory) = std::env::var_os("THINODA_SHAPE_VISUAL_DIR") else {
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    std::fs::create_dir_all(&directory).unwrap();
    for dark in [false, true] {
        for (size, width) in [
            (vec2(1200.0, 700.0), "wide"),
            (vec2(320.0, 240.0), "compact"),
        ] {
            let (mut app, _) = app_with_shape();
            app.settings.theme = if dark {
                thinoda_platform::settings::ThemeMode::Dark
            } else {
                thinoda_platform::settings::ThemeMode::Light
            };
            let mut h = Harness::builder()
                .wgpu()
                .with_size(size)
                .with_step_dt(1.0 / 60.0)
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            h.run_steps(6);
            let theme = if dark { "dark" } else { "light" };
            h.render()
                .expect("shape toolbar render")
                .save(directory.join(format!("shape-toolbar-{theme}-{width}.png")))
                .unwrap();
            click(&mut h, Role::Button, "Text Color");
            h.render()
                .expect("shape text color render")
                .save(directory.join(format!("shape-text-{theme}-{width}.png")))
                .unwrap();
            h.get_by_label("Custom color").scroll_to_me();
            h.run_steps(4);
            h.get_by_label("Custom color").click();
            h.run_steps(5);
            h.render()
                .expect("shape custom text color render")
                .save(directory.join(format!("shape-custom-{theme}-{width}.png")))
                .unwrap();
        }
    }
}

#[cfg(feature = "gpu-tests")]
#[test]
fn rich_shape_label_visual_previews() {
    let Some(directory) = std::env::var_os("THINODA_SHAPE_VISUAL_DIR") else {
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    std::fs::create_dir_all(&directory).unwrap();
    for dark in [false, true] {
        for (size, width) in [
            (vec2(1200.0, 700.0), "wide"),
            (vec2(320.0, 240.0), "compact"),
        ] {
            let (mut app, id) = app_with_shape();
            app.settings.theme = if dark {
                thinoda_platform::settings::ThemeMode::Dark
            } else {
                thinoda_platform::settings::ThemeMode::Light
            };
            let text = "Wide WWWW narrow iiii\nsecond line";
            let mut rich = thinoda_core::InlineText::default();
            rich.update_range(text, 5..9, |style| style.bold = Some(true))
                .unwrap();
            rich.update_range(text, 17..21, |style| style.italic = Some(true))
                .unwrap();
            rich.paragraphs.push(thinoda_core::InlineParagraph {
                index: 1,
                list: thinoda_core::ListKind::Bulleted,
            });
            app.doc_mut()
                .unwrap()
                .doc
                .update_canvas_object("Rich label", id, |object| {
                    if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
                        *label = text.into();
                    }
                    object.label_rich_text = Some(std::sync::Arc::new(rich));
                })
                .unwrap();
            let mut h = Harness::builder()
                .wgpu()
                .with_size(size)
                .with_step_dt(1.0 / 60.0)
                .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            h.run_steps(6);
            let theme = if dark { "dark" } else { "light" };
            h.render()
                .expect("rich shape render")
                .save(directory.join(format!("rich-shape-{theme}-{width}.png")))
                .unwrap();
            let doc = h.state_mut().doc_mut().unwrap();
            assert!(doc.view.begin_board_label(&doc.doc, id));
            h.run_steps(6);
            h.render()
                .expect("rich label editor render")
                .save(directory.join(format!("rich-editor-{theme}-{width}.png")))
                .unwrap();
        }
    }
}

fn open_arrange(h: &mut Harness<'_, ThinodaApp>) {
    open_compact_menu(h);
    h.get_by_role_and_label(Role::Button, "Arrange").click();
    h.run_steps(4);
}

#[test]
fn arrange_geometry_sets_exact_position_size_and_rotation_with_one_undo_each() {
    let (app, id) = app_with_shape();
    let mut h = harness(app);
    let before = h.state().doc().unwrap().doc.workbook().clone();
    open_arrange(&mut h);
    let original = object(h.state(), id).rect;
    let set = |h: &mut Harness<'_, ThinodaApp>, label: &str, value: f64| {
        h.get_by_role_and_label(Role::SpinButton, label)
            .set_value_accesskit(value);
        h.run_steps(3);
    };
    set(&mut h, "Left", 100.0);
    assert_eq!(
        object(h.state(), id).rect.min,
        Vec2::new(100.0, original.min.y)
    );
    assert_eq!(object(h.state(), id).rect.size, original.size);
    assert_eq!(h.state().doc().unwrap().doc.undo_label(), Some("Geometry"));
    set(&mut h, "Width", 240.0);
    assert_eq!(object(h.state(), id).rect.size.x, 240.0);
    set(&mut h, "Rotation", 30.0);
    assert_eq!(object(h.state(), id).rotation, 30.0);

    // Typing only commits when the edit completes.
    h.get_by_role_and_label(Role::SpinButton, "Top").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("-50".into()));
    h.run_steps(3);
    assert_eq!(object(h.state(), id).rect.min.y, original.min.y);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(object(h.state(), id).rect.min.y, -50.0);

    for _ in 0..4 {
        undo(&mut h);
    }
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    assert!(h.state().toasts.is_empty());
}

#[test]
fn arrange_geometry_is_not_offered_for_grouped_or_multiple_objects() {
    let (mut app, id) = app_with_shape();
    let other = app
        .doc_mut()
        .unwrap()
        .doc
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Ellipse,
            BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(80.0, 60.0)),
        ))
        .unwrap();
    let doc = app.doc_mut().unwrap();
    doc.view.board_selection = vec![id, other];
    let mut h = harness(app);
    open_arrange(&mut h);
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Left")
            .is_none()
    );
    {
        let doc = h.state_mut().doc_mut().unwrap();
        doc.doc
            .group_board_members(&[
                thinoda_core::board::BoardMember::Object(id),
                thinoda_core::board::BoardMember::Object(other),
            ])
            .unwrap();
        doc.view.select_board_object(id);
    }
    h.run_steps(6);
    open_arrange(&mut h);
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Left")
            .is_none()
    );
}

#[test]
fn arrange_card_geometry_preserves_top_left_and_is_undoable() {
    for kind in [
        thinoda_core::CardKind::Sticky,
        thinoda_core::CardKind::Text,
        thinoda_core::CardKind::Image,
    ] {
        let (app, id) = app_with_card(kind);
        let mut h = harness(app);
        let before = h.state().doc().unwrap().doc.workbook().clone();
        open_arrange(&mut h);
        for (label, value) in [
            ("Left", 100.0),
            ("Top", 80.0),
            ("Width", 240.0),
            ("Height", 160.0),
            ("Rotation", 30.0),
        ] {
            h.get_by_role_and_label(Role::SpinButton, label)
                .set_value_accesskit(value);
            h.run_steps(3);
        }

        let topic = h.state().doc().unwrap().doc.sheet().topic(id).unwrap();
        let card = topic.card.unwrap();
        assert_eq!(topic.position, Some(Vec2::new(220.0, 160.0)));
        assert_eq!(card.size, Vec2::new(240.0, 160.0));
        assert_eq!(card.rotation, 30.0);
        assert_eq!(h.state().doc().unwrap().doc.undo_label(), Some("Geometry"));
        for _ in 0..5 {
            undo(&mut h);
        }
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        assert!(h.state().toasts.is_empty());
    }
}

#[test]
fn arrange_card_geometry_rejects_locked_grouped_and_out_of_bounds_edits() {
    use thinoda_core::board::{BoardMember, MAX_BOARD_COORDINATE};
    let (mut app, id) = app_with_card(thinoda_core::CardKind::Sticky);
    let card = BoardMember::Card(id);
    let other = app
        .doc_mut()
        .unwrap()
        .doc
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            BoardRect::from_center_size(Vec2::new(300.0, 0.0), Vec2::new(80.0, 60.0)),
        ))
        .unwrap();
    let group = app
        .doc_mut()
        .unwrap()
        .doc
        .group_board_members(&[card, BoardMember::Object(other)])
        .unwrap();
    let mut h = harness(app);
    if let Some(arrange) = h.query_by_role_and_label(Role::Button, "Arrange") {
        arrange.click();
        h.run_steps(4);
    }
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Left")
            .is_none()
    );
    h.state_mut()
        .doc_mut()
        .unwrap()
        .doc
        .ungroup_board_members(group)
        .unwrap();
    h.state_mut()
        .doc_mut()
        .unwrap()
        .doc
        .set_board_members_locked(&[card], true)
        .unwrap();
    h.run_steps(5);
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Left")
            .is_none()
    );
    h.state_mut()
        .doc_mut()
        .unwrap()
        .doc
        .set_board_members_locked(&[card], false)
        .unwrap();
    h.run_steps(5);
    let before = h.state().doc().unwrap().doc.workbook().clone();
    open_arrange(&mut h);
    h.get_by_role_and_label(Role::SpinButton, "Left")
        .set_value_accesskit(f64::from(MAX_BOARD_COORDINATE));
    h.run_steps(3);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    assert!(!h.state().toasts.is_empty());
}

#[test]
fn arrange_card_geometry_hides_rotation_for_sankey_connections() {
    let (mut app, id) = app_with_card(thinoda_core::CardKind::Sticky);
    let doc = app.doc_mut().unwrap();
    let other = doc
        .doc
        .add_card(
            "Other",
            Vec2::new(300.0, 0.0),
            thinoda_core::Card::new(thinoda_core::CardKind::Sticky, Vec2::new(180.0, 120.0)),
        )
        .unwrap();
    let mut connector = thinoda_core::CanvasConnector::new(
        thinoda_core::Endpoint::Topic(id),
        thinoda_core::Endpoint::Topic(other),
    );
    connector.sankey = Some(thinoda_core::sankey::Flow { weight: Some(1) });
    doc.doc
        .edit_sheet("Sankey", |sheet| {
            sheet.sankey = Some(thinoda_core::sankey::SankeySettings::default());
            sheet
                .add_canvas_object(CanvasObject::connector(connector))
                .map_err(thinoda_core::EditError::Invalid)?;
            Ok(())
        })
        .unwrap();
    doc.view.select_only(id);
    let mut h = harness(app);
    open_arrange(&mut h);
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Left")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::SpinButton, "Rotation")
            .is_none()
    );
}

#[test]
fn compact_inspector_rail_opens_one_tab_and_closes_the_pane() {
    let mut app = ThinodaApp::headless();
    app.settings.ai.enabled = false;
    app.settings.show_format_panel = false;
    app.new_doc(templates::instantiate("blank-canvas"));
    let mut h = harness_with_size(app, vec2(390.0, 800.0));
    h.run_steps(4);
    assert!(
        h.query_by_role_and_label(Role::Button, "Format Panel")
            .is_none()
    );

    h.get_by_role_and_label(Role::Button, "Data panel").click();
    h.run_steps(4);
    assert!(h.state().doc().unwrap().compact_inspector);
    assert_eq!(h.state().format_tab, crate::app::FormatTab::Data);
    assert!(
        h.query_by_role_and_label(Role::Button, "Close panel")
            .is_some()
    );

    h.get_by_role_and_label(Role::Button, "Style panel").click();
    h.run_steps(4);
    assert!(h.state().doc().unwrap().compact_inspector);
    assert_eq!(h.state().format_tab, crate::app::FormatTab::Style);

    h.get_by_role_and_label(Role::Button, "Style panel").click();
    h.run_steps(4);
    assert!(!h.state().doc().unwrap().compact_inspector);

    h.get_by_role_and_label(Role::Button, "Stencils panel")
        .click();
    h.run_steps(4);
    assert!(h.state().doc().unwrap().compact_inspector);
    h.get_by_role_and_label(Role::Button, "Close panel").click();
    h.run_steps(4);
    assert!(!h.state().doc().unwrap().compact_inspector);
}

#[test]
fn compact_inspector_tabs_fit_the_phone_width() {
    let mut app = ThinodaApp::headless();
    app.settings.ai.enabled = false;
    app.settings.show_format_panel = false;
    app.new_doc(templates::instantiate("mind-map"));
    let root = app.doc().unwrap().doc.sheet().root;
    app.doc_mut().unwrap().view.selection = vec![root];
    let mut h = harness_with_size(app, vec2(390.0, 800.0));
    h.run_steps(4);
    for rail in ["Style panel", "Data panel", "Map panel", "Stencils panel"] {
        h.get_by_role_and_label(Role::Button, rail).click();
        h.run_steps(6);
        let close = h.get_by_role_and_label(Role::Button, "Close panel").rect();
        let rail_rect = h.get_by_role_and_label(Role::Button, rail).rect();
        let canvas = h.get_by_label("Mind map canvas").rect();
        let wide: Vec<_> = h
            .query_all_by(|n| {
                n.bounding_box()
                    .is_some_and(|b| b.y0 < 765.0 && b.x1 > 390.0 && b.width() < 390.0)
            })
            .map(|n| format!("{:?}", n.accesskit_node().label()))
            .collect();
        assert!(wide.is_empty(), "{rail} overflows the phone: {wide:?}");
        assert!(close.right() <= 390.0, "{rail}: {close:?}");
        // The pane opens below the map, which keeps its width.
        assert!(canvas.width() > 360.0, "{rail}: {canvas:?}");
        assert!(close.top() >= canvas.bottom(), "{rail}: {close:?}");
        assert!(rail_rect.right() <= canvas.right(), "{rail}: {rail_rect:?}");
    }
}

#[test]
fn wide_layout_keeps_header_toggles_and_has_no_inspector_rail() {
    let mut app = ThinodaApp::headless();
    app.settings.ai.enabled = false;
    app.settings.show_format_panel = false;
    app.new_doc(templates::instantiate("blank-canvas"));
    let mut h = harness(app);
    h.run_steps(4);
    assert!(
        h.query_by_role_and_label(Role::Button, "Format Panel")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Stencils panel")
            .is_none()
    );
}
