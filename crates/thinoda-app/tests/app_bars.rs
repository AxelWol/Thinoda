//! The header and the status bar use one kind of control: the same height, the same
//! center line and no overlap, in every workspace, view, language and width.
//! The locale is shared by all egui contexts within this test process.

use std::sync::Mutex;

use egui::{Rect, accesskit::Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use thinoda_app::{
    app::{CenterMode, Cmd, Services, ThinodaApp},
    i18n::t,
};
use thinoda_core::Workbook;
use thinoda_platform::settings::{Language, Settings};
use thinoda_ui::Bar;

static LOCALE: Mutex<()> = Mutex::new(());

fn editor(settings: Settings, docs: usize, size: egui::Vec2) -> Harness<'static, ThinodaApp> {
    let mut app = ThinodaApp::new(settings, Services::default(), &[]);
    for _ in 0..docs {
        app.new_doc(Workbook::default());
    }
    let mut h = Harness::builder()
        .with_size(size)
        .with_context_setup(|ctx| {
            ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        })
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    h.run_steps(6);
    h
}

/// All buttons in the band of the bar that contains the button `name`.
fn buttons(h: &Harness<'_, ThinodaApp>, name: &str) -> Vec<(String, Rect)> {
    let band = h
        .get_by_role_and_label(Role::Button, name)
        .rect()
        .y_range()
        .expand(4.0);
    let mut buttons: Vec<_> = h
        .query_all_by_role(Role::Button)
        .map(|node| {
            let name = node.accesskit_node().label().unwrap_or_default();
            (name, node.rect())
        })
        // Entries of the scrolled toolbox can lie below the window.
        .filter(|(_, rect)| {
            band.contains(rect.center().y) && h.ctx.content_rect().contains_rect(*rect)
        })
        .collect();
    buttons.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    buttons
}

fn assert_uniform(what: &str, buttons: &[(String, Rect)], height: f32) {
    let center = buttons[0].1.center().y;
    for (name, rect) in buttons {
        assert!(
            (rect.height() - height).abs() < 0.6,
            "{what}: {name:?} is {} high instead of {height}: {buttons:#?}",
            rect.height()
        );
        assert!(
            (rect.center().y - center).abs() < 1.1,
            "{what}: {name:?} is off the center line: {buttons:#?}"
        );
    }
}

#[test]
fn header_and_status_bar_controls_are_uniform_in_every_layout() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for studio in [true, false] {
        for width in [340.0, 480.0, 900.0, 1500.0] {
            for language in [Language::English, Language::German] {
                for docs in [1, 3] {
                    let mut h = editor(
                        Settings {
                            language,
                            studio_workspace: Some(studio),
                            ..Default::default()
                        },
                        docs,
                        vec2(width, 800.0),
                    );
                    for mode in [CenterMode::Map, CenterMode::Outliner] {
                        if h.state().mode != mode {
                            let ctx = h.ctx.clone();
                            h.state_mut().exec(&ctx, Cmd::ToggleOutliner);
                            h.run_steps(6);
                        }
                        let what =
                            format!("studio={studio} {width} {language:?} docs={docs} {mode:?}");
                        let bar = if studio { Bar::Header } else { Bar::Toolbar };
                        // The wide classic header has a menu bar in place of Main Menu.
                        let menu = h
                            .query_by_role_and_label(Role::Button, t("Main Menu"))
                            .map_or("File", |_| "Main Menu");
                        let top = buttons(&h, t(menu));
                        assert!(top.len() >= 3, "{what}: {top:#?}");
                        assert_uniform(&format!("header {what}"), &top, bar.height());
                        let bottom = buttons(&h, t("New Sheet"));
                        assert!(bottom.len() >= 4, "{what}: {bottom:#?}");
                        assert_uniform(
                            &format!("status bar {what}"),
                            &bottom,
                            Bar::Status.height(),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn new_sheet_follows_the_last_sheet_and_controls_keep_their_place() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(
        Settings {
            language: Language::English,
            ..Default::default()
        },
        1,
        vec2(1200.0, 800.0),
    );
    let rect = |h: &Harness<'_, ThinodaApp>, name: &str| {
        h.get_by_role_and_label(Role::Button, name).rect()
    };
    let title = h.state().doc().unwrap().doc.sheet().title.clone();
    let view = rect(&h, "View: Map");
    let gap = rect(&h, t("New Sheet")).left() - rect(&h, &title).right();
    assert!((0.0..=24.0).contains(&gap), "New Sheet is {gap} pt away");

    h.get_by_role_and_label(Role::Button, "New Sheet").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Create").click();
    h.run_steps(6);
    let workbook = h.state().doc().unwrap().doc.workbook().clone();
    assert_eq!(workbook.sheets.len(), 2);
    let last = rect(&h, &workbook.sheets[1].title);
    let gap = rect(&h, "New Sheet").left() - last.right();
    assert!((0.0..=24.0).contains(&gap), "New Sheet is {gap} pt away");
    assert!((rect(&h, "View: Map").left() - view.left()).abs() < 1.0);
}

/// Optional review captures of the header, the status bar and the color control.
#[cfg(feature = "gpu-tests")]
#[test]
fn app_bars_review() {
    let Some(directory) =
        std::env::var_os("THINODA_STUDIO_VISUAL_DIR").map(std::path::PathBuf::from)
    else {
        return;
    };
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(&directory).unwrap();
    for studio in [true, false] {
        for theme in [
            thinoda_platform::settings::ThemeMode::Light,
            thinoda_platform::settings::ThemeMode::Dark,
        ] {
            for (width, docs) in [(1500.0, 1), (1100.0, 3), (390.0, 1)] {
                let mut h = editor(
                    Settings {
                        language: Language::German,
                        theme,
                        studio_workspace: Some(studio),
                        ..Default::default()
                    },
                    docs,
                    vec2(width, 800.0),
                );
                let central = h.state().doc().unwrap().doc.sheet().root;
                h.state_mut().doc_mut().unwrap().view.select_only(central);
                h.run_steps(4);
                let workspace = if studio { "studio" } else { "classic" };
                let name = format!("bars-{workspace}-{theme:?}-{width}.png").to_lowercase();
                h.render()
                    .expect("GPU frame")
                    .save(directory.join(name))
                    .unwrap();
            }
        }
    }
}
