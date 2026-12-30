//! Choosing a template for a sheet that is added to the open document.

use std::sync::Mutex;

use egui::{Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use thinoda_app::{
    ThinodaApp,
    app::{CenterMode, Cmd, Services},
    i18n::{Lang, set_lang, t},
};
use thinoda_core::{
    SheetRootMode,
    templates::{TEMPLATES, TemplateCategory},
};
use thinoda_platform::settings::{Language, Settings};

// The interface language is global.
static LOCALE: Mutex<()> = Mutex::new(());

fn editor(settings: Settings, size: egui::Vec2) -> Harness<'static, ThinodaApp> {
    let mut app = ThinodaApp::new(settings, Services::default(), &[]);
    app.exec(&egui::Context::default(), Cmd::New);
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    h.ctx
        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
    h.run_steps(6);
    h
}

fn titles(h: &Harness<'_, ThinodaApp>) -> Vec<String> {
    let workbook = h.state().doc().unwrap().doc.workbook();
    workbook.sheets.iter().map(|s| s.title.clone()).collect()
}

fn press(h: &mut Harness<'_, ThinodaApp>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(6);
}

#[test]
fn the_footer_adds_a_sheet_from_any_template_group() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = editor(
        Settings {
            language: Language::English,
            ..Default::default()
        },
        vec2(1200.0, 900.0),
    );
    let before = h.state().doc().unwrap().doc.workbook().clone();

    // Closing without a choice changes nothing.
    press(&mut h, "New Sheet");
    press(&mut h, "Cancel");
    assert!(h.query_by_label("Search templates").is_none());
    assert_eq!(h.state().doc().unwrap().doc.workbook(), &before);

    // The mind map is preselected.
    press(&mut h, "New Sheet");
    press(&mut h, "Create");
    assert_eq!(titles(&h).len(), 2);
    assert_eq!(titles(&h)[1], "Sheet 2");

    // The groups lead to every template, including boards.
    press(&mut h, "New Sheet");
    let group = TEMPLATES
        .iter()
        .find(|info| info.id == "flowchart")
        .unwrap()
        .category;
    h.get_by_label("Template Category").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, t(group.label()))
        .click();
    h.run_steps(6);
    assert!(
        h.get_by_role_and_label(Role::Button, "Create")
            .accesskit_node()
            .is_disabled(),
        "another group needs a new choice"
    );
    let card = h.get_by_role_and_label(Role::Button, "Flowchart");
    card.scroll_to_me();
    card.click();
    h.run_steps(6);
    press(&mut h, "Create");
    assert_eq!(titles(&h)[2], "Flowchart");
    let doc = h.state().doc().unwrap();
    assert_eq!(doc.doc.active_index(), 2);
    assert_eq!(doc.doc.sheet().root_mode, SheetRootMode::Hidden);
    assert!(!doc.doc.sheet().canvas.objects.is_empty());
    assert_eq!(h.state().settings.recent_templates[0], "flowchart");

    // Search finds templates; an equal title is numbered; one undo removes the sheet.
    press(&mut h, "New Sheet");
    let field = h.get_by_label("Search templates");
    field.focus();
    h.run_steps(2);
    h.get_by_label("Search templates").type_text("flowch");
    h.run_steps(4);
    // The first one is the tab of the sheet added before.
    h.query_all_by_role_and_label(Role::Button, "Flowchart")
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    press(&mut h, "Create");
    assert_eq!(titles(&h)[3], "Flowchart 2");
    assert!(h.state_mut().doc_mut().unwrap().doc.undo());
    assert_eq!(titles(&h).len(), 3);
    assert_eq!(h.state().docs.len(), 1, "no second document");
}

#[test]
fn every_template_can_become_a_sheet_and_disabled_groups_stay_hidden() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for software in [false, true] {
        let mut app = ThinodaApp::new(
            Settings {
                language: Language::German,
                enable_software_board_features: software,
                ..Default::default()
            },
            Services::default(),
            &[],
        );
        set_lang(Lang::De);
        let ctx = egui::Context::default();
        app.exec(&ctx, Cmd::New);
        let mut sheets = 1;
        for template in TEMPLATES {
            app.exec(&ctx, Cmd::NewSheetFromTemplate(template.id));
            if software || template.category != TemplateCategory::Software {
                sheets += 1;
            }
            let workbook = app.doc().unwrap().doc.workbook();
            assert_eq!(workbook.sheets.len(), sheets, "{}", template.id);
        }
        let workbook = app.doc().unwrap().doc.workbook();
        let mut names: Vec<_> = workbook.sheets.iter().map(|s| &s.title).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), sheets, "sheet titles are distinct");
        for sheet in &workbook.sheets {
            sheet.validate().unwrap();
        }
    }
    set_lang(Lang::En);
}

#[test]
fn the_dialog_fits_phones_and_tablets_in_both_orientations() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    for size in [
        vec2(320.0, 568.0),
        vec2(390.0, 844.0),
        vec2(844.0, 390.0),
        vec2(768.0, 1024.0),
        vec2(1024.0, 768.0),
    ] {
        for language in [Language::English, Language::German] {
            let mut h = editor(
                Settings {
                    language,
                    ..Default::default()
                },
                size,
            );
            press(&mut h, t("New Sheet"));
            let screen = h.ctx.content_rect().expand(0.5);
            for (role, label) in [
                (Role::Button, t("Create")),
                (Role::Button, t("Cancel")),
                (Role::TextInput, t("Search templates")),
            ] {
                let rect = h.get_by_role_and_label(role, label).rect();
                assert!(screen.contains_rect(rect), "{size:?} {label}: {rect:?}");
            }
            let category = h.get_by_label(t("Template Category")).rect();
            assert!(screen.contains_rect(category), "{size:?}: {category:?}");
            press(&mut h, t("Create"));
            assert_eq!(titles(&h).len(), 2);
        }
    }
    set_lang(Lang::En);
}

#[test]
fn a_board_template_leaves_the_outliner_that_cannot_show_it() {
    let _guard = LOCALE.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = ThinodaApp::new(Settings::default(), Services::default(), &[]);
    let ctx = egui::Context::default();
    app.exec(&ctx, Cmd::New);
    for (template, shown) in [
        ("mind-map", CenterMode::Outliner),
        ("flowchart", CenterMode::Map),
    ] {
        app.mode = CenterMode::Outliner;
        app.exec(&ctx, Cmd::NewSheetFromTemplate(template));
        assert_eq!(app.mode, shown, "{template}");
    }
}
