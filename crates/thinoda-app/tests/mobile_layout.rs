//! Menus, dialogs, bars and panes on phones and tablets, in both layouts.
//! The locale is shared by all egui contexts within this test process.

use std::sync::Mutex;

use egui::{Rect, Vec2, accesskit::Role, os::OperatingSystem, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use thinoda_app::{
    ThinodaApp,
    app::{Cmd, Services},
    i18n::t,
};
use thinoda_canvas::BoardTool;
use thinoda_platform::settings::{Language, Settings, ThemeMode};
use thinoda_ui::Bar;

static LOCALE: Mutex<()> = Mutex::new(());

const PHONES: [Vec2; 3] = [vec2(360.0, 640.0), vec2(390.0, 844.0), vec2(844.0, 390.0)];
const TABLETS: [Vec2; 2] = [vec2(768.0, 1024.0), vec2(1180.0, 820.0)];

fn editor(size: Vec2, studio: bool, language: Language) -> Harness<'static, ThinodaApp> {
    let mut app = ThinodaApp::new(
        Settings {
            language,
            theme: ThemeMode::Light,
            studio_workspace: Some(studio),
            ..Default::default()
        },
        Services::default(),
        &[],
    );
    app.exec(&egui::Context::default(), Cmd::New);
    let mut os_set = false;
    let mut h = Harness::builder().with_size(size).build_ui_state(
        move |ui, app: &mut ThinodaApp| {
            if !os_set {
                ui.ctx().set_os(OperatingSystem::IOS);
                thinoda_ui::theme::install(
                    ui.ctx(),
                    thinoda_ui::ThemeMode::Light,
                    egui::Color32::from_rgb(46, 124, 246),
                );
                os_set = true;
            }
            app.draw(ui);
        },
        app,
    );
    h.run_steps(6);
    h
}

fn dialogs() -> Vec<(&'static str, Cmd)> {
    vec![
        ("find", Cmd::Find),
        ("replace", Cmd::FindReplace),
        ("settings", Cmd::Settings),
        ("about", Cmd::About),
        ("shortcuts", Cmd::Shortcuts),
        ("guide", Cmd::UserGuide),
        ("palette", Cmd::Palette),
        ("sheet templates", Cmd::SheetTemplates),
        ("rename", Cmd::RenameSheet),
        ("labels", Cmd::Labels),
        ("print", Cmd::Print),
        ("masked copy", Cmd::MaskedCopy),
        ("gantt", Cmd::Gantt),
        ("calendar", Cmd::WorkCalendar),
        ("task", Cmd::TaskPlanning),
        ("zones", Cmd::Zones),
        ("slides", Cmd::EditPresentation),
        ("chat", Cmd::AiChat),
        ("theme", Cmd::EditCustomTheme),
        ("quick style", Cmd::SaveQuickStyle),
        ("draw.io", Cmd::ImportDrawioLink),
        ("symbols", Cmd::ToggleSymbolsPanel),
        ("layers", Cmd::BoardLayers),
        ("pen", Cmd::BoardTool(BoardTool::Pen)),
    ]
}

#[test]
fn no_button_leaves_the_screen_or_is_squeezed_on_phones_and_tablets() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut problems = Vec::new();
    for size in PHONES.into_iter().chain(TABLETS) {
        for studio in [true, false] {
            for (name, cmd) in dialogs() {
                let mut h = editor(size, studio, Language::German);
                let doc = h.state_mut().doc_mut().unwrap();
                let root = doc.doc.sheet().root;
                let topic = doc.doc.sheet().children(root)[0];
                doc.view.select_only(topic);
                h.run_steps(2);
                let ctx = h.ctx.clone();
                h.state_mut().exec(&ctx, cmd);
                h.run_steps(8);
                // The harness keeps a margin around the app.
                let right = h.ctx.content_rect().right() - 8.0;
                let status_top =
                    h.ctx.content_rect().bottom() - 8.0 - Bar::Status.height_in(&h.ctx) - 6.0;
                for node in h.query_all_by_role(Role::Button) {
                    let rect = node.rect();
                    let label = node.accesskit_node().label().unwrap_or_default();
                    // Letters below each other: the text had no room.
                    if label.chars().count() > 3 && rect.width() < 24.0 && rect.height() > 48.0 {
                        problems.push(format!("{size:?} {studio} {name}: {label} is {rect:?}"));
                    }
                    // The status bar scrolls to its other controls.
                    let scrolls = rect.top() > status_top && label != t("Zoom");
                    if !scrolls && rect.right() > right + 1.0 && rect.left() < right {
                        problems.push(format!("{size:?} {studio} {name}: {label} at {rect:?}"));
                    }
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn bars_have_finger_sized_controls_on_touch_devices_only() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    ctx.set_os(OperatingSystem::Windows);
    for bar in [Bar::Header, Bar::Toolbar, Bar::Status] {
        assert_eq!(bar.height_in(&ctx), bar.height());
    }
    thinoda_ui::widgets::set_touch_device(&ctx, true);
    assert!(Bar::Status.height_in(&ctx) > Bar::Status.height());

    for size in [PHONES[1], TABLETS[0]] {
        for studio in [true, false] {
            let h = editor(size, studio, Language::English);
            let button = h.get_by_role_and_label(Role::Button, t("New Sheet"));
            assert!(button.rect().height() >= 36.0, "{:?}", button.rect());
            let menu = h.get_by_role_and_label(Role::Button, t("Main Menu")).rect();
            assert!(menu.width() >= 40.0 && menu.height() >= 40.0, "{menu:?}");
        }
    }
}

#[test]
fn phones_open_the_format_panel_below_the_map_in_both_layouts() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for studio in [true, false] {
        let mut h = editor(PHONES[1], studio, Language::English);
        let canvas =
            |h: &Harness<'_, ThinodaApp>| -> Rect { h.state().doc().unwrap().view.canvas_rect() };
        let closed = canvas(&h);
        assert!(closed.width() > 360.0, "the map uses the full width");
        assert!(
            h.query_by_role_and_label(Role::Button, "Close panel")
                .is_none(),
            "the panel starts closed"
        );
        let ctx = h.ctx.clone();
        h.state_mut().exec(&ctx, Cmd::ToggleFormatPanel);
        h.run_steps(6);
        let open = canvas(&h);
        assert_eq!(open.width(), closed.width());
        assert!(open.height() > 200.0);
        let close = h.get_by_role_and_label(Role::Button, "Close panel");
        assert!(close.rect().top() >= open.bottom());
        close.click();
        h.run_steps(6);
        assert_eq!(canvas(&h), closed);
    }
}

#[test]
fn the_outline_stays_clear_of_the_panel_buttons_on_phones() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(PHONES[1], false, Language::English);
    let ctx = h.ctx.clone();
    h.state_mut().exec(&ctx, Cmd::ToggleOutliner);
    h.run_steps(6);
    let panels = h.get_by_role_and_label(Role::Button, "Style panel").rect();
    let rows = h
        .query_all_by_label_contains("Main Topic")
        .map(|node| node.rect())
        .filter(|rect| rect.width() > 60.0)
        .collect::<Vec<_>>();
    assert!(!rows.is_empty());
    for row in rows {
        assert!(row.right() <= panels.left(), "{row:?} below {panels:?}");
    }
}
