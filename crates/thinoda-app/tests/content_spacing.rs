//! Text keeps its distance from dividers and from the edges of its surface in every
//! dialog and panel. The locale is shared by all egui contexts within this process.

use egui::{Rect, Shape, Vec2, accesskit::Role, epaint::ClippedShape, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use thinoda_app::{
    ThinodaApp,
    app::{CenterMode, Cmd, Services, SettingsTab},
    i18n::t,
};
use thinoda_core::Structure;
use thinoda_platform::settings::{Language, Settings, ThemeMode};

/// The least distance between text and a divider or the edge of its surface.
const GAP: f32 = 4.0;

#[derive(Default)]
struct Painted {
    texts: Vec<(Rect, String, Rect)>,
    /// Buttons, switches and fields.
    controls: Vec<Rect>,
    /// Lines and scroll bars.
    dividers: Vec<Rect>,
    surfaces: Vec<Rect>,
}

impl Painted {
    fn of(shapes: &[ClippedShape]) -> Self {
        let mut painted = Self::default();
        for shape in shapes {
            painted.add(&shape.shape, shape.clip_rect);
        }
        painted
    }

    fn add(&mut self, shape: &Shape, clip: Rect) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| self.add(shape, clip)),
            Shape::Text(text) => {
                let rect = text.visual_bounding_rect();
                let label = text.galley.text().trim();
                // Icons are single private-use characters.
                if label.chars().filter(|c| c.is_alphanumeric()).count() > 1
                    && clip.contains_rect(rect.shrink(1.0))
                {
                    self.texts.push((rect, label.to_owned(), clip));
                }
            }
            Shape::LineSegment { points, stroke } if stroke.width > 0.0 => {
                self.divider(Rect::from_two_pos(points[0], points[1]).intersect(clip));
            }
            Shape::Rect(rect) => {
                let bounds = rect.rect.intersect(clip);
                if bounds.width() <= 2.0 {
                    self.divider(bounds);
                } else if (12.0..=200.0).contains(&bounds.width())
                    && (12.0..=40.0).contains(&bounds.height())
                    && (rect.fill.is_opaque() || !rect.stroke.is_empty())
                {
                    self.controls.push(bounds);
                } else if rect.fill.is_opaque() && bounds.width() > 60.0 && bounds.height() > 40.0 {
                    // Everything painted before is hidden below this surface.
                    self.texts.retain(|(text, ..)| !bounds.intersects(*text));
                    self.controls.retain(|control| !bounds.intersects(*control));
                    self.dividers.retain(|line| !bounds.intersects(*line));
                    self.surfaces.retain(|other| !bounds.contains_rect(*other));
                    self.surfaces.push(bounds);
                }
            }
            _ => {}
        }
    }

    fn divider(&mut self, line: Rect) {
        if line.width() <= 2.0 && line.height() >= 60.0 {
            self.dividers.push(line);
        }
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for control in &self.controls {
            for line in &self.dividers {
                let gap = (control.left() - line.right()).max(line.left() - control.right());
                if control.y_range().intersects(line.y_range()) && gap < GAP {
                    problems.push(format!(
                        "the control {control:?} is {gap:.1} pt from the divider {line:?}"
                    ));
                }
            }
        }
        for (text, label, _) in &self.texts {
            for line in &self.dividers {
                let gap = (text.left() - line.right()).max(line.left() - text.right());
                if text.y_range().intersects(line.y_range()) && gap < GAP {
                    problems.push(format!(
                        "{label:?} is {gap:.1} pt from the divider {line:?}"
                    ));
                }
            }
            if let Some(surface) = self
                .surfaces
                .iter()
                .rev()
                .find(|surface| surface.contains(text.center()))
            {
                let gap = (text.left() - surface.left()).min(surface.right() - text.right());
                if gap < GAP {
                    problems.push(format!(
                        "{label:?} is {gap:.1} pt from the edge {surface:?}"
                    ));
                }
            }
        }
        problems
    }
}

fn editor(size: Vec2, studio: bool) -> Harness<'static, ThinodaApp> {
    let mut app = ThinodaApp::new(
        Settings {
            // One language for all tests: long labels find the most collisions.
            language: Language::German,
            theme: ThemeMode::Dark,
            studio_workspace: Some(studio),
            ..Default::default()
        },
        Services::default(),
        &[],
    );
    app.exec(&egui::Context::default(), Cmd::New);
    let doc = app.doc_mut().unwrap();
    let root = doc.doc.sheet().root;
    let topic = doc.doc.sheet().children(root)[0];
    doc.view.select_only(topic);
    let mut h = Harness::builder()
        .with_size(size)
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    h.run_steps(6);
    h
}

#[test]
fn text_keeps_its_distance_from_dividers_and_edges() {
    let views = [
        ("map", None),
        ("tree table", None),
        ("tree table map", None),
        ("find", Some(Cmd::Find)),
        ("replace", Some(Cmd::FindReplace)),
        ("outline", Some(Cmd::ToggleOutliner)),
        ("symbols", Some(Cmd::ToggleSymbolsPanel)),
        ("layers", Some(Cmd::BoardLayers)),
        ("about", Some(Cmd::About)),
        ("shortcuts", Some(Cmd::Shortcuts)),
        ("guide", Some(Cmd::UserGuide)),
        ("quick start", Some(Cmd::QuickStart)),
        ("palette", Some(Cmd::Palette)),
        ("sheet templates", Some(Cmd::SheetTemplates)),
        ("rename", Some(Cmd::RenameSheet)),
        ("labels", Some(Cmd::Labels)),
        ("print", Some(Cmd::Print)),
        ("masked copy", Some(Cmd::MaskedCopy)),
        ("gantt", Some(Cmd::Gantt)),
        ("calendar", Some(Cmd::WorkCalendar)),
        ("task", Some(Cmd::TaskPlanning)),
        ("zones", Some(Cmd::Zones)),
        ("create zone", Some(Cmd::CreateZone)),
        ("slides", Some(Cmd::EditPresentation)),
        ("chat", Some(Cmd::AiChat)),
        ("theme", Some(Cmd::EditCustomTheme)),
        ("quick style", Some(Cmd::SaveQuickStyle)),
        ("draw.io", Some(Cmd::ImportDrawioLink)),
        ("home", Some(Cmd::Home)),
        ("settings", Some(Cmd::Settings)),
    ];
    let mut problems = Vec::new();
    for size in [vec2(1280.0, 800.0), vec2(700.0, 900.0)] {
        for studio in [true, false] {
            for (name, cmd) in &views {
                let mut h = editor(size, studio);
                if let Some(cmd) = cmd {
                    let ctx = h.ctx.clone();
                    h.state_mut().exec(&ctx, cmd.clone());
                    h.run_steps(6);
                }
                if name.starts_with("tree table") {
                    let doc = h.state_mut().doc_mut().unwrap();
                    doc.doc
                        .edit_sheet("Fixture", |sheet| {
                            sheet.structure = Structure::TreeTable;
                            Ok(())
                        })
                        .unwrap();
                    h.run_steps(4);
                    if *name == "tree table map" {
                        h.get_by_role_and_label(Role::Button, t("Map")).click();
                        h.run_steps(4);
                    }
                }
                let tabs: &[_] = if *name == "settings" {
                    &[
                        SettingsTab::General,
                        SettingsTab::Editor,
                        SettingsTab::Ai,
                        SettingsTab::Cloud,
                    ]
                } else {
                    &[SettingsTab::General]
                };
                for tab in tabs {
                    h.state_mut().dialogs.settings_tab = *tab;
                    h.run_steps(3);
                    for problem in Painted::of(&h.output().shapes).problems() {
                        problems.push(format!("{size:?} studio={studio} {name}: {problem}"));
                    }
                }
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The rows of the column `x` that only show the background of the window. Divider lines
/// may take a single row.
fn background_rows(shapes: &[ClippedShape], x: f32, size: Vec2) -> Vec<usize> {
    fn covers(shape: &Shape, clip: Rect, pos: egui::Pos2, size: Vec2) -> bool {
        match shape {
            Shape::Vec(shapes) => shapes.iter().any(|shape| covers(shape, clip, pos, size)),
            Shape::Rect(rect) => {
                rect.fill.is_opaque()
                    && rect.rect.height() < size.y - 20.0
                    && rect.rect.contains(pos)
                    && clip.contains(pos)
            }
            _ => false,
        }
    }
    // The test window keeps a margin of 8 points around the app.
    let rows: Vec<_> = (8..size.y as usize - 8)
        .filter(|&y| {
            let pos = egui::pos2(x, y as f32 + 0.5);
            !shapes
                .iter()
                .any(|shape| covers(&shape.shape, shape.clip_rect, pos, size))
        })
        .collect();
    rows.iter()
        .copied()
        .filter(|&y| rows.contains(&(y + 1)))
        .collect()
}

#[test]
fn views_leave_no_gap_to_the_window_background() {
    let size = vec2(1280.0, 800.0);
    for studio in [true, false] {
        for mode in [CenterMode::Map, CenterMode::Outliner] {
            let mut h = editor(size, studio);
            h.state_mut().mode = mode;
            h.run_steps(4);
            for x in [120.0, 500.0] {
                let gaps = background_rows(&h.output().shapes, x, size);
                assert!(
                    gaps.is_empty(),
                    "studio {studio}, {mode:?}, column {x}: nothing painted at {gaps:?}"
                );
            }
        }
    }
}
