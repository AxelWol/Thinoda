//! Every surface that edits a color offers theme colors, standard colors and a free choice.
use egui::{Key, Modifiers, accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use thinoda_app::app::{Cmd, FormatTab, Services, SidebarFamily, ThinodaApp};
use thinoda_canvas::ObjectSelection;
use thinoda_core::{
    CanvasObject, Card, CardKind, Color, Rect, ShapeKind, Vec2,
    shape_style::{GradientDirection, ShapeGradient},
    theme::Theme,
};
use thinoda_platform::settings::{Language, Settings};

type App = Harness<'static, ThinodaApp>;

const FREE: &str = "#123456";

fn harness(toolbar: bool) -> App {
    let mut app = ThinodaApp::new(
        Settings {
            language: Language::English,
            show_format_panel: !toolbar,
            show_topic_toolbar: toolbar,
            ..Default::default()
        },
        Services::default(),
        &[],
    );
    app.exec(&egui::Context::default(), Cmd::New);
    let doc = app.doc_mut().unwrap();
    doc.view.selection = vec![doc.doc.sheet().root];
    let mut h = Harness::builder()
        .with_size(vec2(1300.0, 1000.0))
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    h.run_steps(8);
    h
}

/// Checks the open panel and picks a color that no palette contains.
fn choose_free_color(h: &mut App, what: &str, theme: bool) {
    for caption in ["Standard colors", "Custom color"] {
        assert!(
            h.query_all_by_label(caption).next().is_some() || !theme && caption != "Custom color",
            "{what}: {caption} is missing"
        );
    }
    assert_eq!(
        h.query_by_label("Theme colors").is_some(),
        theme,
        "{what}: theme colors"
    );
    if h.query_by_role_and_label(Role::TextInput, "Hex code")
        .is_none()
    {
        h.get_by_label("Custom color").click();
        h.run_steps(20);
    }
    h.get_by_role_and_label(Role::TextInput, "Hex code").focus();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(Role::TextInput, "Hex code")
        .type_text(FREE);
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Hex code")
            .is_some(),
        "{what}: the panel must stay open for further changes"
    );
}

fn open_well(h: &mut App, name: &str) {
    h.get_by_role_and_label(Role::ColorWell, name)
        .scroll_to_me();
    h.run_steps(8);
    h.get_by_role_and_label(Role::ColorWell, name).click();
    h.run_steps(5);
}

fn free() -> Option<Color> {
    Color::from_hex(FREE)
}

#[test]
fn topic_inspector_edits_every_color_freely_as_one_undo_step() {
    for name in ["Fill", "Border", "Text Color", "Line Color"] {
        let mut h = harness(false);
        h.state_mut().format_tab = FormatTab::Style;
        h.run_steps(6);
        let before = h.state().doc().unwrap().doc.workbook().clone();
        open_well(&mut h, &format!("{name} · Custom color"));
        choose_free_color(&mut h, name, true);
        let doc = h.state().doc().unwrap();
        let sheet = doc.doc.sheet();
        let style = &sheet.topic(sheet.root).unwrap().style;
        let changed = match name {
            "Fill" => style.fill,
            "Border" => style.border_color,
            "Text Color" => style.text_color,
            _ => style.line_color,
        };
        assert_eq!(changed, free(), "{name}");
        let ctx = h.ctx.clone();
        h.state_mut()
            .exec(&ctx, Cmd::Canvas(thinoda_canvas::Action::Undo));
        h.run_steps(4);
        assert_eq!(h.state().doc().unwrap().doc.workbook(), &before, "{name}");
    }
}

#[test]
fn theme_colors_follow_the_theme_of_the_sheet() {
    let mut h = harness(false);
    h.state_mut().format_tab = FormatTab::Style;
    h.run_steps(6);
    let palette =
        |h: &App| Theme::for_settings(&h.state().doc().unwrap().doc.sheet().theme).palette;
    let default = palette(&h);
    let other = Theme::builtin("neon");
    assert_ne!(other.palette, default);
    h.state_mut()
        .doc_mut()
        .unwrap()
        .doc
        .edit_sheet("Theme", |sheet| {
            sheet.theme.theme_id = other.id.to_string();
            Ok(())
        })
        .unwrap();
    h.run_steps(6);
    assert_eq!(palette(&h), other.palette);
    open_well(&mut h, "Fill · Custom color");
    for color in &other.palette {
        let hex = color.to_hex();
        assert!(
            h.query_all_by_role_and_label(Role::ColorWell, &hex)
                .next()
                .is_some(),
            "{hex}"
        );
    }
}

#[test]
fn map_background_and_symbols_accept_free_colors() {
    let mut h = harness(false);
    h.state_mut().format_tab = FormatTab::Map;
    h.run_steps(6);
    open_well(&mut h, "Background · Custom color");
    choose_free_color(&mut h, "Background", true);
    let theme = &h.state().doc().unwrap().doc.sheet().theme;
    assert_eq!(theme.background, free());

    let mut h = harness(false);
    h.state_mut().sidebar_family = SidebarFamily::Symbols;
    h.run_steps(6);
    open_well(&mut h, "Symbol color");
    choose_free_color(&mut h, "Symbol color", true);
    assert_eq!(h.state().symbol_color, free());
}

#[test]
fn nearby_menu_keeps_the_fill_popup_open_for_a_free_color() {
    let mut h = harness(true);
    h.get_by_role_and_label(Role::Button, "Style").click();
    h.run_steps(6);
    h.get_by_role_and_label(Role::Button, "Fill").click();
    h.run_steps(6);
    choose_free_color(&mut h, "nearby Fill", true);
    let sheet = h.state().doc().unwrap().doc.sheet();
    assert_eq!(sheet.topic(sheet.root).unwrap().style.fill, free());
}

#[test]
fn board_shape_inspector_accepts_free_colors() {
    let mut h = harness(false);
    let doc = h.state_mut().doc_mut().unwrap();
    let id = doc
        .doc
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            thinoda_core::Rect::from_center_size(
                thinoda_core::Vec2::new(20.0, 205.0),
                thinoda_core::Vec2::new(200.0, 90.0),
            ),
        ))
        .unwrap();
    doc.view.select_board_object(id);
    h.state_mut().format_tab = FormatTab::Style;
    h.run_steps(6);
    open_well(&mut h, "Fill");
    choose_free_color(&mut h, "shape Fill", true);
    let canvas = &h.state().doc().unwrap().doc.sheet().canvas;
    assert_eq!(canvas.object(id).unwrap().style.fill, free());
}

#[test]
fn app_accent_color_has_no_theme_colors_but_a_free_choice() {
    let mut h = harness(false);
    h.state_mut().dialogs.settings = true;
    h.run_steps(8);
    open_well(&mut h, "Accent Color · Custom color");
    choose_free_color(&mut h, "Accent Color", false);
    assert_eq!(h.state().accent, egui::Color32::from_rgb(0x12, 0x34, 0x56));
    assert_eq!(
        h.state().settings.accent_color,
        Some([0x12, 0x34, 0x56]),
        "the accent color must survive a restart"
    );
}

#[test]
fn an_unfinished_background_color_stays_with_its_sheet() {
    let mut h = harness(false);
    let ctx = h.ctx.clone();
    h.state_mut().exec(&ctx, Cmd::NewSheet);
    h.state_mut().format_tab = FormatTab::Map;
    h.run_steps(6);
    open_well(&mut h, "Background · Custom color");
    h.get_by_role_and_label(Role::TextInput, "Hex code").focus();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(Role::TextInput, "Hex code")
        .type_text(FREE);
    h.run_steps(3);
    h.state_mut().switch_sheet(0);
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(5);
    let doc = h.state().doc().unwrap();
    assert_eq!(doc.doc.active_index(), 0);
    for sheet in &doc.doc.workbook().sheets {
        assert_eq!(sheet.theme.background, None, "{}", sheet.title);
    }
}

/// Copied sheets repeat topic, object and relationship ids, and switching between them does
/// not change the revision of the document.
#[test]
fn an_unfinished_color_stays_with_its_sheet_for_every_kind_of_target() {
    for (what, well) in [
        ("topic", "Fill · Custom color"),
        ("card", "Fill"),
        ("shape", "Fill"),
        ("gradient", "Gradient color · Custom color"),
        ("relationship", "Line Color · Custom color"),
        ("symbol", "Symbol color"),
    ] {
        let mut h = harness(false);
        let doc = h.state_mut().doc_mut().unwrap();
        let root = doc.doc.sheet().root;
        let mut topic = root;
        let mut object = None;
        let mut relationship = None;
        doc.doc
            .edit_sheet("Fixture", |sheet| {
                match what {
                    "card" => {
                        topic = sheet.add_floating("Card", Vec2::new(20.0, 205.0));
                        let card = Card::new(CardKind::Sticky, Vec2::new(160.0, 120.0));
                        sheet.set_topic_card(topic, Some(card)).unwrap();
                    }
                    "shape" | "gradient" => {
                        let mut shape = CanvasObject::shape(
                            ShapeKind::Rectangle,
                            Rect::from_center_size(Vec2::new(20.0, 205.0), Vec2::new(200.0, 90.0)),
                        );
                        if what == "gradient" {
                            shape.style.gradient = Some(ShapeGradient {
                                color: Color::BLACK,
                                direction: GradientDirection::default(),
                            });
                        }
                        object = Some(sheet.add_canvas_object(shape).unwrap());
                    }
                    "relationship" => {
                        let other = sheet.add_child(root, None, "Other");
                        relationship = Some(sheet.add_relationship(root, other)?);
                    }
                    "symbol" => sheet.toggle_marker(&[root], "flag-red")?,
                    _ => {}
                }
                Ok(())
            })
            .unwrap();
        doc.doc.duplicate_sheet(0).unwrap();
        doc.doc.set_active(0);
        let select = |h: &mut App| {
            let view = &mut h.state_mut().doc_mut().unwrap().view;
            if let Some(id) = object {
                view.select_board_object(id);
            } else {
                view.select_only(topic);
                view.selected_object = relationship.map(ObjectSelection::Relationship);
            }
        };
        select(&mut h);
        h.state_mut().format_tab = FormatTab::Style;
        if what == "symbol" {
            h.state_mut().sidebar_family = SidebarFamily::Symbols;
        }
        h.run_steps(6);
        let open = |h: &mut App| {
            if h.query_by_role_and_label(Role::TextInput, "Hex code")
                .is_some()
            {
                return;
            }
            // The insertion color of the symbols panel comes first.
            for click in [false, true] {
                let well = h
                    .get_all_by_role_and_label(Role::ColorWell, well)
                    .last()
                    .unwrap();
                if click {
                    well.click()
                } else {
                    well.scroll_to_me()
                }
                h.run_steps(8);
            }
        };
        open(&mut h);
        h.get_by_role_and_label(Role::TextInput, "Hex code").focus();
        h.run_steps(3);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_role_and_label(Role::TextInput, "Hex code")
            .type_text(FREE);
        h.run_steps(3);
        let typed = |h: &App| {
            h.get_by_role_and_label(Role::TextInput, "Hex code")
                .value()
                .unwrap()
        };
        assert_eq!(typed(&h), FREE, "{what}");
        let before = h.state().doc().unwrap().doc.workbook().sheets.clone();
        h.state_mut().switch_sheet(1);
        select(&mut h);
        h.run_steps(3);
        open(&mut h);
        assert_eq!(h.state().doc().unwrap().doc.active_index(), 1, "{what}");
        assert_ne!(typed(&h), FREE, "{what}: moved to the other sheet");
        h.get_by_role_and_label(Role::TextInput, "Hex code").focus();
        h.run_steps(3);
        h.key_press(Key::Enter);
        h.run_steps(5);
        assert_eq!(
            h.state().doc().unwrap().doc.workbook().sheets,
            before,
            "{what}"
        );
    }
}
