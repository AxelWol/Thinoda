//! Categorized SmartArt & Smart Object Gallery dialog (Insert and Switch Layout)
//! plus the compact floating part-action strip for interactive diagram parts.

use std::collections::BTreeMap;

use egui::{Color32, Context, Id, Rect, Stroke, StrokeKind, Ui, vec2};
use thinoda_core::{
    CanvasObjectId,
    data_table::{ColumnId, DataTable, DataTableId, RowId},
    smart_diagram::{AddNodePosition, DiagramCategory, starter_diagram_table},
    smart_object::{SeriesOrientation, SmartObjectRef, SmartViewRef},
    smart_view::{
        InterpreterBudget, SmartMarkFamily, SmartScene, SmartViewContext, SmartViewDefinition,
        builtin_smart_view_definitions, interpret_smart_view,
    },
};

use crate::{app::ThinodaApp, i18n::t};

#[derive(Clone, PartialEq, Eq)]
enum GalleryMode {
    Insert,
    SwitchLayout {
        object_id: CanvasObjectId,
        document_key: String,
        document_instance: u64,
        sheet_index: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GalleryFilter {
    All,
    Charts,
    Timeline,
    Diagram(DiagramCategory),
}

impl GalleryFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Charts => "Charts",
            Self::Timeline => "Timeline",
            Self::Diagram(cat) => cat.label(),
        }
    }

    fn matches(self, def: &SmartViewDefinition) -> bool {
        match self {
            Self::All => true,
            Self::Charts => !matches!(
                def.mark,
                SmartMarkFamily::Timeline | SmartMarkFamily::Diagram
            ),
            Self::Timeline => def.mark == SmartMarkFamily::Timeline,
            Self::Diagram(cat) => def.category == Some(cat),
        }
    }
}

#[derive(Clone)]
struct GalleryState {
    mode: GalleryMode,
    filter: GalleryFilter,
    search: String,
    selected_id: String,
}

fn gallery_state_id() -> Id {
    Id::unique("thinoda_smart_object_gallery_state")
}

pub(crate) fn open_insert(ctx: &Context) {
    let default_id = builtin_smart_view_definitions()
        .iter()
        .find(|d| d.id == "diagram.list.block")
        .or_else(|| builtin_smart_view_definitions().first())
        .map(|d| d.id.clone())
        .unwrap_or_default();
    ctx.data_mut(|data| {
        data.insert_temp(
            gallery_state_id(),
            GalleryState {
                mode: GalleryMode::Insert,
                filter: GalleryFilter::All,
                search: String::new(),
                selected_id: default_id,
            },
        );
    });
}

pub(crate) fn open_switch_layout(
    ctx: &Context,
    document: &crate::doc::OpenDoc,
    object_id: CanvasObjectId,
    current_def: &str,
) {
    let initial_filter = builtin_smart_view_definitions()
        .iter()
        .find(|d| d.id == current_def)
        .and_then(|d| d.category)
        .map_or(GalleryFilter::All, GalleryFilter::Diagram);
    ctx.data_mut(|data| {
        data.insert_temp(
            gallery_state_id(),
            GalleryState {
                mode: GalleryMode::SwitchLayout {
                    object_id,
                    document_key: document.key.clone(),
                    document_instance: document.doc.instance_id(),
                    sheet_index: document.doc.active_index(),
                },
                filter: initial_filter,
                search: String::new(),
                selected_id: current_def.to_owned(),
            },
        );
    });
}

fn cached_thumbnail_scene(ctx: &Context, def: &SmartViewDefinition, dark: bool) -> SmartScene {
    let key = Id::unique(("smart_gallery_thumb", def.id.as_str(), dark));
    if let Some(scene) = ctx.data(|d| d.get_temp::<SmartScene>(key)) {
        return scene;
    }
    let scene = build_preview_scene_for_def(def, dark);
    ctx.data_mut(|d| d.insert_temp(key, scene.clone()));
    scene
}

fn build_preview_scene_for_def(def: &SmartViewDefinition, dark: bool) -> SmartScene {
    let (table, bindings) = if let Some(spec) = &def.diagram {
        let mut c = 1u64;
        let mut r = 100u64;
        starter_diagram_table(
            DataTableId(1),
            spec.starter_preset,
            || {
                let id = ColumnId(c);
                c += 1;
                id
            },
            || {
                let id = RowId(r);
                r += 1;
                id
            },
        )
    } else {
        starter_non_diagram_preview_table(def)
    };
    let object = SmartObjectRef {
        table: DataTableId(1),
        view: SmartViewRef {
            package: def.package.clone(),
            definition: def.id.clone(),
            definition_hash: def.content_hash(),
            package_resource: None,
        },
        edit_revision: 0,
        bindings,
        elements: BTreeMap::new(),
        options: BTreeMap::new(),
        series_orientation: SeriesOrientation::Columns,
    };
    let context = SmartViewContext {
        background: Some(if dark {
            thinoda_core::Color::rgb(30, 32, 38)
        } else {
            thinoda_core::Color::rgb(255, 255, 255)
        }),
        ..SmartViewContext::default()
    };
    interpret_smart_view(
        &table,
        &object,
        Some(def),
        &context,
        InterpreterBudget::default(),
    )
}

fn starter_non_diagram_preview_table(
    def: &SmartViewDefinition,
) -> (DataTable, BTreeMap<String, Vec<ColumnId>>) {
    use thinoda_core::data_table::{Cell, Column, ColumnKind, Row};
    let mut table = DataTable::new(DataTableId(1));
    let mut bindings = BTreeMap::new();
    match def.mark {
        SmartMarkFamily::Timeline => {
            use thinoda_core::schedule::LocalDate;
            table.columns = vec![
                Column::new(ColumnId(1), "Event ID", ColumnKind::Text),
                Column::new(ColumnId(2), "Start", ColumnKind::Date),
                Column::new(ColumnId(3), "Title", ColumnKind::Text),
            ];
            table.rows = [(1, 15, "Plan"), (2, 10, "Build"), (3, 20, "Ship")]
                .into_iter()
                .enumerate()
                .map(|(i, (m, d, title))| {
                    Row::new(
                        RowId(i as u64 + 1),
                        vec![
                            Cell::Text(format!("E{}", i + 1)),
                            Cell::Date(LocalDate::new(2025, m, d).unwrap()),
                            Cell::Text(title.into()),
                        ],
                    )
                })
                .collect();
            bindings.insert("event_id".into(), vec![ColumnId(1)]);
            bindings.insert("start".into(), vec![ColumnId(2)]);
            bindings.insert("title".into(), vec![ColumnId(3)]);
        }
        SmartMarkFamily::Scatter => {
            table.columns = vec![
                Column::new(ColumnId(1), "X", ColumnKind::Number),
                Column::new(ColumnId(2), "Y", ColumnKind::Number),
            ];
            table.rows = [(1.0, 5.0), (2.0, 3.0), (3.0, 8.0), (4.0, 6.0)]
                .into_iter()
                .enumerate()
                .map(|(i, (x, y))| {
                    Row::new(RowId(i as u64 + 1), vec![Cell::Number(x), Cell::Number(y)])
                })
                .collect();
            bindings.insert("x".into(), vec![ColumnId(1)]);
            bindings.insert("values".into(), vec![ColumnId(2)]);
        }
        SmartMarkFamily::Pie | SmartMarkFamily::Doughnut => {
            table.columns = vec![
                Column::new(ColumnId(1), "Category", ColumnKind::Text),
                Column::new(ColumnId(2), "Value", ColumnKind::Number),
            ];
            table.rows = [("A", 5.0), ("B", 3.0), ("C", 7.0), ("D", 4.0)]
                .into_iter()
                .enumerate()
                .map(|(i, (c, v))| {
                    Row::new(
                        RowId(i as u64 + 1),
                        vec![Cell::Text(c.into()), Cell::Number(v)],
                    )
                })
                .collect();
            bindings.insert("category".into(), vec![ColumnId(1)]);
            bindings.insert("values".into(), vec![ColumnId(2)]);
        }
        _ => {
            table.columns = vec![
                Column::new(ColumnId(1), "Category", ColumnKind::Text),
                Column::new(ColumnId(2), "Series 1", ColumnKind::Number),
                Column::new(ColumnId(3), "Series 2", ColumnKind::Number),
            ];
            table.rows = [("A", 6.0, 4.0), ("B", 4.0, 7.0), ("C", 8.0, 5.0)]
                .into_iter()
                .enumerate()
                .map(|(i, (c, a, b))| {
                    Row::new(
                        RowId(i as u64 + 1),
                        vec![Cell::Text(c.into()), Cell::Number(a), Cell::Number(b)],
                    )
                })
                .collect();
            bindings.insert("category".into(), vec![ColumnId(1)]);
            bindings.insert("values".into(), vec![ColumnId(2), ColumnId(3)]);
        }
    }
    (table, bindings)
}

/// Renders the SmartArt Gallery dialog (when open) and the floating part-action strip.
pub(crate) fn show(ctx: &Context, app: &mut ThinodaApp) {
    show_gallery_dialog(ctx, app);
    show_part_toolbar(ctx, app);
}

fn show_gallery_dialog(ctx: &Context, app: &mut ThinodaApp) {
    let Some(mut state) = ctx.data(|d| d.get_temp::<GalleryState>(gallery_state_id())) else {
        return;
    };
    let mut open = true;
    let mut confirm: Option<String> = None;
    let mut cancel = false;
    let switch_only = matches!(state.mode, GalleryMode::SwitchLayout { .. });
    let window_title = if switch_only {
        t("Change SmartArt layout")
    } else {
        t("SmartArt gallery")
    };

    let viewport = ctx.content_rect();
    let default_size = vec2(
        (viewport.width() - 48.0).clamp(360.0, 920.0),
        (viewport.height() - 64.0).clamp(320.0, 620.0),
    );
    egui::Window::new(window_title)
        .id(Id::unique("thinoda_smart_object_gallery_window"))
        .open(&mut open)
        .resizable(true)
        .constrain_to(viewport)
        .default_size(default_size)
        .min_size(vec2(300.0, 260.0))
        .show(ctx, |ui| {
            let footer_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y + 6.0;
            egui::Panel::bottom("smart_gallery_footer")
                .exact_size(footer_h)
                .resizable(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    ui.separator();
                    ui.horizontal(|ui| {
                        let primary_label = if switch_only {
                            t("Apply layout")
                        } else {
                            t("Insert")
                        };
                        if ui
                            .add_enabled(
                                !state.selected_id.is_empty(),
                                egui::Button::new(primary_label),
                            )
                            .clicked()
                        {
                            confirm = Some(state.selected_id.clone());
                        }
                        if ui.button(t("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });

            let mut filters = vec![GalleryFilter::All];
            if !switch_only {
                filters.push(GalleryFilter::Charts);
                filters.push(GalleryFilter::Timeline);
            }
            for &cat in DiagramCategory::ALL {
                filters.push(GalleryFilter::Diagram(cat));
            }
            if !filters.contains(&state.filter) {
                state.filter = GalleryFilter::All;
            }

            let needle = state.search.trim().to_lowercase();
            let matching: Vec<&'static SmartViewDefinition> = builtin_smart_view_definitions()
                .iter()
                .filter(|def| !switch_only || def.mark == SmartMarkFamily::Diagram)
                .filter(|def| state.filter.matches(def))
                .filter(|def| {
                    needle.is_empty()
                        || def.title.to_lowercase().contains(&needle)
                        || t(&def.title).to_lowercase().contains(&needle)
                        || def.description.as_deref().is_some_and(|d| {
                            d.to_lowercase().contains(&needle)
                                || t(d).to_lowercase().contains(&needle)
                        })
                })
                .collect();
            if !matching.iter().any(|d| d.id == state.selected_id) {
                state.selected_id = matching.first().map(|d| d.id.clone()).unwrap_or_default();
            }

            ui.horizontal(|ui| {
                ui.label(t("Search"));
                ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .hint_text(t("Search layouts…"))
                        .desired_width(220.0),
                );
            });
            ui.separator();

            let narrow = ui.available_width() < 640.0;
            let dark = ui.visuals().dark_mode;
            if narrow {
                egui::ScrollArea::vertical()
                    .id_salt("smart_gallery_body_narrow")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::ComboBox::from_id_salt("smart_gallery_cat_narrow")
                            .selected_text(t(state.filter.label()))
                            .show_ui(ui, |ui| {
                                for f in &filters {
                                    ui.selectable_value(&mut state.filter, *f, t(f.label()));
                                }
                            });
                        ui.add_space(4.0);
                        render_thumbnail_grid(
                            ui,
                            &matching,
                            &mut state.selected_id,
                            &mut confirm,
                            dark,
                        );
                        ui.separator();
                        render_selected_preview(ui, &matching, &state.selected_id, dark);
                    });
            } else {
                let total_w = ui.available_width();
                let cat_w = 148.0_f32.min(total_w * 0.22);
                let preview_w = 240.0_f32.min(total_w * 0.30);
                let grid_w = (total_w - cat_w - preview_w - 20.0).max(200.0);
                let body_h = ui.available_height().max(180.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(cat_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("smart_gallery_cats")
                                .show(ui, |ui| {
                                    for f in &filters {
                                        let selected = state.filter == *f;
                                        if ui
                                            .add_sized(
                                                vec2(cat_w - 10.0, 24.0),
                                                egui::Button::selectable(selected, t(f.label())),
                                            )
                                            .clicked()
                                        {
                                            state.filter = *f;
                                        }
                                    }
                                });
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        vec2(grid_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("smart_gallery_grid")
                                .show(ui, |ui| {
                                    render_thumbnail_grid(
                                        ui,
                                        &matching,
                                        &mut state.selected_id,
                                        &mut confirm,
                                        dark,
                                    );
                                });
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        vec2(preview_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            render_selected_preview(ui, &matching, &state.selected_id, dark);
                        },
                    );
                });
            }
        });

    if let Some(chosen_id) = confirm {
        let mode = state.mode;
        ctx.data_mut(|d| d.remove::<GalleryState>(gallery_state_id()));
        match mode {
            GalleryMode::Insert => {
                app.insert_board_smart_object_public(ctx, &chosen_id);
            }
            GalleryMode::SwitchLayout {
                object_id,
                document_key,
                document_instance,
                sheet_index,
            } => {
                let mut err: Option<String> = None;
                let matches_owner = app.doc().is_some_and(|doc| {
                    doc.key == document_key
                        && doc.doc.instance_id() == document_instance
                        && doc.doc.active_index() == sheet_index
                });
                if !matches_owner {
                    err = Some(
                        t("The original document or sheet is no longer active. Cancel and reopen this dialog.")
                            .to_owned(),
                    );
                } else if let Some(doc) = app.doc_mut()
                    && let Err(error) =
                        doc.view
                            .smart_diagram_switch_layout(&mut doc.doc, object_id, &chosen_id)
                {
                    err = Some(error.to_string());
                }
                if let Some(error) = err {
                    app.toasts.error(error);
                }
            }
        }
        return;
    }

    if !open || cancel {
        ctx.data_mut(|d| d.remove::<GalleryState>(gallery_state_id()));
    } else {
        ctx.data_mut(|d| d.insert_temp(gallery_state_id(), state));
    }
}

fn render_thumbnail_grid(
    ui: &mut Ui,
    defs: &[&'static SmartViewDefinition],
    selected_id: &mut String,
    confirm: &mut Option<String>,
    dark: bool,
) {
    if defs.is_empty() {
        ui.label(t("No matching layouts"));
        return;
    }
    let tile_w = 112.0_f32;
    let tile_h = 84.0_f32;
    let spacing = 8.0_f32;
    let cols = ((ui.available_width() + spacing) / (tile_w + spacing))
        .floor()
        .max(1.0) as usize;
    for row in defs.chunks(cols) {
        ui.horizontal(|ui| {
            for def in row {
                let is_selected = *selected_id == def.id;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(tile_w, tile_h), egui::Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, is_selected, t(&def.title))
                });
                if ui.is_rect_visible(rect) {
                    let bg = if is_selected {
                        ui.visuals().selection.bg_fill.gamma_multiply(0.35)
                    } else if response.hovered() {
                        ui.visuals().widgets.hovered.bg_fill
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    };
                    let stroke = if is_selected {
                        Stroke::new(2.0, ui.visuals().selection.stroke.color)
                    } else {
                        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
                    };
                    ui.painter().rect(rect, 5.0, bg, stroke, StrokeKind::Inside);
                    let thumb_rect = Rect::from_min_size(
                        rect.min + vec2(4.0, 4.0),
                        vec2(tile_w - 8.0, tile_h - 24.0),
                    );
                    let scene = cached_thumbnail_scene(ui.ctx(), def, dark);
                    thinoda_canvas::paint_smart_preview(ui, thumb_rect, &scene, dark);
                    let label_rect = Rect::from_min_max(
                        egui::pos2(rect.left() + 4.0, thumb_rect.bottom() + 2.0),
                        egui::pos2(rect.right() - 4.0, rect.bottom() - 2.0),
                    );
                    ui.painter().with_clip_rect(label_rect).text(
                        label_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        t(&def.title),
                        egui::FontId::proportional(10.0),
                        ui.visuals().text_color(),
                    );
                }
                if response.clicked() {
                    *selected_id = def.id.clone();
                }
                if response.double_clicked() {
                    *selected_id = def.id.clone();
                    *confirm = Some(def.id.clone());
                }
            }
        });
        ui.add_space(4.0);
    }
}

fn render_selected_preview(
    ui: &mut Ui,
    defs: &[&'static SmartViewDefinition],
    selected_id: &str,
    dark: bool,
) {
    let Some(def) = defs.iter().copied().find(|d| d.id == selected_id) else {
        return;
    };
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(w, (w * 9.0 / 16.0).clamp(90.0, 160.0)),
        egui::Sense::hover(),
    );
    let scene = cached_thumbnail_scene(ui.ctx(), def, dark);
    thinoda_canvas::paint_smart_preview(ui, rect, &scene, dark);
    ui.add_space(6.0);
    ui.strong(t(&def.title));
    if let Some(desc) = &def.description {
        ui.label(t(desc));
    }
}

/// Floating compact action bar shown when an unlocked SmartArt diagram part is selected.
fn show_part_toolbar(ctx: &Context, app: &mut ThinodaApp) {
    let (obj_id, row_id, part_rect, is_hierarchy, current_def) = {
        let Some(doc) = app.doc() else { return };
        if doc.view.is_editing_smart_part() {
            return;
        }
        let sheet = doc.doc.sheet();
        let Some((obj_id, row_id)) = doc.view.active_smart_part(sheet) else {
            return;
        };
        let Some(part_rect) = doc.view.smart_part_screen_rect(ctx, sheet, obj_id, row_id) else {
            return;
        };
        let smart = sheet.canvas.object(obj_id).and_then(|o| o.smart.as_ref());
        let def = smart.and_then(|s| {
            thinoda_core::smart_view::resolve_smart_view_definition(&s.view, &sheet.resources)
                .ok()
                .flatten()
        });
        let is_hierarchy =
            def.as_ref().and_then(|d| d.category) == Some(DiagramCategory::Hierarchy);
        let current_def = smart.map(|s| s.view.definition.clone()).unwrap_or_default();
        (obj_id, row_id, part_rect, is_hierarchy, current_def)
    };

    let viewport = ctx.content_rect();
    let pos = egui::pos2(
        part_rect.center().x.clamp(
            viewport.left() + 180.0,
            (viewport.right() - 180.0).max(viewport.left() + 180.0),
        ),
        (part_rect.top() - 38.0).max(viewport.top() + 8.0),
    );
    let mut action: Option<PartAction> = None;

    egui::Area::new(Id::unique("thinoda_smart_part_toolbar"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(pos)
        .constrain_to(viewport)
        .show(ctx, |ui| {
            let fill = if ui.visuals().dark_mode {
                Color32::from_rgb(34, 38, 46)
            } else {
                Color32::from_rgb(252, 253, 255)
            };
            egui::Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(
                    1.0,
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                ))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button(t("Edit")).clicked() {
                            action = Some(PartAction::EditText);
                        }
                        if ui.small_button(t("+ After")).clicked() {
                            action = Some(PartAction::Add(AddNodePosition::After));
                        }
                        if ui.small_button(t("+ Child")).clicked() {
                            action = Some(PartAction::Add(AddNodePosition::Child));
                        }
                        if is_hierarchy && ui.small_button(t("+ Assistant")).clicked() {
                            action = Some(PartAction::Add(AddNodePosition::Assistant));
                        }
                        if ui.small_button(t("Promote")).clicked() {
                            action = Some(PartAction::Promote);
                        }
                        if ui.small_button(t("Demote")).clicked() {
                            action = Some(PartAction::Demote);
                        }
                        if ui
                            .small_button("◀")
                            .on_hover_text(t("Move earlier"))
                            .clicked()
                        {
                            action = Some(PartAction::Move(true));
                        }
                        if ui
                            .small_button("▶")
                            .on_hover_text(t("Move later"))
                            .clicked()
                        {
                            action = Some(PartAction::Move(false));
                        }
                        if ui.small_button(t("Delete")).clicked() {
                            action = Some(PartAction::Delete);
                        }
                        if ui.small_button(t("Layout…")).clicked() {
                            action = Some(PartAction::SwitchLayout);
                        }
                    });
                });
        });

    let Some(act) = action else { return };
    let mut err: Option<String> = None;
    match act {
        PartAction::SwitchLayout => {
            if let Some(doc) = app.doc() {
                open_switch_layout(ctx, doc, obj_id, &current_def);
            }
        }
        PartAction::EditText => {
            if let Some(doc) = app.doc_mut() {
                doc.view.begin_smart_part_edit(&doc.doc, obj_id, row_id);
            }
        }
        PartAction::Add(pos) => {
            let new_title = t("New item").to_owned();
            if let Some(doc) = app.doc_mut() {
                match doc.view.smart_diagram_add_part(
                    &mut doc.doc,
                    obj_id,
                    Some(row_id),
                    pos,
                    &new_title,
                ) {
                    Ok(new_row) => {
                        doc.view.begin_smart_part_edit(&doc.doc, obj_id, new_row);
                    }
                    Err(error) => err = Some(error.to_string()),
                }
            }
        }
        PartAction::Promote => {
            if let Some(doc) = app.doc_mut()
                && let Err(error) =
                    doc.view
                        .smart_diagram_promote_part(&mut doc.doc, obj_id, row_id)
            {
                err = Some(error.to_string());
            }
        }
        PartAction::Demote => {
            if let Some(doc) = app.doc_mut()
                && let Err(error) = doc
                    .view
                    .smart_diagram_demote_part(&mut doc.doc, obj_id, row_id)
            {
                err = Some(error.to_string());
            }
        }
        PartAction::Move(earlier) => {
            if let Some(doc) = app.doc_mut()
                && let Err(error) =
                    doc.view
                        .smart_diagram_move_part(&mut doc.doc, obj_id, row_id, earlier)
            {
                err = Some(error.to_string());
            }
        }
        PartAction::Delete => {
            if let Some(doc) = app.doc_mut()
                && let Err(error) = doc
                    .view
                    .smart_diagram_delete_part(&mut doc.doc, obj_id, row_id)
            {
                err = Some(error.to_string());
            }
        }
    }
    if let Some(error) = err {
        app.toasts.error(error);
    }
}

enum PartAction {
    EditText,
    Add(AddNodePosition),
    Promote,
    Demote,
    Move(bool),
    Delete,
    SwitchLayout,
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn gallery_inserts_smartart_diagram_and_switches_layout_preserving_data() {
        let mut harness = Harness::builder()
            .with_size(vec2(1200.0, 900.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                ThinodaApp::headless(),
            );
        crate::install_context(&harness.ctx);
        harness.run_steps(3);

        // Open gallery in insert mode, filter to Process, choose Chevron process, Insert.
        open_insert(&harness.ctx);
        harness.run_steps(4);
        harness
            .get_by_role_and_label(egui::Role::Button, "Process")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Chevron process")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Insert")
            .click();
        harness.run_steps(4);

        let (obj_id, initial_rows) = {
            let sheet = harness.state().doc().unwrap().doc.sheet();
            assert_eq!(sheet.canvas.objects.len(), 1);
            let obj = &sheet.canvas.objects[0];
            let smart = obj.smart.as_ref().unwrap();
            assert_eq!(smart.view.definition, "diagram.process.chevron");
            let rows = match &sheet.data_tables[&smart.table] {
                thinoda_core::data_table::DataTableRecord::Typed(t) => t.rows.len(),
                _ => 0,
            };
            (obj.id, rows)
        };
        assert_eq!(initial_rows, 4);

        // Open gallery in Switch Layout mode and switch to Basic cycle preserving data.
        open_switch_layout(
            &harness.ctx,
            harness.state().doc().unwrap(),
            obj_id,
            "diagram.process.chevron",
        );
        harness.run_steps(4);
        harness
            .get_by_role_and_label(egui::Role::Button, "Cycle")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Basic cycle")
            .click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(egui::Role::Button, "Apply layout")
            .click();
        harness.run_steps(4);

        let sheet = harness.state().doc().unwrap().doc.sheet();
        let smart = sheet.canvas.object(obj_id).unwrap().smart.as_ref().unwrap();
        assert_eq!(smart.view.definition, "diagram.cycle.basic");
        let rows = match &sheet.data_tables[&smart.table] {
            thinoda_core::data_table::DataTableRecord::Typed(t) => t.rows.len(),
            _ => 0,
        };
        assert_eq!(rows, initial_rows);
    }

    #[test]
    fn gallery_renders_cleanly_on_narrow_web_viewport() {
        let mut harness = Harness::builder()
            .with_size(vec2(420.0, 600.0))
            .build_ui_state(
                |ui, app: &mut ThinodaApp| {
                    app.draw(ui);
                    show(ui.ctx(), app);
                },
                ThinodaApp::headless(),
            );
        crate::install_context(&harness.ctx);
        harness.run_steps(3);
        open_insert(&harness.ctx);
        harness.run_steps(4);
        let insert_btn = harness
            .get_by_role_and_label(egui::Role::Button, "Insert")
            .rect();
        assert!(harness.ctx.content_rect().contains_rect(insert_btn));
        harness
            .get_by_role_and_label(egui::Role::Button, "Insert")
            .click();
        harness.run_steps(4);
        assert_eq!(
            harness
                .state()
                .doc()
                .unwrap()
                .doc
                .sheet()
                .canvas
                .objects
                .len(),
            1
        );
    }
}
