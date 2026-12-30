use super::*;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

fn scheduled_app() -> (ThinodaApp, TopicId) {
    let mut app = ThinodaApp::headless();
    let topic = app.doc().unwrap().view.primary().unwrap();
    app.doc_mut()
        .unwrap()
        .doc
        .set_task(
            topic,
            Some(Task {
                start_date: Some("2026-10-26".parse().unwrap()),
                duration_days: Some(5),
                progress_percent: 30,
                priority: None,
            }),
        )
        .unwrap();
    (app, topic)
}

fn launch_plan(scheduled: bool) -> ThinodaApp {
    let mut sheet = thinoda_core::Sheet::new("Release plan", "Field guide");
    let start: LocalDate = "2026-10-19".parse().unwrap();
    let mut previous = None;
    let mut branch = sheet.root;
    for (title, duration, progress) in [
        ("Research", 3, 100),
        ("Review reader interviews", 2, 100),
        ("Choose the first three routes", 1, 100),
        ("Production", 5, 65),
        ("Draw the maps", 4, 50),
        ("Edit the walking notes", 3, 25),
        ("Publication", 2, 0),
        ("Proof the print edition", 3, 0),
        ("Publish the online edition", 1, 0),
    ] {
        let group = matches!(title, "Research" | "Production" | "Publication");
        let topic = sheet.add_child(if group { sheet.root } else { branch }, None, title);
        if group {
            branch = topic;
        } else {
            sheet.set_todo(topic, Some(progress == 100)).unwrap();
        }
        sheet
            .set_task(
                topic,
                Some(Task {
                    start_date: Some(start),
                    duration_days: Some(duration),
                    progress_percent: progress,
                    priority: None,
                }),
            )
            .unwrap();
        if let Some(predecessor) = previous {
            sheet
                .scheduling
                .dependencies
                .push(thinoda_core::TaskDependency {
                    predecessor,
                    successor: topic,
                });
        }
        previous = Some(topic);
    }
    let later = sheet.add_child(branch, None, "Collect feedback");
    sheet.set_task(later, Some(Task::default())).unwrap();
    if !scheduled {
        sheet.scheduling = Default::default();
    }
    let mut app = ThinodaApp::headless();
    app.settings.studio_workspace = Some(true);
    app.settings.show_format_panel = false;
    let doc = app.doc_mut().unwrap();
    doc.doc.replace(thinoda_core::Workbook::new(sheet));
    doc.doc.mark_saved();
    doc.view.reset();
    doc.view
        .select_only(doc.doc.sheet().children(doc.doc.sheet().root)[1]);
    app
}

fn chart(mut app: ThinodaApp, size: egui::Vec2) -> Harness<'static, ThinodaApp> {
    app.open_gantt();
    let (key, sheet) = app.gantt.owner.clone().unwrap();
    let mut h = Harness::builder()
        .with_size(size)
        .with_context_setup(crate::install_context)
        .build_ui_state(
            move |ui, app: &mut ThinodaApp| {
                app.apply_appearance(ui.ctx());
                app.gantt_ui(ui, &key, sheet, false);
                app.planning_dialog(ui.ctx());
            },
            app,
        );
    h.run_steps(4);
    h
}

#[cfg(feature = "gpu-tests")]
#[test]
fn review_outline_and_schedule() {
    let Some(directory) = std::env::var_os("THINODA_STUDIO_VISUAL_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&directory).unwrap();
    for (suffix, size, theme) in [
        (
            "desktop",
            egui::vec2(1130.0, 720.0),
            thinoda_platform::settings::ThemeMode::Dark,
        ),
        (
            "phone",
            egui::vec2(390.0, 844.0),
            thinoda_platform::settings::ThemeMode::Light,
        ),
    ] {
        for view in ["outliner", "gantt", "empty-gantt"] {
            let mut app = launch_plan(view != "empty-gantt");
            app.settings.theme = theme;
            let mut h = if view == "outliner" {
                app.mode = crate::app::CenterMode::Outliner;
                Harness::builder()
                    .with_size(size)
                    .with_context_setup(crate::install_context)
                    .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app)
            } else {
                chart(app, size)
            };
            h.run_steps(6);
            h.render()
                .unwrap()
                .save(directory.join(format!("{view}-{suffix}.png")))
                .unwrap();
        }
    }
}

#[test]
fn compact_chart_freezes_task_controls_and_ruler_and_fits_the_last_bar() {
    let mut h = chart(launch_plan(true), vec2(390.0, 844.0));
    let before = h.state().doc().unwrap().doc.workbook().clone();
    let research = before.active().children(before.active().root)[0];
    let visible_text = |h: &Harness<'_, ThinodaApp>, label: &str| {
        h.output()
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    shape
                        .clip_rect
                        .expand(1.0)
                        .contains_rect(rect)
                        .then_some(rect)
                }
                _ => None,
            })
    };
    let title = h.get_by_role_and_label(Role::Button, "Research").rect();
    let progress = h
        .get_by_role_and_label(Role::Slider, "Progress: Research")
        .rect();
    assert!(progress.top() >= title.bottom());
    assert!(visible_text(&h, "October 2026").is_some());
    h.hover_at(title.right_center() + vec2(36.0, 0.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(-500.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(16);
    assert!(visible_text(&h, "October 2026").is_none());
    assert!(visible_text(&h, "November 2026").is_some());
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "Research").rect(),
        title
    );
    let slider = h.get_by_role_and_label(Role::Slider, "Progress: Research");
    assert_eq!(slider.rect(), progress);
    slider.click();
    h.run_steps(4);
    assert!(
        h.state().doc().unwrap().doc.sheet().scheduling.tasks[&research].progress_percent < 100
    );
    h.get_by_label("Undo").click();
    h.run_steps(4);
    h.get_by_label("Fit timeline").click();
    h.run_steps(12);
    for label in ["Research", "Publish the online edition"] {
        let row = h.get_by_role_and_label(Role::Button, label).rect();
        assert!(
            h.output().shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(bar)
                if bar.rect.height() == 20.0 && bar.rect.left() > row.right()
                    && row.y_range().contains(bar.rect.center().y)
                    && shape.clip_rect.contains_rect(bar.rect))
            }),
            "dated bar for {label} must fit in the chart"
        );
    }
    h.set_size(vec2(390.0, 320.0));
    h.run_steps(4);
    let heading = visible_text(&h, "Task").unwrap();
    h.get_by_role_and_label(Role::Button, "Collect feedback")
        .focus();
    h.run_steps(16);
    assert_eq!(visible_text(&h, "Task"), Some(heading));
    assert!(visible_text(&h, "Unscheduled").is_some());
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
}

#[test]
fn first_task_picker_search_opens_a_draft_and_undo_returns_to_the_picker() {
    let mut h = chart(launch_plan(false), vec2(540.0, 640.0));
    let before = h.state().doc().unwrap().doc.workbook().clone();
    h.get_by_label("Plan your first task");
    h.get_by_label("Search topics").click();
    h.run_steps(2);
    h.get_by_label("Search topics").type_text("WALKING");
    h.run_steps(3);
    assert!(
        h.query_by_role_and_label(Role::Button, "Research")
            .is_none()
    );
    h.get_by_role_and_label(Role::Button, "Edit the walking notes")
        .focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(5);
    let doc = h.state().doc().unwrap();
    let topic = doc.view.primary().unwrap();
    assert_eq!(
        doc.doc.sheet().topics[&topic].title,
        "Edit the walking notes"
    );
    assert!(h.state().planning.editing());
    assert_eq!(doc.doc.workbook(), &before);
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(5);
    assert_eq!(
        h.state().doc().unwrap().doc.sheet().scheduling.tasks[&topic],
        Task::default()
    );
    assert!(h.query_by_label("Timeline zoom").is_none());
    let name = h
        .get_by_role_and_label(Role::Button, "Edit the walking notes")
        .rect();
    assert!(name.width() > h.ctx.content_rect().width() * 0.6);
    h.get_by_label("Undo").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Research");
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
}

#[test]
fn embedded_chart_edits_only_the_opening_document_and_closes_without_closing_tabs() {
    let mut app = launch_plan(true);
    app.open_gantt();
    let first = app.active;
    let root = app.doc().unwrap().doc.sheet().root;
    app.new_doc(thinoda_core::Workbook::default());
    let other = app.active;
    let before = app.doc().unwrap().doc.workbook().clone();
    let mut h = Harness::builder()
        .with_size(vec2(850.0, 680.0))
        .with_context_setup(|ctx| {
            crate::install_context(ctx);
            ctx.set_embed_viewports(true);
        })
        .build_ui_state(
            |ui, app: &mut ThinodaApp| {
                app.planning_dialog(ui.ctx());
                app.gantt_window(ui.ctx());
            },
            app,
        );
    h.run_steps(5);
    h.get_by_label("Add task").click();
    h.run_steps(4);
    assert!(
        h.query_by_role_and_label(Role::Button, "Research")
            .is_none()
    );
    h.get_by_role_and_label(Role::Button, "Field guide").click();
    h.run_steps(5);
    assert_eq!(h.state().docs[first].view.primary(), Some(root));
    assert!(
        !h.state().docs[first]
            .doc
            .sheet()
            .scheduling
            .tasks
            .contains_key(&root)
    );
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(4);
    assert!(
        h.state().docs[first]
            .doc
            .sheet()
            .scheduling
            .tasks
            .contains_key(&root)
    );
    h.get_by_label("Close Window").click();
    h.run_steps(4);
    assert!(h.state().gantt.owner.is_none());
    assert_eq!(h.state().docs.len(), 2);
    assert_eq!(h.state().active, other);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
}

#[test]
fn chart_move_resize_and_progress_share_one_undoable_document() {
    let (mut app, topic) = scheduled_app();
    let ctx = Context::default();
    let doc = app.doc().unwrap();
    let key = doc.key.clone();
    let before = doc.doc.workbook().clone();
    let task = doc.doc.sheet().scheduling.tasks[&topic].clone();
    let computed = doc.doc.sheet().compute_schedule().unwrap()[&topic];
    let calendar = doc.doc.sheet().scheduling.calendar.clone();
    let moved = drag_task(&task, computed, &calendar, 7, false).unwrap();
    app.apply_gantt_task(
        &ctx,
        &key,
        0,
        app.doc().unwrap().doc.state_id(),
        topic,
        moved,
    )
    .unwrap();
    assert_eq!(app.docs.len(), 1);
    let doc = app.doc_mut().unwrap();
    assert_eq!(
        doc.doc.sheet().compute_schedule().unwrap()[&topic]
            .start_date
            .unwrap()
            .to_string(),
        "2026-11-02"
    );
    doc.doc.undo();
    assert_eq!(doc.doc.workbook(), &before);
    let resized = drag_task(&task, computed, &calendar, 3, true).unwrap();
    assert_eq!(resized.duration_days, Some(6));
    app.apply_gantt_task(
        &ctx,
        &key,
        0,
        app.doc().unwrap().doc.state_id(),
        topic,
        resized,
    )
    .unwrap();
    app.doc_mut().unwrap().doc.undo();
    let mut progress = task;
    progress.progress_percent = 90;
    app.apply_gantt_task(
        &ctx,
        &key,
        0,
        app.doc().unwrap().doc.state_id(),
        topic,
        progress,
    )
    .unwrap();
    assert_eq!(
        app.doc().unwrap().doc.sheet().scheduling.tasks[&topic].progress_percent,
        90
    );
    app.doc_mut().unwrap().doc.undo();
    assert_eq!(app.doc().unwrap().doc.workbook(), &before);
}

#[test]
fn stale_or_invalid_chart_edits_cannot_change_the_map() {
    let (mut app, topic) = scheduled_app();
    let ctx = Context::default();
    let doc = app.doc().unwrap();
    let key = doc.key.clone();
    let revision = doc.doc.state_id();
    let task = doc.doc.sheet().scheduling.tasks[&topic].clone();
    let computed = doc.doc.sheet().compute_schedule().unwrap()[&topic];
    assert!(
        drag_task(
            &task,
            computed,
            &doc.doc.sheet().scheduling.calendar,
            -10,
            true
        )
        .is_err()
    );
    app.doc_mut()
        .unwrap()
        .doc
        .edit_sheet("Change", |sheet| sheet.set_title(topic, "Changed"))
        .unwrap();
    let before = app.doc().unwrap().doc.workbook().clone();
    assert!(
        app.apply_gantt_task(&ctx, &key, 0, revision, topic, task)
            .is_err()
    );
    assert_eq!(app.doc().unwrap().doc.workbook(), &before);
}

#[test]
fn chart_edit_preserves_a_pending_board_label_and_rejects_stale_task_change() {
    let (mut app, topic) = scheduled_app();
    let doc = app.doc_mut().unwrap();
    let id = doc
        .doc
        .add_canvas_object(thinoda_core::CanvasObject::shape(
            thinoda_core::ShapeKind::Rectangle,
            thinoda_core::Rect::from_center_size(
                thinoda_core::Vec2::ZERO,
                thinoda_core::Vec2::new(120.0, 80.0),
            ),
        ))
        .unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 800.0))
        .build_ui_state(
            |ui, app: &mut ThinodaApp| {
                let doc = app.doc_mut().unwrap();
                thinoda_canvas::MapCanvas::show(ui, &mut doc.doc, &mut doc.view);
            },
            app,
        );
    h.run_steps(3);
    let doc = h.state_mut().doc_mut().unwrap();
    assert!(doc.view.begin_board_label(&doc.doc, id));
    h.run_steps(2);
    h.get_by_label("Board object label")
        .type_text("Pending label");
    h.run_steps(2);
    let doc = h.state().doc().unwrap();
    assert!(doc.view.has_board_label_changes());
    let key = doc.key.clone();
    let revision = doc.doc.state_id();
    let mut task = doc.doc.sheet().scheduling.tasks[&topic].clone();
    task.progress_percent = 90;
    let ctx = h.ctx.clone();
    assert!(
        h.state_mut()
            .apply_gantt_task(&ctx, &key, 0, revision, topic, task)
            .is_err()
    );
    let doc = h.state().doc().unwrap();
    assert_eq!(
        doc.doc.sheet().canvas.object(id).unwrap().label(),
        "Pending label"
    );
    assert_eq!(
        doc.doc.sheet().scheduling.tasks[&topic].progress_percent,
        30
    );
}

#[test]
fn chart_projection_does_not_create_a_document_owner() {
    let (mut app, _) = scheduled_app();
    let before = app.doc().unwrap().doc.workbook().clone();
    app.open_gantt();
    let (key, sheet) = app.gantt.owner.clone().unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 500.0))
        .build_ui_state(
            |ui, app: &mut ThinodaApp| app.gantt_ui(ui, &key, sheet, false),
            app,
        );
    harness.run_steps(3);
    assert_eq!(harness.state().docs.len(), 1);
    assert_eq!(harness.state().doc().unwrap().doc.workbook(), &before);
}

#[test]
fn focused_chart_limits_commands_and_close_targets_only_its_viewport() {
    let (mut app, _) = scheduled_app();
    let ctx = Context::default();
    app.open_gantt();
    let (key, sheet) = app.gantt.owner.clone().unwrap();
    let viewport = egui::ViewportId::from_hash_of(("gantt", &key, sheet));
    app.current_viewport = viewport;
    assert!(app.command_available(&Cmd::CloseWindow));
    assert!(app.command_available(&Cmd::Canvas(thinoda_canvas::Action::Undo)));
    assert!(!app.command_available(&Cmd::Canvas(thinoda_canvas::Action::Delete)));
    assert!(!app.command_available(&Cmd::CloseTab(0)));
    let before = app.doc().unwrap().doc.workbook().clone();
    let mut input = egui::RawInput {
        viewport_id: viewport,
        ..Default::default()
    };
    input
        .viewports
        .insert(viewport, egui::ViewportInfo::default());
    let mut output = ctx.run_ui(input, |_| app.exec(&ctx, Cmd::CloseWindow));
    output.textures_delta.clear();
    assert!(
        output.viewport_output[&viewport]
            .commands
            .contains(&egui::ViewportCommand::Close)
    );
    assert_eq!(app.docs.len(), 1);
    assert_eq!(app.doc().unwrap().doc.workbook(), &before);
}

#[test]
fn chart_outputs_use_schedule_and_preserve_the_map() {
    let (app, _) = scheduled_app();
    let sheet = app.doc().unwrap().doc.sheet();
    let before = sheet.clone();
    assert!(
        ThinodaApp::gantt_bytes(sheet, "svg")
            .unwrap()
            .starts_with(b"<svg")
    );
    assert!(
        ThinodaApp::gantt_bytes(sheet, "pdf")
            .unwrap()
            .starts_with(b"%PDF")
    );
    assert!(
        ThinodaApp::gantt_bytes(sheet, "png")
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    let csv = String::from_utf8(ThinodaApp::gantt_bytes(sheet, "csv").unwrap()).unwrap();
    assert!(csv.contains("2026-10-26"));
    assert!(csv.contains("2026-10-30"));
    assert!(ThinodaApp::gantt_bytes(sheet, "unsupported").is_err());
    assert_eq!(sheet, &before);
}

#[test]
fn bar_drag_accumulates_motion_and_commits_only_once_on_release() {
    let (mut app, topic) = scheduled_app();
    app.open_gantt();
    let (key, sheet) = app.gantt.owner.clone().unwrap();
    let before = app.doc().unwrap().doc.workbook().clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 600.0))
        .build_ui_state(
            |ui, app: &mut ThinodaApp| app.gantt_ui(ui, &key, sheet, false),
            app,
        );
    h.run_steps(3);
    let bar = h
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.width() - 90.0).abs() < 0.1
                    && (rect.rect.height() - 20.0).abs() < 0.1 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("five-day task bar");
    let start = bar.left_center() + egui::vec2(12.0, 0.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(start));
    h.event(button(start, true));
    h.run_steps(1);
    let middle = start + egui::vec2(36.0, 0.0);
    h.event(egui::Event::PointerMoved(middle));
    h.run_steps(1);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    let finish = start + egui::vec2(72.0, 0.0);
    h.event(egui::Event::PointerMoved(finish));
    h.run_steps(1);
    h.event(button(finish, false));
    h.run_steps(3);
    assert_eq!(
        h.state().doc().unwrap().doc.sheet().scheduling.tasks[&topic]
            .start_date
            .unwrap()
            .to_string(),
        "2026-10-30"
    );
    h.state_mut().doc_mut().unwrap().doc.undo();
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    h.run_steps(3);
    let grip = bar.right_center() - vec2(2.0, 0.0);
    let resized = grip + vec2(54.0, 0.0);
    h.event(egui::Event::PointerMoved(grip));
    h.event(button(grip, true));
    h.run_steps(1);
    h.event(egui::Event::PointerMoved(resized));
    h.run_steps(1);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    h.event(button(resized, false));
    h.run_steps(3);
    assert_eq!(
        h.state().doc().unwrap().doc.sheet().scheduling.tasks[&topic].duration_days,
        Some(6)
    );
    h.state_mut().doc_mut().unwrap().doc.undo();
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    h.run_steps(3);
    h.event(egui::Event::PointerMoved(start));
    h.event(button(start, true));
    h.run_steps(1);
    h.event(egui::Event::PointerMoved(middle));
    h.run_steps(1);
    h.event(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    h.event(button(middle, false));
    h.run_steps(3);
    assert_eq!(
        h.state().doc().unwrap().doc.workbook(),
        &before,
        "Escape cancels the whole gesture"
    );

    h.event(egui::Event::PointerMoved(start));
    h.event(button(start, true));
    h.run_steps(1);
    h.event(egui::Event::PointerMoved(middle));
    h.run_steps(1);
    h.state_mut()
        .doc_mut()
        .unwrap()
        .doc
        .edit_sheet("Concurrent change", |sheet| {
            sheet.set_title(topic, "Changed elsewhere")
        })
        .unwrap();
    let concurrent = h.state().doc().unwrap().doc.workbook().clone();
    h.event(button(middle, false));
    h.run_steps(3);
    assert_eq!(
        h.state().doc().unwrap().doc.workbook(),
        &concurrent,
        "An old pointer gesture cannot overwrite a newer revision"
    );
}

#[test]
fn dragging_a_bar_to_a_nonworking_day_shows_a_readable_notice() {
    let (mut app, _) = scheduled_app();
    app.open_gantt();
    let (key, sheet) = app.gantt.owner.clone().unwrap();
    let before = app.doc().unwrap().doc.workbook().clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 600.0))
        .build_ui_state(
            |ui, app: &mut ThinodaApp| app.gantt_ui(ui, &key, sheet, false),
            app,
        );
    h.run_steps(3);
    let bar = h
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.width() - 90.0).abs() < 0.1
                    && (rect.rect.height() - 20.0).abs() < 0.1 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("five-day task bar");
    let day = vec2(18.0, 0.0);
    // Monday 2026-10-26 to Friday 2026-10-30; each drag ends on Saturday 2026-10-31.
    for (grip, days, key) in [
        (
            bar.left_center() + vec2(12.0, 0.0),
            5.0,
            thinoda_core::schedule::START_NOT_WORKING_DAY_ERROR,
        ),
        (
            bar.right_center() - vec2(2.0, 0.0),
            1.0,
            thinoda_core::schedule::FINISH_NOT_WORKING_DAY_ERROR,
        ),
    ] {
        let target = grip + day * days;
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.event(egui::Event::PointerMoved(grip));
        h.event(button(grip, true));
        h.run_steps(1);
        h.event(egui::Event::PointerMoved(target));
        h.run_steps(1);
        h.event(button(target, false));
        h.run_steps(3);
        // Other tests switch the process-wide language, so accept any translation.
        let notice = h.state().toasts.texts().last().unwrap_or_default();
        assert!(
            crate::i18n::Lang::ALL.iter().any(|&language| {
                crate::i18n::t_in(language, key).replace("{date}", "2026-10-31") == notice
            }),
            "{notice}"
        );
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    }
}
