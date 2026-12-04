//! Rendering and accessible details for data-bound Smart Objects.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use std::hash::{Hash, Hasher};
use thinoda_core::{
    CanvasObject, Color, Sheet, Vec2,
    board::rotate_around,
    data_table::DataTableRecord,
    smart_view::{
        InterpreterBudget, SceneRect, SmartMark, SmartScene, SmartTextRole, SmartViewAsOf,
        SmartViewContext, interpret_smart_view, resolve_smart_view_definition,
    },
    theme::Theme,
};

use crate::render::{PaintOptions, Xf, color32};

#[derive(Clone)]
struct CachedScene {
    key: u64,
    scene: SmartScene,
}

fn render_key(
    sheet: &Sheet,
    object: &CanvasObject,
    palette: &[Color],
    locale: &str,
    as_of: Option<SmartViewAsOf>,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    if let Ok(revision) = sheet.smart_object_revision(object.id) {
        revision.object_edit_revision.hash(&mut hasher);
        revision.data_table_revision.hash(&mut hasher);
        revision.definition_hash.hash(&mut hasher);
        revision.options_hash.hash(&mut hasher);
    }
    for value in [
        object.rect.min.x,
        object.rect.min.y,
        object.rect.size.x,
        object.rect.size.y,
        object.rotation,
    ] {
        value.to_bits().hash(&mut hasher);
    }
    for color in palette {
        color.r.hash(&mut hasher);
        color.g.hash(&mut hasher);
        color.b.hash(&mut hasher);
        color.a.hash(&mut hasher);
    }
    locale.hash(&mut hasher);
    as_of
        .map(|value| {
            (
                value.local.date.ordinal(),
                value.local.hour,
                value.local.minute,
                value.local.second,
                value.utc_seconds,
            )
        })
        .hash(&mut hasher);
    hasher.finish()
}

fn current_local_as_of() -> Option<SmartViewAsOf> {
    use chrono::{Datelike, Timelike};

    let now = chrono::Local::now();
    let local_date = thinoda_core::schedule::LocalDate::new(
        u16::try_from(now.year()).ok()?,
        u8::try_from(now.month()).ok()?,
        u8::try_from(now.day()).ok()?,
    )
    .ok()?;
    let utc_seconds = now.timestamp().checked_add(62_135_596_800)?;
    let local = thinoda_core::data_table::DateTimeValue::floating(
        local_date,
        u8::try_from(now.hour()).ok()?,
        u8::try_from(now.minute()).ok()?,
        u8::try_from(now.second()).ok()?,
    );
    Some(SmartViewAsOf { local, utc_seconds })
}

pub(crate) fn paint(
    painter: &Painter,
    sheet: &Sheet,
    object: &CanvasObject,
    xf: Xf,
    options: &PaintOptions<'_>,
) {
    let Some(smart) = object.smart.as_ref() else {
        return;
    };
    let locale = sheet
        .data_tables
        .get(&smart.table)
        .and_then(DataTableRecord::as_typed)
        .and_then(|table| table.locale_hint.clone())
        .or_else(|| options.locale.map(str::to_owned))
        .unwrap_or_else(|| "en".into());
    let theme = Theme::for_settings(&sheet.theme);
    let (definition, definition_error) =
        match resolve_smart_view_definition(&smart.view, &sheet.resources) {
            Ok(definition) => (definition, None),
            Err(error) => (None, Some(error)),
        };
    let as_of = smart
        .options
        .get("todayMarker")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        .then(current_local_as_of)
        .flatten();
    if as_of.is_some() {
        painter
            .ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }
    let context = SmartViewContext {
        rect: SceneRect {
            x: f64::from(object.rect.min.x),
            y: f64::from(object.rect.min.y),
            width: f64::from(object.rect.size.x),
            height: f64::from(object.rect.size.y),
        },
        palette: theme.palette.clone(),
        locale,
        as_of,
        background: Some(if options.dark {
            Color::rgb(30, 32, 38)
        } else {
            Color::rgb(255, 255, 255)
        }),
    };
    let cache_id = egui::Id::unique(("smart-object-render-cache", object.id.0));
    let key = render_key(
        sheet,
        object,
        &theme.palette,
        &context.locale,
        context.as_of,
    );
    let cached = painter
        .ctx()
        .data(|data| data.get_temp::<CachedScene>(cache_id))
        .filter(|cache| cache.key == key);
    let scene = cached.map_or_else(
        || {
            let scene = match (
                definition_error.as_deref(),
                sheet
                    .data_tables
                    .get(&smart.table)
                    .and_then(DataTableRecord::as_typed),
            ) {
                (Some(error), _) => unavailable_scene(&format!(
                    "Smart Object definition could not be resolved: {error}"
                )),
                (None, Some(table)) => interpret_smart_view(
                    table,
                    smart,
                    definition.as_ref(),
                    &context,
                    InterpreterBudget::default(),
                ),
                (None, None) => unavailable_scene("Smart Object data is unavailable"),
            };
            painter.ctx().data_mut(|data| {
                data.insert_temp(
                    cache_id,
                    CachedScene {
                        key,
                        scene: scene.clone(),
                    },
                )
            });
            scene
        },
        |cache| cache.scene,
    );

    let rect = object_screen_rect(
        object,
        SceneRect {
            x: f64::from(object.rect.min.x),
            y: f64::from(object.rect.min.y),
            width: f64::from(object.rect.size.x),
            height: f64::from(object.rect.size.y),
        },
        xf,
    );
    if rect.is_positive() {
        let background = object.style.fill.map(color32).unwrap_or(if options.dark {
            Color32::from_rgb(35, 38, 45)
        } else {
            Color32::WHITE
        });
        painter.rect_filled(rect, 3.0, with_opacity(background, object.style.opacity));
        let border = object.style.stroke.map(color32).unwrap_or(if options.dark {
            Color32::from_gray(115)
        } else {
            Color32::from_gray(175)
        });
        painter.rect_stroke(
            rect,
            3.0,
            Stroke::new(
                (object.style.stroke_width * xf.zoom).max(0.75),
                with_opacity(border, object.style.opacity),
            ),
            StrokeKind::Inside,
        );
    }

    let clip = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let neutral = if options.dark {
        Color32::from_gray(230)
    } else {
        Color32::from_gray(35)
    };
    for mark in &scene.marks {
        match mark {
            SmartMark::Rect { bounds, fill, .. } => {
                let bounds = object_screen_rect(object, *bounds, xf);
                clip.rect_filled(
                    bounds,
                    0.0,
                    with_opacity(color32(*fill), object.style.opacity),
                );
            }
            SmartMark::Path {
                points,
                closed,
                fill,
                stroke,
                ..
            } => {
                let points: Vec<_> = points
                    .iter()
                    .map(|point| object_screen_point(object, *point, xf))
                    .collect();
                if *closed && let Some(fill) = fill {
                    fill_polygon(
                        &clip,
                        &points,
                        with_opacity(color32(*fill), object.style.opacity),
                    );
                }
                if points.len() > 1 {
                    let stroke = Stroke::new(
                        (xf.zoom * 1.25).max(0.75),
                        with_opacity(color32(*stroke), object.style.opacity),
                    );
                    if *closed {
                        clip.add(egui::Shape::closed_line(points, stroke));
                    } else {
                        clip.add(egui::Shape::line(points, stroke));
                    }
                }
            }
            SmartMark::Arc {
                center,
                inner_radius,
                outer_radius,
                start_radians,
                end_radians,
                fill,
                ..
            } => {
                let radius = outer_radius.max(0.0);
                let steps = (((end_radians - start_radians).abs() * radius / 5.0).ceil() as usize)
                    .clamp(2, 128);
                let mut points = Vec::with_capacity((steps + 1) * 2);
                for step in 0..=steps {
                    let angle =
                        start_radians + (end_radians - start_radians) * step as f64 / steps as f64;
                    points.push(object_screen_point(
                        object,
                        [
                            center[0] + angle.cos() * outer_radius,
                            center[1] + angle.sin() * outer_radius,
                        ],
                        xf,
                    ));
                }
                for step in (0..=steps).rev() {
                    let angle =
                        start_radians + (end_radians - start_radians) * step as f64 / steps as f64;
                    points.push(object_screen_point(
                        object,
                        [
                            center[0] + angle.cos() * inner_radius,
                            center[1] + angle.sin() * inner_radius,
                        ],
                        xf,
                    ));
                }
                fill_polygon(
                    &clip,
                    &points,
                    with_opacity(color32(*fill), object.style.opacity),
                );
            }
            SmartMark::Point {
                center,
                radius,
                fill,
                ..
            } => {
                clip.circle_filled(
                    object_screen_point(object, *center, xf),
                    (radius * f64::from(xf.zoom)).max(1.0) as f32,
                    with_opacity(color32(*fill), object.style.opacity),
                );
            }
            SmartMark::Axis {
                start,
                end,
                ticks,
                horizontal,
                ..
            } => {
                let start = object_screen_point(object, *start, xf);
                let end = object_screen_point(object, *end, xf);
                let stroke = Stroke::new(1.0, neutral.gamma_multiply(0.62));
                clip.line_segment([start, end], stroke);
                let count = (*ticks).clamp(2, 200);
                for tick in 0..count {
                    let amount = tick as f32 / (count - 1) as f32;
                    let point = start + (end - start) * amount;
                    let half = 3.0;
                    let delta = if *horizontal {
                        vec2(0.0, half)
                    } else {
                        vec2(half, 0.0)
                    };
                    clip.line_segment([point - delta, point + delta], stroke);
                }
            }
            SmartMark::Legend { bounds, color, .. } => {
                clip.rect_filled(
                    object_screen_rect(object, *bounds, xf),
                    2.0,
                    with_opacity(color32(*color), object.style.opacity),
                );
            }
        }
    }

    for run in &scene.text_runs {
        let bounds = object_screen_rect(object, run.bounds, xf);
        let size = match run.role {
            SmartTextRole::Title => 16.0,
            SmartTextRole::Subtitle | SmartTextRole::NodeTitle => 12.0,
            SmartTextRole::Legend | SmartTextRole::DataLabel | SmartTextRole::NodeBody => 10.0,
            SmartTextRole::Category => 11.0,
        };
        let text = if run.text.is_empty() {
            &run.full_text
        } else {
            &run.text
        };
        clip.text(
            bounds.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional((size * xf.zoom).clamp(8.0, 20.0)),
            neutral,
        );
    }

    let context = painter.ctx();
    let object_id = egui::Id::unique(("smart-object", object.id.0));
    context.accesskit_node_builder(object_id, |node| {
        node.set_role(egui::accesskit::Role::Figure);
        node.set_label(
            definition
                .as_ref()
                .map_or("Smart Object", |definition| definition.title.as_str()),
        );
        let description = if object.alt_text.is_empty() {
            scene.accessible_summary.clone()
        } else {
            format!("{}. {}", object.alt_text, scene.accessible_summary)
        };
        node.set_description(description);
        node.set_bounds(accesskit_rect(rect));
        node.add_action(egui::accesskit::Action::Focus);
    });

    for (index, hit) in scene.hit_regions.iter().enumerate() {
        let bounds = object_screen_rect(object, hit.bounds, xf).intersect(rect);
        if !bounds.is_positive() {
            continue;
        }
        let id = egui::Id::unique(("smart-object-detail", object.id.0, index));
        let accessible_detail = hit.link.as_ref().map_or_else(
            || hit.tooltip.clone(),
            |link| format!("{}. Link: {link}", hit.tooltip),
        );
        context.accesskit_node_builder(id, |node| {
            node.set_role(egui::accesskit::Role::Figure);
            node.set_label(accessible_detail.clone());
            node.set_description(accessible_detail.clone());
            node.set_bounds(accesskit_rect(bounds));
            node.add_action(egui::accesskit::Action::Focus);
        });
        let focused = context.memory(|memory| memory.focused()) == Some(id);
        let hovered = context
            .pointer_hover_pos()
            .is_some_and(|pointer| bounds.contains(pointer));
        if focused || (smart.elements.get("hoverValues").copied().unwrap_or(true) && hovered) {
            let tooltip =
                egui::Tooltip::always_open(context.clone(), painter.layer_id(), id, bounds);
            let tooltip = if focused {
                tooltip
            } else {
                tooltip.at_pointer()
            };
            tooltip.accessible_name(accessible_detail).show(|ui| {
                ui.label(&hit.tooltip);
                if let Some(link) = &hit.link {
                    ui.hyperlink_to(link, link);
                }
            });
            break;
        }
    }

    if scene.placeholder {
        clip.text(
            rect.center(),
            Align2::CENTER_CENTER,
            &scene.accessible_summary,
            FontId::proportional((12.0 * xf.zoom).clamp(8.0, 16.0)),
            neutral,
        );
    }

    let _ = options;
}

fn unavailable_scene(message: &str) -> SmartScene {
    SmartScene {
        marks: Vec::new(),
        text_runs: Vec::new(),
        hit_regions: Vec::new(),
        diagnostics: Vec::new(),
        diagnostic_overflow: 0,
        accessible_summary: message.to_owned(),
        placeholder: true,
    }
}

fn object_screen_point(object: &CanvasObject, point: [f64; 2], xf: Xf) -> Pos2 {
    let point = Vec2::new(point[0] as f32, point[1] as f32);
    xf.pos(rotate_around(point, object.rect.center(), object.rotation))
}

fn object_screen_rect(object: &CanvasObject, bounds: SceneRect, xf: Xf) -> Rect {
    let points = [
        [bounds.x, bounds.y],
        [bounds.x + bounds.width, bounds.y],
        [bounds.x + bounds.width, bounds.y + bounds.height],
        [bounds.x, bounds.y + bounds.height],
    ]
    .map(|point| object_screen_point(object, point, xf));
    Rect::from_min_max(
        pos2(
            points
                .iter()
                .map(|point| point.x)
                .fold(f32::INFINITY, f32::min),
            points
                .iter()
                .map(|point| point.y)
                .fold(f32::INFINITY, f32::min),
        ),
        pos2(
            points
                .iter()
                .map(|point| point.x)
                .fold(f32::NEG_INFINITY, f32::max),
            points
                .iter()
                .map(|point| point.y)
                .fold(f32::NEG_INFINITY, f32::max),
        ),
    )
}

fn fill_polygon(painter: &Painter, points: &[Pos2], fill: Color32) {
    if points.len() < 3 {
        return;
    }
    let coordinates: Vec<_> = points
        .iter()
        .flat_map(|point| [f64::from(point.x), f64::from(point.y)])
        .collect();
    let Ok(indices) = earcutr::earcut(&coordinates, &[], 2) else {
        return;
    };
    let mut mesh = egui::Mesh::default();
    for point in points {
        mesh.colored_vertex(*point, fill);
    }
    for triangle in indices.as_chunks::<3>().0 {
        mesh.add_triangle(triangle[0] as u32, triangle[1] as u32, triangle[2] as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn with_opacity(color: Color32, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * opacity.clamp(0.0, 1.0)).round() as u8,
    )
}

fn accesskit_rect(rect: Rect) -> egui::accesskit::Rect {
    egui::accesskit::Rect {
        x0: f64::from(rect.left()),
        y0: f64::from(rect.top()),
        x1: f64::from(rect.right()),
        y1: f64::from(rect.bottom()),
    }
}

trait TypedTable {
    fn as_typed(&self) -> Option<&thinoda_core::data_table::DataTable>;
}

impl TypedTable for DataTableRecord {
    fn as_typed(&self) -> Option<&thinoda_core::data_table::DataTable> {
        match self {
            DataTableRecord::Typed(table) => Some(table),
            DataTableRecord::Opaque(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MapCanvas, MapView};
    use egui::vec2;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };
    use thinoda_core::{Document, Sheet, Workbook};

    struct CanvasState {
        doc: Document,
        view: MapView,
    }

    #[test]
    fn built_in_chart_insertion_adds_a_bound_table_as_one_undo_step() {
        for definition in thinoda_core::smart_view::builtin_smart_view_definitions()
            .iter()
            .filter(|definition| {
                definition.mark != thinoda_core::smart_view::SmartMarkFamily::Timeline
            })
        {
            let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
            let mut view = MapView::default();
            let id = view
                .insert_board_smart_object(&mut doc, &definition.id)
                .unwrap();
            let object = doc.sheet().canvas.object(id).unwrap();
            let smart = object.smart.as_ref().unwrap();
            assert_eq!(smart.view.definition, definition.id);
            assert!(doc.sheet().data_tables.contains_key(&smart.table));
            let table = doc.sheet().data_tables[&smart.table].as_typed().unwrap();
            let scene = interpret_smart_view(
                table,
                smart,
                Some(definition),
                &SmartViewContext::default(),
                InterpreterBudget::default(),
            );
            assert!(
                !scene.placeholder,
                "{} starter data does not render",
                definition.id
            );
            assert_eq!(view.board_selection, vec![id]);
            assert_eq!(doc.undo_label(), Some("Insert Smart Object"));
            assert!(doc.undo());
            assert!(doc.sheet().canvas.object(id).is_none());
            assert!(doc.sheet().data_tables.is_empty());
        }
    }

    #[test]
    fn timeline_views_insert_a_shared_data_table_with_event_roles() {
        let definition = thinoda_core::smart_view::builtin_smart_view_definitions()
            .iter()
            .find(|definition| {
                definition.mark == thinoda_core::smart_view::SmartMarkFamily::Timeline
            })
            .expect("the existing core includes a timeline view");
        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        let id = view
            .insert_board_smart_object(&mut doc, &definition.id)
            .unwrap();
        let object = doc.sheet().canvas.object(id).unwrap();
        let smart = object.smart.as_ref().unwrap();
        let table = doc.sheet().data_tables[&smart.table]
            .as_typed()
            .expect("timeline data is typed");
        assert_eq!(table.rows.len(), 4);
        assert_eq!(
            smart
                .bindings
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "description",
                "end",
                "event_id",
                "lane",
                "link",
                "marker",
                "start",
                "title"
            ]
        );
        assert_eq!(smart.view.definition, definition.id);
    }

    #[test]
    fn accessible_chart_node_exposes_summary_and_hit_details() {
        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        view.insert_board_smart_object(&mut doc, "chart.column")
            .unwrap();
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 620.0))
            .build_ui_state(
                |ui, state: &mut CanvasState| {
                    MapCanvas::show(ui, &mut state.doc, &mut state.view);
                },
                CanvasState { doc, view },
            );
        harness.run_steps(3);
        let chart = harness.get_by_role_and_label(egui::Role::Figure, "Column chart");
        let description = chart.accesskit_node().description().unwrap();
        assert!(description.contains("4 categories"));
        assert!(
            harness
                .query_by_role_and_label(egui::Role::Figure, "Series 1 · A: 6")
                .is_some()
        );
    }

    #[test]
    fn smart_scene_cache_key_tracks_resize_theme_and_locale() {
        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        let id = view
            .insert_board_smart_object(&mut doc, "chart.column")
            .unwrap();
        let object = doc.sheet().canvas.object(id).unwrap().clone();
        let palette = Theme::for_settings(&doc.sheet().theme).palette;
        let base = render_key(doc.sheet(), &object, &palette, "en", None);
        let mut resized = object.clone();
        resized.rect.size.x *= 1.5;
        assert_ne!(
            base,
            render_key(doc.sheet(), &resized, &palette, "en", None)
        );
        assert_ne!(base, render_key(doc.sheet(), &object, &palette, "de", None));
        let mut other_palette = palette.clone();
        other_palette[0] = Color::rgb(10, 20, 30);
        assert_ne!(
            base,
            render_key(doc.sheet(), &object, &other_palette, "en", None)
        );
        assert_ne!(
            base,
            render_key(
                doc.sheet(),
                &object,
                &palette,
                "en",
                Some(SmartViewAsOf {
                    local: thinoda_core::data_table::DateTimeValue::floating(
                        thinoda_core::schedule::LocalDate::new(2025, 1, 2).unwrap(),
                        12,
                        30,
                        0,
                    ),
                    utc_seconds: i64::from(
                        thinoda_core::schedule::LocalDate::new(2025, 1, 2)
                            .unwrap()
                            .ordinal(),
                    ) * 86_400
                        + 45_000,
                })
            )
        );
    }
}
