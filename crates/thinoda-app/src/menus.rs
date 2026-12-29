//! Host-independent menu hierarchy. Native shells and compact menus share commands.

use crate::{
    app::{CenterMode, Cmd, EXPORT_MENU, FocusField, SidebarFamily, ThinodaApp},
    i18n::t,
};
use thinoda_canvas::{Action, BoardAction, BoardTool};
use thinoda_core::{Vec2, templates};
use thinoda_io::Format;

pub(crate) const MENU_ACCESS_KEYS: [egui::Key; 8] = [
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
];

pub(crate) const PROJECT_FORMATS: [(Format, &str); 4] = [
    (Format::XMind, "Maps and sheets"),
    (Format::MindManager, "One map at a time"),
    (Format::DrawIo, "Multi-page diagrams"),
    (Format::PowerPoint, "Slide text to branches"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Command { label: String, command: Cmd },
    Submenu { label: String, entries: Vec<Self> },
    Separator,
    Caption(String),
    ClearRecent,
}

pub(crate) fn item(label: &'static str, command: Cmd) -> MenuEntry {
    MenuEntry::Command {
        label: t(label).into(),
        command,
    }
}

fn submenu(label: &'static str, entries: Vec<MenuEntry>) -> MenuEntry {
    MenuEntry::Submenu {
        label: t(label).into(),
        entries,
    }
}

fn items(commands: impl IntoIterator<Item = (&'static str, Cmd)>) -> Vec<MenuEntry> {
    commands
        .into_iter()
        .map(|(label, cmd)| item(label, cmd))
        .collect()
}

/// Studio adds the live sheet or slide scope to the four project destinations.
pub(crate) fn export_entries(project: impl Fn(Format) -> MenuEntry) -> Vec<MenuEntry> {
    let mut entries: Vec<_> = PROJECT_FORMATS
        .into_iter()
        .map(|(f, _)| project(f))
        .collect();
    let (mut images, mut documents, mut maps, mut data) = (vec![], vec![], vec![], vec![]);
    entries.push(MenuEntry::Separator);
    for &format in EXPORT_MENU {
        let entry = item(format.label(), Cmd::Export(format));
        match format {
            Format::XMind | Format::MindManager | Format::DrawIo | Format::PowerPoint => continue,
            Format::Pdf => entries.push(entry),
            Format::Png | Format::Jpeg | Format::WebP | Format::Gif | Format::Svg => {
                images.push(entry)
            }
            Format::Word | Format::Markdown | Format::TextBundle | Format::PlainText => {
                documents.push(entry)
            }
            Format::DrawIoPng
            | Format::DrawIoSvg
            | Format::FreeMind
            | Format::XMindMark
            | Format::Opml => maps.push(entry),
            _ => data.push(entry),
        }
    }
    entries.extend([
        submenu("Images", images),
        submenu("Documents", documents),
        submenu("More map formats", maps),
        submenu("Data", data),
    ]);
    entries
}

pub(crate) fn file_exports() -> Vec<MenuEntry> {
    export_entries(|format| item(format.label(), Cmd::Export(format)))
}

/// Keep the first choices visible; name subsequent ranges without dropping items.
fn range_overflow(mut entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    const PAGE: usize = 10;
    fn ranges(items: &[MenuEntry], offset: usize, limit: usize) -> Vec<MenuEntry> {
        let size = items.len().div_ceil(limit).next_multiple_of(PAGE);
        items
            .chunks(size)
            .enumerate()
            .map(|(i, page)| {
                let start = offset + i * size;
                MenuEntry::Submenu {
                    label: format!("{}–{}", start + 1, start + page.len()),
                    entries: if page.len() <= PAGE {
                        page.to_vec()
                    } else {
                        ranges(page, start, PAGE)
                    },
                }
            })
            .collect()
    }
    if entries.len() > PAGE {
        let overflow = entries.split_off(PAGE);
        entries.extend(ranges(&overflow, PAGE, 4));
    }
    entries
}

impl ThinodaApp {
    pub(crate) fn menu_checked(&self, ctx: &egui::Context, command: &Cmd) -> bool {
        match command {
            Cmd::ToggleOutliner => self.mode == CenterMode::Outliner,
            Cmd::ToggleZen => self.zen,
            Cmd::ToggleFormatPanel => {
                self.inspector_visible(ctx) && self.sidebar_family == SidebarFamily::Format
            }
            Cmd::ToggleSymbolsPanel => {
                self.inspector_visible(ctx) && self.sidebar_family == SidebarFamily::Symbols
            }
            Cmd::ToggleStatusBar => self.settings.show_status_bar,
            Cmd::BoardLayers => self.doc().is_some_and(|doc| doc.show_layers),
            Cmd::BoardMinimap => self.doc().is_some_and(|doc| doc.view.show_minimap),
            Cmd::BoardTool(tool) => self.doc().is_some_and(|doc| doc.view.board_tool == *tool),
            Cmd::BoardGrid(grid) => self
                .doc()
                .is_some_and(|doc| doc.doc.sheet().board.grid == *grid),
            Cmd::BoardSnap => self.doc().is_some_and(|doc| doc.doc.sheet().board.snap),
            _ => false,
        }
    }

    /// "Select by Tag" lists the tags of visible board objects on this sheet.
    pub(crate) fn select_by_tag_menu(&self) -> Option<MenuEntry> {
        const MAX_LISTED_TAGS: usize = 40;
        let tags = self.doc()?.doc.sheet().canvas.selectable_tags();
        if tags.is_empty() {
            return None;
        }
        let more = tags.len() > MAX_LISTED_TAGS;
        let mut entries: Vec<_> = tags
            .into_iter()
            .take(MAX_LISTED_TAGS)
            .map(|tag| MenuEntry::Command {
                label: tag.clone(),
                command: Cmd::SelectTag(tag),
            })
            .collect();
        entries = range_overflow(entries);
        if more {
            entries.push(MenuEntry::Caption(
                t("More tags exist; use Find to locate them.").into(),
            ));
        }
        Some(submenu("Select by Tag", entries))
    }

    pub(crate) fn zone_menu_commands() -> Vec<(Cmd, &'static str)> {
        vec![
            (Cmd::CreateZone, "Create Zone"),
            (Cmd::AddToZone, "Add to Zone…"),
            (Cmd::RemoveFromZone, "Remove from Zone"),
            (Cmd::EditZone, "Edit Zone"),
            (Cmd::RemoveZone, "Remove Zone"),
            (Cmd::Zones, "Manage Zones"),
        ]
    }

    pub(crate) fn board_menu_commands() -> Vec<(Cmd, &'static str)> {
        Self::board_commands()
            .into_iter()
            .chain(
                Self::arrangement_commands().into_iter().filter_map(
                    |(action, label)| match action {
                        Action::AlignFloating(arrangement) => {
                            Some((Cmd::BoardAction(BoardAction::Arrange(arrangement)), label))
                        }
                        _ => None,
                    },
                ),
            )
            .chain(Self::layout_commands())
            .collect()
    }

    fn board_menu_entries(&self) -> Vec<MenuEntry> {
        let mut tools = vec![];
        let mut create = vec![];
        let mut draw = vec![];
        let mut selection = vec![];
        let mut order = vec![];
        let mut align = vec![];
        let mut layout = vec![];
        let mut grid = vec![];
        let mut display = vec![];
        let mut root = vec![];
        for (command, label) in Self::board_menu_commands() {
            let dest = match command {
                Cmd::BoardTool(BoardTool::Select | BoardTool::Hand | BoardTool::Sticky) => {
                    &mut tools
                }
                Cmd::BoardTool(
                    BoardTool::Pen
                    | BoardTool::Highlighter
                    | BoardTool::ObjectEraser
                    | BoardTool::PixelEraser
                    | BoardTool::Lasso,
                ) => &mut draw,
                Cmd::BoardTool(_) | Cmd::BoardImage => &mut create,
                Cmd::BoardAction(BoardAction::Arrange(_)) => &mut align,
                Cmd::BoardAction(BoardAction::Layout(_)) => &mut layout,
                Cmd::BoardAction(
                    BoardAction::ZOrder(_) | BoardAction::SetBand(_) | BoardAction::Rotate(_),
                ) => &mut order,
                Cmd::BoardAction(_) => &mut selection,
                Cmd::BoardGrid(_) | Cmd::BoardSnap => &mut grid,
                Cmd::BoardRoot(mode)
                    if self.doc().is_some_and(|d| d.doc.sheet().root_mode == mode) =>
                {
                    continue;
                }
                Cmd::BoardZoomSelection | Cmd::BoardRoot(_) => &mut root,
                _ => &mut display,
            };
            dest.push(item(label, command));
        }
        tools.extend([
            submenu("Create", create),
            submenu("Draw", draw),
            MenuEntry::Separator,
            submenu("Selection", selection),
            submenu("Arrange", order),
            submenu("Align", align),
            submenu("Layout", layout),
            MenuEntry::Separator,
            submenu("Grid", grid),
            submenu("Canvas settings", display),
        ]);
        tools.extend(root);
        tools
    }

    pub(crate) fn menu_entries_available(&self, entries: &[MenuEntry]) -> bool {
        // Only export-only groups depend on selection. Keep editing groups discoverable.
        entries.iter().any(|entry| match entry {
            MenuEntry::Command {
                command: command @ Cmd::Export(_),
                ..
            } => self.command_available(command),
            MenuEntry::Submenu { entries, .. } => self.menu_entries_available(entries),
            MenuEntry::Separator | MenuEntry::Caption(_) => false,
            _ => true,
        })
    }

    pub fn file_menu_entries(&self) -> Vec<MenuEntry> {
        let templates = templates::TemplateCategory::ALL
            .iter()
            .filter(|category| {
                **category != templates::TemplateCategory::Software
                    || self.settings.enable_software_board_features
            })
            .map(|category| {
                let mut entries = Vec::new();
                let mut diagrams = Vec::new();
                for template in templates::TEMPLATES
                    .iter()
                    .filter(|t| t.category == *category)
                {
                    let entry = item(template.name, Cmd::NewFromTemplate(template.id));
                    match template.id {
                        "flowchart" | "affinity-diagram" | "swimlane" | "venn-diagram"
                        | "empathy-map" | "user-journey-map" => diagrams.push(entry),
                        _ => entries.push(entry),
                    }
                }
                if !diagrams.is_empty() {
                    entries.push(submenu("Diagrams", diagrams));
                }
                submenu(category.label(), entries)
            })
            .collect();
        let mut recent = range_overflow(
            self.settings
                .existing_recent()
                .into_iter()
                .take(15)
                .map(|recent| MenuEntry::Command {
                    label: recent.path.file_name().map_or_else(
                        || recent.path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                    command: Cmd::OpenPath(recent.path.clone()),
                })
                .collect(),
        );
        if recent.is_empty() {
            recent.push(MenuEntry::Caption(t("No recent files").into()));
        }
        recent.extend([MenuEntry::Separator, MenuEntry::ClearRecent]);
        let mut file = vec![
            item("New", Cmd::New),
            item("New presentation", Cmd::NewPresentation),
            submenu("New from Template…", templates),
            item("Open…", Cmd::Open),
            submenu("Open Recent", recent),
        ];
        if !self.browser_migration_conflicts.is_empty() {
            let recovered = self
                .browser_migration_conflicts
                .iter()
                .map(|conflict| {
                    let path = std::path::PathBuf::from(&conflict.preserved);
                    let version = path
                        .parent()
                        .and_then(std::path::Path::file_name)
                        .map(|name| name.to_string_lossy().chars().take(12).collect::<String>())
                        .unwrap_or_default();
                    MenuEntry::Command {
                        label: format!("{} [{version}]", conflict.original),
                        command: Cmd::OpenPath(path),
                    }
                })
                .collect();
            file.push(submenu(
                "Recovered browser documents",
                range_overflow(recovered),
            ));
        }
        file.push(MenuEntry::Separator);
        file.extend(items([
            ("Save", Cmd::Save),
            ("Save As…", Cmd::SaveAs),
            ("Save All", Cmd::SaveAll),
        ]));
        file.push(MenuEntry::Separator);
        file.extend(items([
            ("Import", Cmd::Import),
            ("Import draw.io link…", Cmd::ImportDrawioLink),
        ]));
        file.push(submenu("Export", file_exports()));
        file.push(item("Print", Cmd::Print));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut window = vec![item("Move to New Window", Cmd::MoveToNewWindow)];
            if self.doc().is_some_and(|doc| doc.path.is_some()) {
                window.push(item("Show in Folder", Cmd::ShowInFolder));
            }
            window.push(item("Close Window", Cmd::CloseWindow));
            file.extend([
                MenuEntry::Separator,
                submenu("Window", window),
                item("Quit", Cmd::Quit),
            ]);
        }
        file
    }

    pub fn main_menu_entries(&self) -> Vec<MenuEntry> {
        use crate::ai::AiCommand;
        let ai = |action: AiCommand| item(action.label(), Cmd::Ai(action));
        let mut edit = items([
            ("Undo", Cmd::Canvas(Action::Undo)),
            ("Redo", Cmd::Canvas(Action::Redo)),
        ]);
        edit.push(MenuEntry::Separator);
        edit.extend(items([
            ("Cut", Cmd::Canvas(Action::Cut)),
            ("Copy", Cmd::Canvas(Action::Copy)),
            ("Copy as draw.io", Cmd::CopyAsDrawio),
            ("Paste", Cmd::MenuPaste),
            ("Duplicate", Cmd::Canvas(Action::Duplicate)),
            ("Delete", Cmd::Canvas(Action::Delete)),
        ]));
        edit.push(MenuEntry::Separator);
        edit.push(submenu(
            "Select",
            Self::selection_commands()
                .into_iter()
                .map(|(action, label)| item(label, Cmd::Canvas(action)))
                .chain(self.select_by_tag_menu())
                .collect(),
        ));
        let mut arrange = items([
            ("Indent", Cmd::Canvas(Action::Indent)),
            ("Outdent", Cmd::Canvas(Action::Outdent)),
        ]);
        let mut align = Vec::new();
        let mut matrix = Vec::new();
        for (action, label) in Self::arrangement_commands() {
            let group = match action {
                Action::AlignFloating(a) if a.matrix_order().is_some() => &mut matrix,
                Action::AlignFloating(_) => &mut align,
                _ => &mut arrange,
            };
            group.push(item(label, Cmd::Canvas(action)));
        }
        align.push(MenuEntry::Caption(
            t("Alignment needs floating topics only; distribution spaces centers, not edges.")
                .into(),
        ));
        matrix.push(MenuEntry::Caption(
            t("Matrix: rows follow vertical order, columns horizontal order; move an item, then distribute again to reassign it.")
                .into(),
        ));
        arrange.extend([
            MenuEntry::Separator,
            submenu("Align", align),
            submenu("Distribute as Matrix", matrix),
        ]);
        edit.push(submenu("Arrange", arrange));
        let mut styles = items([
            ("Copy Style", Cmd::CopyStyle),
            ("Paste Style", Cmd::PasteStyle),
            ("Reset Style", Cmd::ResetStyle),
            ("Save Quick Style…", Cmd::SaveQuickStyle),
        ]);
        styles.push(MenuEntry::Caption(
            t("Copies explicit overrides; inherited theme styles stay automatic.").into(),
        ));
        edit.push(submenu("Styles", styles));
        edit.push(MenuEntry::Separator);
        edit.extend(items([
            ("Find…", Cmd::Find),
            ("Find and Replace…", Cmd::FindReplace),
        ]));
        edit.push(MenuEntry::Separator);
        edit.push(item("Settings…", Cmd::Settings));
        let mut help = items([
            ("Quick Start", Cmd::QuickStart),
            ("User Guide", Cmd::UserGuide),
            ("Send Feedback…", Cmd::Feedback),
            ("Project News…", Cmd::ProjectNews),
        ]);
        help.push(MenuEntry::Separator);
        help.extend(items([
            ("Keyboard Shortcuts", Cmd::Shortcuts),
            ("About Thinoda", Cmd::About),
        ]));
        vec![
            submenu("File", self.file_menu_entries()),
            submenu("Edit", edit),
            submenu("Sheet", items([
                ("New Sheet", Cmd::NewSheet),
                ("New Sheet from Template…", Cmd::SheetTemplates),
                ("New Sheet from Topic", Cmd::NewSheetFromTopic),
                ("Rename Sheet", Cmd::RenameSheet),
                ("Copy Sheet", Cmd::CopySheet),
                ("Paste Sheet", Cmd::PasteSheet),
                ("Duplicate Sheet", Cmd::DuplicateSheet),
                ("Save Sheet As…", Cmd::SaveSheetAs),
                ("Delete Sheet", Cmd::DeleteSheet),
            ])),
            submenu("Insert", vec![
                item("Topic", Cmd::Canvas(Action::InsertSibling)),
                item("Subtopic", Cmd::Canvas(Action::InsertChild)),
                submenu("More topics", items([
                    ("Topic Before", Cmd::Canvas(Action::InsertSiblingBefore)),
                    ("Parent Topic", Cmd::Canvas(Action::InsertParent)),
                    ("Floating Topic", Cmd::Canvas(Action::InsertFloating(Vec2::new(0.0, -260.0)))),
                ])),
                MenuEntry::Separator,
                item("Relationship", Cmd::Canvas(Action::StartRelationship)),
                item("Summary", Cmd::Canvas(Action::AddSummary)),
                item("Boundary", Cmd::Canvas(Action::AddBoundary)),
                MenuEntry::Separator,
                item("To-Do", Cmd::Canvas(Action::ToggleTodo)),
                item("Task Planning", Cmd::TaskPlanning),
                item("Notes", Cmd::EditField(FocusField::Notes)),
                item("Hyperlink", Cmd::EditField(FocusField::Hyperlink)),
                item("Labels", Cmd::Labels),
                item("Local Image", Cmd::LocalImage),
                item("Attachment", Cmd::Attachment),
                submenu("FIM", items([
                    ("Add FIM child", Cmd::AddFimChild),
                    ("Insert FIM node before", Cmd::InsertFimBefore),
                    ("Insert FIM node after", Cmd::InsertFimAfter),
                ])),
            ]),
            submenu("AI", vec![
                item("AI Chat", Cmd::AiChat),
                submenu("Create", vec![ai(AiCommand::GenerateMap), ai(AiCommand::GenerateDiagram)]),
                MenuEntry::Separator,
                ai(AiCommand::Brainstorm), ai(AiCommand::Grow), ai(AiCommand::Breakdown),
                submenu("Edit", vec![ai(AiCommand::Rewrite), ai(AiCommand::Translate), ai(AiCommand::Reorganize), ai(AiCommand::Refine)]),
                ai(AiCommand::Explain), ai(AiCommand::Summarize),
                MenuEntry::Separator, item("AI settings", Cmd::AiSettings),
            ]),
            submenu("Tools", vec![
                item("Command Palette…", Cmd::Palette),
                MenuEntry::Separator,
                item("Map Shot", Cmd::MapShot),
                item("Save/Download attachment", Cmd::SaveAttachment),
                item("Create Masked Copy…", Cmd::MaskedCopy),
                item("Merge Map Files…", Cmd::MergeFiles),
                MenuEntry::Caption(t(
                    "Appends complete sheets. Destination metadata is kept; external image references are not embedded.",
                ).into()),
                MenuEntry::Separator,
                item("Work Calendar", Cmd::WorkCalendar),
                item("Edit FIM node", Cmd::EditFimNode),
            ]),
            submenu("Board", self.board_menu_entries()),
            submenu("Zone", Self::zone_menu_commands()
                .into_iter()
                .map(|(command, label)| item(label, command))
                .collect()),
            submenu("View", vec![
                item("Outliner", Cmd::ToggleOutliner),
                item("Zen Mode", Cmd::ToggleZen),
                item("Gantt Chart", Cmd::Gantt),
                submenu("Slides", items([
                    ("Edit Presentation", Cmd::EditPresentation),
                    ("Pitch", Cmd::Pitch),
                    ("Presenter View", Cmd::PitchPresenter),
                ])),
                submenu("Panels", items([
                    ("Format Panel", Cmd::ToggleFormatPanel),
                    ("Symbols", Cmd::ToggleSymbolsPanel),
                    ("Layers", Cmd::BoardLayers),
                    ("Status Bar", Cmd::ToggleStatusBar),
                ])),
                MenuEntry::Separator,
                item("Previous Sheet", Cmd::PreviousSheet),
                item("Next Sheet", Cmd::NextSheet),
                item("Expand All", Cmd::Canvas(Action::ExpandAll)),
                item("Collapse All", Cmd::Canvas(Action::CollapseAll)),
                MenuEntry::Separator,
                item("Zoom In", Cmd::Canvas(Action::ZoomIn)),
                item("Zoom Out", Cmd::Canvas(Action::ZoomOut)),
                item("Actual Size", Cmd::Canvas(Action::ZoomReset)),
                item("Fit Map", Cmd::Canvas(Action::Fit)),
            ]),
            submenu("Help", help),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{doc::OpenDoc, files::MigrationReport};
    use egui::{Role, vec2};
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    use thinoda_core::Workbook;

    #[test]
    fn select_by_tag_lists_visible_tags_and_selects_exact_matches() {
        use thinoda_core::{
            CanvasObject, Rect, ShapeKind, Vec2, object_data::ObjectData, templates,
        };
        let mut app = ThinodaApp::headless();
        app.new_doc(templates::instantiate("blank-canvas"));
        let doc = app.doc_mut().unwrap();
        let mut ids = Vec::new();
        for (x, tags) in [
            (0.0, vec!["web"]),
            (100.0, vec!["webapp"]),
            (200.0, vec!["web"]),
        ] {
            let mut object = CanvasObject::shape(
                ShapeKind::Rectangle,
                Rect::from_min_size(Vec2::new(x, 0.0), Vec2::new(40.0, 40.0)),
            );
            object.data = Some(std::sync::Arc::new(ObjectData {
                tags: tags.into_iter().map(Into::into).collect(),
                ..Default::default()
            }));
            ids.push(doc.doc.add_canvas_object(object).unwrap());
        }
        let Some(MenuEntry::Submenu { entries, .. }) = app.select_by_tag_menu() else {
            panic!("tag submenu");
        };
        let labels: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Command { label, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["web", "webapp"]);
        let ctx = egui::Context::default();
        let before = app.doc().unwrap().doc.workbook().clone();
        app.exec(&ctx, Cmd::SelectTag("web".into()));
        assert_eq!(app.doc().unwrap().view.board_selection, [ids[0], ids[2]]);
        assert!(!app.command_available(&Cmd::SelectTag("missing".into())));
        assert_eq!(app.doc().unwrap().doc.workbook(), &before);
    }

    #[test]
    fn detached_menus_keep_items_outside_the_anchor_accessibility_subtree() {
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| app.draw(ui),
                ThinodaApp::headless(),
            );
        crate::ui::force_detached_menus(&harness.ctx);
        harness.run_steps(5);
        let anchor = harness.get_by_label("Main Menu").accesskit_node().id();
        harness.get_by_label("Main Menu").click();
        harness.run_steps(3);
        let file = harness.get_by_role_and_label(Role::Button, "File");
        let mut parent = file.parent();
        while let Some(node) = parent {
            assert_ne!(
                node.accesskit_node().id(),
                anchor,
                "menu items must not nest under the anchor"
            );
            parent = node.parent();
        }
        file.click();
        harness.run_steps(3);
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "Edit")
                .is_none()
        );
        harness.get_by_role_and_label(Role::Button, "Save All");
        harness.get_by_role_and_label(Role::Button, "Back").click();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, "Edit");
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "File")
                .is_none()
        );
    }

    #[test]
    fn long_recovery_ranges_bound_every_level_without_dropping_or_reordering_copies() {
        fn check(entries: &[MenuEntry]) {
            assert!(entries.len() <= 14);
            for entry in entries {
                if let MenuEntry::Submenu { entries, .. } = entry {
                    check(entries);
                }
            }
        }
        for count in [10, 11, 24, 50, 51, 4097] {
            let expected: Vec<_> = (0..count)
                .map(|i| Cmd::OpenPath(format!("Recovered-{i}").into()))
                .collect();
            let pages = range_overflow(
                expected
                    .iter()
                    .cloned()
                    .map(|cmd| item("Open…", cmd))
                    .collect(),
            );
            check(&pages);
            assert_eq!(commands(&pages), expected.iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn main_menus_bound_choices_and_keep_every_export_and_board_command_once() {
        fn check(entries: &[MenuEntry]) {
            let rows = entries
                .iter()
                .filter(|e| !matches!(e, MenuEntry::Separator | MenuEntry::Caption(_)))
                .count();
            assert!(rows <= 14, "{rows} choices: {entries:?}");
            for entry in entries {
                if let MenuEntry::Submenu { entries, .. } = entry {
                    assert!(!entries.is_empty());
                    check(entries);
                }
            }
        }
        let mut app = ThinodaApp::headless();
        app.settings.enable_software_board_features = true;
        check(&app.main_menu_entries());
        let board = app.board_menu_entries();
        assert!(matches!(
            board.first(),
            Some(MenuEntry::Command {
                command: Cmd::BoardTool(BoardTool::Select),
                ..
            })
        ));
        for template in ["mind-map", "blank-canvas"] {
            app.new_doc(templates::instantiate(template));
            let board = app.board_menu_entries();
            check(&board);
            for (command, label) in ThinodaApp::board_menu_commands() {
                let current = matches!(command, Cmd::BoardRoot(mode) if app.doc().unwrap().doc.sheet().root_mode == mode);
                assert_eq!(
                    commands(&board).iter().filter(|c| **c == &command).count(),
                    usize::from(!current),
                    "{template}: {label}"
                );
            }
        }
        let exports = file_exports();
        let choices = commands(&exports);
        assert_eq!(choices.len(), EXPORT_MENU.len());
        for format in EXPORT_MENU {
            assert!(choices.contains(&&Cmd::Export(*format)), "{format:?}");
        }
    }

    fn commands(entries: &[MenuEntry]) -> Vec<&Cmd> {
        entries
            .iter()
            .flat_map(|e| match e {
                MenuEntry::Submenu { entries, .. } => commands(entries),
                MenuEntry::Command { command, .. } => vec![command],
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn software_templates_are_hidden_from_the_file_menu_until_enabled() {
        let mut app = ThinodaApp::headless();
        let contains_software_category = |entries: Vec<MenuEntry>| {
            entries
                .into_iter()
                .find_map(|entry| match entry {
                    MenuEntry::Submenu { label, entries } if label == "New from Template…" => {
                        Some(entries)
                    }
                    _ => None,
                })
                .expect("template submenu")
                .iter()
                .any(|entry| {
                    matches!(entry, MenuEntry::Submenu { label, .. } if label == "Software")
                })
        };
        assert!(!contains_software_category(app.file_menu_entries()));
        let original = app.doc().map(|doc| doc.doc.workbook().clone());
        app.exec(
            &egui::Context::default(),
            Cmd::NewFromTemplate("software-handoff"),
        );
        assert_eq!(app.doc().map(|doc| doc.doc.workbook().clone()), original);
        app.settings.enable_software_board_features = true;
        assert!(contains_software_category(app.file_menu_entries()));
    }

    #[test]
    fn browser_recovery_menu_retains_all_copies_after_the_notice_expires() {
        let mut app = ThinodaApp::headless();
        let conflicts: Vec<_> = (0..24)
            .map(|index| crate::files::MigrationConflict {
                original: format!("/Documents/folder-{index}/document.thinoda"),
                preserved: format!("/Documents/.thinoda-legacy/path/{index:064x}/document.thinoda"),
            })
            .collect();
        app.apply_browser_migration(MigrationReport {
            backend: "indexeddb".into(),
            verified: conflicts.len(),
            conflicts: conflicts.clone(),
        });
        app.toasts.tick(60.0);
        assert!(
            app.toasts
                .texts()
                .any(|text| text.contains("Recovered browser documents"))
        );

        let file = app.file_menu_entries();
        let entries = file
            .iter()
            .find_map(|entry| match entry {
                MenuEntry::Submenu { label, entries } if label == "Recovered browser documents" => {
                    Some(entries)
                }
                _ => None,
            })
            .expect("recovery submenu");
        let mut all = vec![];
        for entry in entries {
            match entry {
                MenuEntry::Submenu { entries, .. } => all.extend(entries),
                _ => all.push(entry),
            }
        }
        assert_eq!(all.len(), conflicts.len());
        for (entry, conflict) in all.into_iter().zip(&conflicts) {
            assert!(matches!(
                entry,
                MenuEntry::Command { label, command: Cmd::OpenPath(path) }
                    if label.starts_with(&conflict.original)
                        && path == std::path::Path::new(&conflict.preserved)
                        && app.command_available(&Cmd::OpenPath(path.clone()))
            ));
        }
    }

    #[test]
    fn browser_recovery_opens_as_an_unsaved_copy_even_after_import_confirmation() {
        let mut app = ThinodaApp::headless();
        let path =
            std::path::PathBuf::from("/Documents/.thinoda-legacy/path/content/recovered.thinoda");
        app.apply_browser_migration(MigrationReport {
            backend: "opfs".into(),
            verified: 1,
            conflicts: vec![crate::files::MigrationConflict {
                original: "/Documents/recovered.thinoda".into(),
                preserved: path.to_string_lossy().into_owned(),
            }],
        });
        let mut doc = OpenDoc::new(Workbook::default());
        doc.path = Some(path.clone());
        app.add_opened(
            &path,
            Ok((doc, vec![thinoda_io::ImportWarning::Formatting])),
        );
        app.resolve_import(true);

        let doc = app.doc().expect("opened recovery copy");
        assert!(doc.is_dirty());
        assert!(doc.path.is_none());
        assert_eq!(doc.import_source.as_deref(), Some(path.as_path()));
        assert!(doc.ensure_export_destination(&path).is_err());
        assert!(
            !app.settings
                .recent_files
                .iter()
                .any(|recent| recent.path == path)
        );
    }

    #[test]
    fn browser_recovery_menu_scrolls_to_and_opens_the_last_copy() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("recovered.thinoda");
        OpenDoc::new(Workbook::default())
            .save_to(&path, false)
            .unwrap();
        let conflicts = (0..24)
            .map(|index| crate::files::MigrationConflict {
                original: format!("/Documents/folder-{index}/document.thinoda"),
                preserved: path.to_string_lossy().into_owned(),
            })
            .collect();
        let mut app = ThinodaApp::headless();
        app.apply_browser_migration(MigrationReport {
            backend: "indexeddb".into(),
            verified: 24,
            conflicts,
        });
        let version: String = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .chars()
            .take(12)
            .collect();
        let last = format!("/Documents/folder-23/document.thinoda [{version}]");
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 500.0))
            .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(5);
        harness.get_by_label("Main Menu").click();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, "File").click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Button, "Recovered browser documents")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Button, "21–24")
            .scroll_to_me();
        harness.run_steps(6);
        harness.get_by_role_and_label(Role::Button, "21–24").click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Button, &last)
            .scroll_to_me();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, &last).click();
        harness.run_steps(5);
        let doc = harness.state().doc().expect("opened recovery copy");
        assert!(doc.is_dirty());
        assert!(doc.path.is_none());
        assert_eq!(doc.import_source.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn browser_recovery_messages_are_localized() {
        for key in [
            "Recovered browser documents",
            "Preserved browser documents are available in File > Recovered browser documents.",
        ] {
            assert!(crate::i18n::has_translations(key), "{key}");
        }
    }
}
