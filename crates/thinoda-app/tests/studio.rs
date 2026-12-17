//! The locale is shared by all egui contexts within this test process.
use egui::{Key, accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::Mutex;
use thinoda_app::{
    Startup, ThinodaApp,
    app::{CenterMode, Cmd, Services, SettingsTab},
    i18n::t,
};
use thinoda_core::PresentationSource;
use thinoda_platform::{
    Paths,
    settings::{Language, Settings, ThemeMode},
};

static LOCALE: Mutex<()> = Mutex::new(());

fn editor(
    settings: Settings,
    services: Services,
    size: egui::Vec2,
) -> Harness<'static, ThinodaApp> {
    let scale = settings.ui_scale;
    let startup = Startup {
        settings,
        services,
        warning: None,
        orphans: Vec::new(),
        recovery_discovery_incomplete: false,
    };
    let mut h = Harness::builder()
        .with_size(size * scale)
        .with_context_setup(|ctx| {
            ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        })
        .build_ui_state(
            |ui, app: &mut ThinodaApp| app.draw(ui),
            ThinodaApp::launch(startup, &[]),
        );
    h.run_steps(4);
    h.set_size(size);
    h.run_steps(4);
    h
}

fn english() -> Settings {
    Settings {
        language: Language::English,
        ..Default::default()
    }
}

#[test]
fn phone_menu_replaces_the_current_level_and_back_keeps_the_document() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(english(), Services::default(), vec2(360.0, 740.0));
    h.get_by_role_and_label(Role::Button, "Mind Map").click();
    h.run_steps(4);
    let before = h.state().doc().unwrap().doc.workbook().clone();
    for label in ["Main Menu", "Board", "Grid", "Back", "Back"] {
        let entry = h.get_by_role_and_label(Role::Button, label);
        assert!(h.ctx.content_rect().contains_rect(entry.rect()), "{label}");
        entry.click();
        h.run_steps(5);
        if label == "Grid" {
            h.get_by_role_and_label(Role::Button, "Dot grid");
            assert!(h.query_by_role_and_label(Role::Button, "Layout").is_none());
        }
    }
    h.get_by_role_and_label(Role::Button, "File");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
}

#[test]
fn create_a_live_deck_by_keyboard_and_review_a_copy_without_saving() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(english(), Services::default(), vec2(1280.0, 840.0));
    h.get_by_role_and_label(Role::Button, "New presentation")
        .focus();
    h.run_steps(2);
    h.key_press(Key::Space);
    h.run_steps(5);
    let doc = h.state().doc().unwrap();
    let sheet = doc.doc.sheet();
    assert_eq!(sheet.presentation.slides.len(), 3);
    for (slide, branch) in sheet
        .presentation
        .slides
        .iter()
        .zip(sheet.children(sheet.root))
    {
        assert_eq!(slide.source, PresentationSource::Branch(*branch));
        assert_eq!(slide.title, sheet.topics[branch].title);
        let style = &sheet.topics[branch].style;
        assert!(style.text_color.unwrap().contrast_on(style.fill.unwrap()) >= 4.5);
    }
    let before = doc.doc.workbook().clone();
    h.get_by_label("Not saved yet");
    h.get_by_role_and_label(Role::Button, "Export").click();
    h.run_steps(4);
    for label in [
        "XMind  ·  All sheets: 1",
        "MindManager  ·  Current sheet",
        "draw.io  ·  All sheets: 1",
    ] {
        h.get_by_role_and_label(Role::Button, label);
    }
    h.get_by_role_and_label(Role::Button, "PowerPoint  ·  Slides: 3")
        .click();
    h.run_steps(4);
    assert!(h.state().dialogs.powerpoint_export);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(4);
    assert!(!h.state().dialogs.powerpoint_export);
    let doc = h.state().doc().unwrap();
    assert!(doc.path.is_none());
    assert_eq!(doc.doc.workbook(), &before);
}

#[test]
fn template_search_clears_stale_choices_and_respects_disabled_features() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(english(), Services::default(), vec2(768.0, 840.0));
    h.get_by_role_and_label(Role::Button, "Browse templates")
        .click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Mind Map").click();
    h.run_steps(3);
    assert_eq!(h.state().template_choice, Some("mind-map"));
    h.get_by_label("Search templates").click();
    h.run_steps(2);
    h.get_by_label("Search templates").type_text("SWOT");
    h.run_steps(4);
    assert_eq!(h.state().template_choice, None);
    assert!(
        h.query_by_role_and_label(Role::Button, "Mind Map")
            .is_none()
    );
    h.get_by_role_and_label(Role::Button, "SWOT Analysis")
        .click();
    h.run_steps(3);
    assert!(h.state().docs.is_empty());
    h.get_by_role_and_label(Role::Button, "Create").click();
    h.run_steps(4);
    assert_eq!(h.state().settings.recent_templates, ["swot"]);
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Browse templates")
        .click();
    h.run_steps(3);
    h.get_by_label("Search templates").click();
    h.run_steps(2);
    h.get_by_label("Search templates")
        .type_text("Human/service handoff");
    h.run_steps(3);
    h.get_by_label("No results");
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Open File…");
    assert_eq!(h.state().docs.len(), 1);
}

#[test]
fn compact_inspector_preserves_canvas_width_and_does_not_change_the_desktop_dock() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for language in Language::ALL {
        for (width, theme, scale) in [
            (320.0, ThemeMode::Light, 2.0),
            (390.0, ThemeMode::Dark, 1.0),
        ] {
            let settings = Settings {
                language,
                theme,
                ui_scale: scale,
                show_format_panel: true,
                ..Default::default()
            };
            let mut h = editor(settings, Services::default(), vec2(width, 780.0));
            for label in [
                "Open File…",
                "Mind Map",
                "Flowchart",
                "New presentation",
                "Browse templates",
            ] {
                let rect = h.get_by_role_and_label(Role::Button, t(label)).rect();
                assert!(
                    h.ctx.content_rect().expand(1.0).contains_rect(rect),
                    "{language:?} {label}: {rect:?}"
                );
            }
            h.get_by_role_and_label(Role::Button, t("Mind Map")).click();
            h.run_steps(4);
            let full = h.state().doc().unwrap().view.canvas_rect();
            // build_ui_state places an eight-point margin around the test surface.
            assert_eq!(full.width(), width - 16.0, "{language:?} {full:?}");
            assert!(
                h.query_by_role_and_label(Role::Button, t("Scroll sheets left"))
                    .is_none()
            );
            assert!(
                h.query_by_role_and_label(Role::Button, t("Format"))
                    .is_none()
            );
            for label in ["Main Menu", "Save", "Export", "Format Panel"] {
                let rect = h.get_by_role_and_label(Role::Button, t(label)).rect();
                assert!(
                    h.ctx.content_rect().expand(1.0).contains_rect(rect),
                    "{language:?} {label}: {rect:?}"
                );
            }
            h.get_by_role_and_label(Role::Button, t("Format Panel"))
                .click();
            h.run_steps(4);
            let split = h.state().doc().unwrap().view.canvas_rect();
            assert_eq!(full.width(), split.width());
            assert!(split.height() < full.height() && split.height() > 120.0);
            h.get_by_role_and_label(Role::Button, t("Close panel"))
                .click();
            h.run_steps(4);
            assert!(h.state().settings.show_format_panel);
            assert_eq!(h.state().doc().unwrap().view.canvas_rect(), full);
            h.set_size(vec2(1100.0, 780.0));
            h.run_steps(4);
            assert!(h.state().doc().unwrap().view.canvas_rect().width() < 900.0);
        }
    }
}

#[test]
fn calendar_returns_to_the_same_settings_page() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(english(), Services::default(), vec2(1080.0, 768.0));
    let ctx = h.ctx.clone();
    h.state_mut().exec(&ctx, Cmd::New);
    h.state_mut().exec(&ctx, Cmd::Settings);
    h.run_steps(4);
    h.get_by_role_and_label(Role::Tab, "Editor").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Work Calendar")
        .click();
    h.run_steps(5);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(5);
    assert!(h.state().dialogs.settings);
    assert_eq!(h.state().dialogs.settings_tab, SettingsTab::Editor);
    h.get_by_role_and_label(Role::Switch, "Studio workspace");
}

#[test]
fn returning_to_classic_is_persisted_and_keeps_the_same_document() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let paths = Paths::from_root(directory.path());
    paths.ensure().unwrap();
    let mut h = editor(
        english(),
        Services {
            paths: Some(paths.clone()),
            ..Default::default()
        },
        vec2(1280.0, 860.0),
    );
    h.get_by_role_and_label(Role::Button, "Flowchart").click();
    h.run_steps(3);
    let before = h.state().doc().unwrap().doc.workbook().clone();
    let ctx = h.ctx.clone();
    h.state_mut().exec(&ctx, Cmd::Settings);
    h.state_mut().dialogs.settings_tab = SettingsTab::Editor;
    h.run_steps(4);
    h.get_by_role_and_label(Role::Switch, "Studio workspace")
        .click();
    h.run_steps(4);
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
    let saved = Settings::load(&paths).unwrap();
    assert_eq!(saved.studio_workspace, Some(false));
    let h = editor(saved, Services::default(), vec2(1100.0, 780.0));
    h.get_by_label("Template Category");
}

#[test]
fn opening_a_board_from_outline_reveals_the_drawing() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Diagram.thinoda");
    let book = thinoda_core::templates::instantiate("flowchart");
    thinoda_io::export_file(
        &book,
        &path,
        thinoda_io::Format::Thinoda,
        &Default::default(),
    )
    .unwrap();
    let mut app = ThinodaApp::headless();
    app.mode = CenterMode::Outliner;
    app.open_path(&path);
    assert_eq!(app.mode, CenterMode::Map);
    assert_eq!(app.doc().unwrap().doc.workbook(), &book);
}

#[test]
fn studio_forms_keep_both_decisions_on_screen_and_cancel_without_a_write() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for (size, language, theme) in [
        (vec2(360.0, 640.0), Language::German, ThemeMode::Dark),
        (vec2(1180.0, 780.0), Language::English, ThemeMode::Light),
    ] {
        let mut h = editor(
            Settings {
                language,
                theme,
                ..Default::default()
            },
            Services::default(),
            size,
        );
        let ctx = h.ctx.clone();
        h.state_mut().exec(&ctx, Cmd::NewPresentation);
        h.run_steps(6);
        let before = h.state().doc().unwrap().doc.workbook().clone();
        for (cmd, primary) in [
            (Cmd::RenameSheet, "OK"),
            (Cmd::MaskedCopy, "Create Preview"),
            (Cmd::WorkCalendar, "Apply"),
            (Cmd::EditPresentation, "Apply"),
            (Cmd::Export(thinoda_io::Format::PowerPoint), "Export"),
        ] {
            h.state_mut().exec(&ctx, cmd);
            h.run_steps(5);
            let cancel = h.get_by_role_and_label(Role::Button, t("Cancel"));
            let bounds = ctx.content_rect();
            let dialog = ctx.layer_id_at(cancel.rect().center()).unwrap();
            assert_eq!(dialog.order, egui::Order::Foreground);
            let frame = ctx.memory(|mem| mem.area_rect(dialog.id)).unwrap();
            assert!(
                bounds.expand(1.0).contains_rect(frame),
                "{primary}: {frame:?} outside {bounds:?}"
            );
            assert!(
                frame.contains_rect(cancel.rect()),
                "{primary}: {:?}",
                cancel.rect()
            );
            let action = h
                .query_all_by_role_and_label(Role::Button, t(primary))
                .find(|node| {
                    ctx.layer_id_at(node.rect().center()) == Some(dialog)
                        && frame.contains_rect(node.rect())
                })
                .unwrap_or_else(|| panic!("{primary} missing from {frame:?}"));
            assert!(!action.rect().intersects(cancel.rect()));
            cancel.click();
            h.run_steps(5);
            assert!(
                h.query_by_role_and_label(Role::Button, t("Cancel"))
                    .is_none()
            );
            assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);
        }
    }
}

/// Optional review captures use only the bundled presentation starter.
#[cfg(feature = "gpu-tests")]
#[test]
fn studio_dialog_review() {
    let Some(directory) =
        std::env::var_os("THINODA_STUDIO_VISUAL_DIR").map(std::path::PathBuf::from)
    else {
        return;
    };
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(&directory).unwrap();
    for (name, size, language, theme, cmd) in [
        (
            "preferences",
            vec2(1192.0, 800.0),
            Language::English,
            ThemeMode::Light,
            Cmd::Settings,
        ),
        (
            "compact-preferences",
            vec2(390.0, 844.0),
            Language::German,
            ThemeMode::Dark,
            Cmd::Settings,
        ),
        (
            "agenda",
            vec2(1210.0, 840.0),
            Language::English,
            ThemeMode::Light,
            Cmd::EditPresentation,
        ),
        (
            "powerpoint",
            vec2(1024.0, 800.0),
            Language::English,
            ThemeMode::Dark,
            Cmd::Export(thinoda_io::Format::PowerPoint),
        ),
        (
            "calendar",
            vec2(390.0, 760.0),
            Language::French,
            ThemeMode::Light,
            Cmd::WorkCalendar,
        ),
        (
            "task",
            vec2(1152.0, 768.0),
            Language::English,
            ThemeMode::Dark,
            Cmd::TaskPlanning,
        ),
        (
            "find",
            vec2(960.0, 720.0),
            Language::English,
            ThemeMode::Light,
            Cmd::FindReplace,
        ),
        (
            "shortcuts",
            vec2(1024.0, 760.0),
            Language::English,
            ThemeMode::Dark,
            Cmd::Shortcuts,
        ),
        (
            "guide",
            vec2(1024.0, 760.0),
            Language::English,
            ThemeMode::Light,
            Cmd::UserGuide,
        ),
        (
            "board-menu",
            vec2(1120.0, 800.0),
            Language::English,
            ThemeMode::Light,
            Cmd::NewPresentation,
        ),
        (
            "compact-menu",
            vec2(390.0, 844.0),
            Language::English,
            ThemeMode::Dark,
            Cmd::NewPresentation,
        ),
    ] {
        let mut h = editor(
            Settings {
                language,
                theme,
                show_topic_toolbar: false,
                ..Default::default()
            },
            Services::default(),
            size,
        );
        let ctx = h.ctx.clone();
        h.state_mut().exec(&ctx, Cmd::NewPresentation);
        h.run_steps(6);
        if matches!(cmd, Cmd::NewPresentation) {
            for label in ["Main Menu", "Board"] {
                h.get_by_role_and_label(Role::Button, label).click();
                h.run_steps(6);
            }
        } else {
            h.state_mut().exec(&ctx, cmd);
            h.run_steps(6);
        }
        h.render()
            .expect("Studio GPU frame")
            .save(directory.join(format!("{name}.png")))
            .unwrap();
    }
}
