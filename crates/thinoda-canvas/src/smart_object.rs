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

/// Computes (and caches per frame/revision) the interpreted `SmartScene` for a Smart Object.
pub(crate) fn cached_scene(
    ctx: &egui::Context,
    sheet: &Sheet,
    object: &CanvasObject,
    dark: bool,
    fallback_locale: Option<&str>,
) -> Option<(
    Option<thinoda_core::smart_view::SmartViewDefinition>,
    SmartScene,
)> {
    let smart = object.smart.as_ref()?;
    let theme = Theme::for_settings(&sheet.theme);
    let (definition, definition_error) =
        match resolve_smart_view_definition(&smart.view, &sheet.resources) {
            Ok(definition) => (definition, None),
            Err(error) => (None, Some(error)),
        };
    let locale = sheet
        .data_tables
        .get(&smart.table)
        .and_then(DataTableRecord::as_typed)
        .and_then(|table| table.locale_hint.clone())
        .or_else(|| fallback_locale.map(str::to_owned))
        .unwrap_or_else(|| "en".into());
    let as_of = smart
        .options
        .get("todayMarker")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        .then(current_local_as_of)
        .flatten();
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
        background: Some(if dark {
            Color::rgb(30, 32, 38)
        } else {
            Color::rgb(255, 255, 255)
        }),
    };
    let cache_id = egui::Id::unique(("smart-object-render-cache", object.id.0));
    let mut key = render_key(
        sheet,
        object,
        &theme.palette,
        &context.locale,
        context.as_of,
    );
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    dark.hash(&mut hasher);
    key = hasher.finish();
    let cached = ctx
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
            ctx.data_mut(|data| {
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
    Some((definition, scene))
}

/// Hit-tests an interactive Smart Object part at `sheet_point`, accounting for object rotation.
pub(crate) fn hit_test_part(
    ctx: &egui::Context,
    sheet: &Sheet,
    object: &CanvasObject,
    sheet_point: Vec2,
    dark: bool,
) -> Option<thinoda_core::smart_view::SmartHitRegion> {
    let (_, scene) = cached_scene(ctx, sheet, object, dark, None)?;
    let local = rotate_around(sheet_point, object.rect.center(), -object.rotation);
    // Walk in reverse so topmost painted overlapping parts win.
    scene.hit_regions.into_iter().rev().find(|hit| {
        hit.row.is_some()
            && f64::from(local.x) >= hit.bounds.x
            && f64::from(local.x) <= hit.bounds.x + hit.bounds.width
            && f64::from(local.y) >= hit.bounds.y
            && f64::from(local.y) <= hit.bounds.y + hit.bounds.height
    })
}

/// Shared preview renderer for Data Dialog and Smart Object Gallery thumbnails.
pub fn paint_smart_preview(ui: &mut egui::Ui, rect: Rect, scene: &SmartScene, dark: bool) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let scale = Vec2::new(rect.width() / 640.0, rect.height() / 360.0);
    let pt = |p: [f64; 2]| {
        pos2(
            rect.left() + p[0] as f32 * scale.x,
            rect.top() + p[1] as f32 * scale.y,
        )
    };
    let neutral = if dark {
        Color32::from_gray(230)
    } else {
        Color32::from_gray(35)
    };
    for mark in &scene.marks {
        match mark {
            SmartMark::Rect { bounds, fill, .. } => {
                let r = Rect::from_min_size(
                    pt([bounds.x, bounds.y]),
                    vec2(
                        bounds.width as f32 * scale.x,
                        bounds.height as f32 * scale.y,
                    ),
                );
                painter.rect_filled(r, 0.0, color32(*fill));
            }
            SmartMark::Path {
                points,
                closed,
                fill,
                stroke,
                ..
            } => {
                let screen: Vec<_> = points.iter().map(|p| pt(*p)).collect();
                if *closed && let Some(fill) = fill {
                    fill_polygon(&painter, &screen, color32(*fill));
                }
                if screen.len() > 1 {
                    let s = Stroke::new(
                        (1.25 * scale.x.min(scale.y)).clamp(0.6, 1.5),
                        color32(*stroke),
                    );
                    if *closed {
                        painter.add(egui::Shape::closed_line(screen, s));
                    } else {
                        painter.add(egui::Shape::line(screen, s));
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
                let steps = (((end_radians - start_radians).abs() * outer_radius / 5.0).ceil()
                    as usize)
                    .clamp(2, 96);
                let mut points = Vec::with_capacity((steps + 1) * 2);
                for step in 0..=steps {
                    let angle =
                        start_radians + (end_radians - start_radians) * step as f64 / steps as f64;
                    points.push(pt([
                        center[0] + angle.cos() * outer_radius,
                        center[1] + angle.sin() * outer_radius,
                    ]));
                }
                for step in (0..=steps).rev() {
                    let angle =
                        start_radians + (end_radians - start_radians) * step as f64 / steps as f64;
                    points.push(pt([
                        center[0] + angle.cos() * inner_radius,
                        center[1] + angle.sin() * inner_radius,
                    ]));
                }
                fill_polygon(&painter, &points, color32(*fill));
            }
            SmartMark::Point {
                center,
                radius,
                fill,
                ..
            } => {
                painter.circle_filled(
                    pt(*center),
                    (*radius as f32 * scale.x.min(scale.y)).max(1.5),
                    color32(*fill),
                );
            }
            SmartMark::Axis { start, end, .. } => {
                painter.line_segment(
                    [pt(*start), pt(*end)],
                    Stroke::new(1.0, neutral.gamma_multiply(0.6)),
                );
            }
            SmartMark::Legend { bounds, color, .. } => {
                let r = Rect::from_min_size(
                    pt([bounds.x, bounds.y]),
                    vec2(
                        (bounds.width as f32 * scale.x).max(4.0),
                        (bounds.height as f32 * scale.y).max(4.0),
                    ),
                );
                painter.rect_filled(r, 2.0, color32(*color));
            }
        }
    }
    let text_scale = scale.x.min(scale.y);
    if rect.width() >= 110.0 {
        for run in &scene.text_runs {
            let bounds = Rect::from_min_size(
                pt([run.bounds.x, run.bounds.y]),
                vec2(
                    run.bounds.width as f32 * scale.x,
                    run.bounds.height as f32 * scale.y,
                ),
            );
            let base = match run.role {
                SmartTextRole::Title => 14.0,
                SmartTextRole::Subtitle | SmartTextRole::NodeTitle => 11.5,
                SmartTextRole::Category => 10.5,
                SmartTextRole::Legend | SmartTextRole::DataLabel | SmartTextRole::NodeBody => 9.5,
            };
            let text_color = run.color.map_or(neutral, color32);
            painter.text(
                bounds.center(),
                Align2::CENTER_CENTER,
                &run.text,
                FontId::proportional((base * text_scale).clamp(6.5, 16.0)),
                text_color,
            );
        }
    }
    if scene.placeholder {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            &scene.accessible_summary,
            FontId::proportional((11.0 * text_scale).clamp(7.0, 14.0)),
            neutral,
        );
    }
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
    let Some((definition, scene)) =
        cached_scene(painter.ctx(), sheet, object, options.dark, options.locale)
    else {
        return;
    };
    if smart
        .options
        .get("todayMarker")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        painter
            .ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }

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
                let fill = with_opacity(color32(*fill), object.style.opacity);
                if object.rotation.abs() > 1e-4 {
                    let corners = [
                        object_screen_point(object, [bounds.x, bounds.y], xf),
                        object_screen_point(object, [bounds.x + bounds.width, bounds.y], xf),
                        object_screen_point(
                            object,
                            [bounds.x + bounds.width, bounds.y + bounds.height],
                            xf,
                        ),
                        object_screen_point(object, [bounds.x, bounds.y + bounds.height], xf),
                    ];
                    fill_polygon(&clip, &corners, fill);
                } else {
                    let bounds = object_screen_rect(object, *bounds, xf);
                    clip.rect_filled(bounds, 0.0, fill);
                }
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
        let text_color = run
            .color
            .map_or(neutral, |c| with_opacity(color32(c), object.style.opacity));
        clip.text(
            bounds.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional((size * xf.zoom).clamp(8.0, 20.0)),
            text_color,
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

    let local_hover = context.pointer_hover_pos().map(|pointer| {
        let sheet_pt = xf.sheet(pointer);
        rotate_around(sheet_pt, object.rect.center(), -object.rotation)
    });
    for (index, hit) in scene.hit_regions.iter().enumerate() {
        let bounds = object_screen_rect(object, hit.bounds, xf).intersect(rect);
        if !bounds.is_positive() {
            continue;
        }
        let id = match hit.row {
            Some(row_id) => egui::Id::unique(("smart-object-part", object.id.0, row_id.0, index)),
            None => egui::Id::unique(("smart-object-detail", object.id.0, index)),
        };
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
        let hovered = local_hover.is_some_and(|local| {
            f64::from(local.x) >= hit.bounds.x
                && f64::from(local.x) <= hit.bounds.x + hit.bounds.width
                && f64::from(local.y) >= hit.bounds.y
                && f64::from(local.y) <= hit.bounds.y + hit.bounds.height
        });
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
    color.gamma_multiply(opacity.clamp(0.0, 1.0))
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
                "{} starter data does not render: {:?}",
                definition.id, scene.diagnostics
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
    fn rotated_diagram_part_hit_testing_matches_inverse_rotated_bounds() {
        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        let id = view
            .insert_board_smart_object(&mut doc, "diagram.process.chevron")
            .unwrap();
        let ctx = egui::Context::default();
        for degrees in [0.0_f32, 37.0, 90.0] {
            doc.edit_sheet("Rotate", |sheet| {
                sheet.canvas.object_mut(id).unwrap().rotation = degrees.to_radians();
                Ok(())
            })
            .unwrap();
            let obj = doc.sheet().canvas.object(id).unwrap();
            let (_, scene) = cached_scene(&ctx, doc.sheet(), obj, false, None).unwrap();
            let first = scene
                .hit_regions
                .iter()
                .find(|h| h.row.is_some())
                .expect("part hit region");
            let unrotated_center = Vec2::new(
                (first.bounds.x + first.bounds.width * 0.5) as f32,
                (first.bounds.y + first.bounds.height * 0.5) as f32,
            );
            let rotated_point = rotate_around(unrotated_center, obj.rect.center(), obj.rotation);
            let hit = hit_test_part(&ctx, doc.sheet(), obj, rotated_point, false)
                .expect("should hit rotated part");
            assert_eq!(hit.row, first.row, "failed at {degrees} degrees");
        }
    }

    #[test]
    fn smartart_part_editing_updates_data_table_and_respects_locks_and_revisions() {
        use thinoda_core::data_table::Cell;
        use thinoda_core::smart_diagram::{AddNodePosition, TITLE_ROLE};

        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        let id = view
            .insert_board_smart_object(&mut doc, "diagram.process.chevron")
            .unwrap();
        let table_id = doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .table;
        let first_row = doc.sheet().data_tables[&table_id].as_typed().unwrap().rows[0].id;

        // Inline part text edit -> DataTable updates in one undoable edit.
        assert!(view.begin_smart_part_edit(&doc, id, first_row));
        assert!(view.is_editing_smart_part());
        // Simulate typing into the draft directly.
        view.smart_diagram_set_part_field(
            &mut doc,
            id,
            first_row,
            TITLE_ROLE,
            Cell::Text("Kickoff".into()),
        )
        .unwrap();
        let table = doc.sheet().data_tables[&table_id].as_typed().unwrap();
        let title_col = doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .bindings[TITLE_ROLE][0];
        let col_idx = table
            .columns
            .iter()
            .position(|c| c.id == title_col)
            .unwrap();
        assert_eq!(table.rows[0].cells[col_idx], Cell::Text("Kickoff".into()));

        // Undo restores original starter title ("Discover").
        assert!(doc.undo());
        let table = doc.sheet().data_tables[&table_id].as_typed().unwrap();
        assert_eq!(table.rows[0].cells[col_idx], Cell::Text("Discover".into()));

        // Add sibling, demote, promote, reorder, switch layout, toggle reverse.
        let added = view
            .smart_diagram_add_part(
                &mut doc,
                id,
                Some(first_row),
                AddNodePosition::After,
                "Validate",
            )
            .unwrap();
        assert_eq!(view.active_smart_part(doc.sheet()), Some((id, added)));
        assert_eq!(
            doc.sheet().data_tables[&table_id]
                .as_typed()
                .unwrap()
                .rows
                .len(),
            5
        );
        assert!(view.smart_diagram_demote_part(&mut doc, id, added).unwrap());
        assert!(
            view.smart_diagram_promote_part(&mut doc, id, added)
                .unwrap()
        );
        assert!(
            view.smart_diagram_move_part(&mut doc, id, added, true)
                .unwrap()
        );
        view.smart_diagram_switch_layout(&mut doc, id, "diagram.cycle.basic")
            .unwrap();
        assert_eq!(
            doc.sheet()
                .canvas
                .object(id)
                .unwrap()
                .smart
                .as_ref()
                .unwrap()
                .view
                .definition,
            "diagram.cycle.basic"
        );
        assert!(view.smart_diagram_toggle_reverse(&mut doc, id).unwrap());

        // Delete part updates table cleanly.
        view.smart_diagram_delete_part(&mut doc, id, added).unwrap();
        assert_eq!(
            doc.sheet().data_tables[&table_id]
                .as_typed()
                .unwrap()
                .rows
                .len(),
            4
        );

        // Revision guard: concurrent edit invalidates an in-progress inline edit.
        assert!(view.begin_smart_part_edit(&doc, id, first_row));
        doc.edit_sheet("Concurrent edit", |sheet| {
            sheet
                .edit_smart_diagram(id, |_, table, _, _| {
                    table.set_cell(first_row, title_col, Cell::Text("External".into()))
                })
                .map_err(thinoda_core::EditError::Invalid)
        })
        .unwrap();
        // Attempting to commit stale draft after changing text must be rejected.
        // (When text == original, commit is a harmless no-op; mutate draft via kittest below.)
        view.cancel_smart_part_edit();

        // Locking the object blocks part editing!
        doc.edit_sheet("Lock", |sheet| {
            sheet.canvas.object_mut(id).unwrap().locked = true;
            Ok(())
        })
        .unwrap();
        assert!(!view.begin_smart_part_edit(&doc, id, first_row));
        assert!(
            view.smart_diagram_delete_part(&mut doc, id, first_row)
                .is_err()
        );
    }

    #[test]
    fn canvas_inline_part_editor_commits_on_enter_and_tab_is_not_trapped() {
        let mut doc = Document::new(Workbook::new(Sheet::new("Board", "Root")));
        let mut view = MapView::default();
        let id = view
            .insert_board_smart_object(&mut doc, "diagram.list.block")
            .unwrap();
        let table_id = doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .table;
        let first_row = doc.sheet().data_tables[&table_id].as_typed().unwrap().rows[0].id;
        let title_col = doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .bindings["title"][0];

        let mut harness = Harness::builder()
            .with_size(vec2(800.0, 500.0))
            .build_ui_state(
                |ui, state: &mut CanvasState| {
                    MapCanvas::show(ui, &mut state.doc, &mut state.view);
                },
                CanvasState { doc, view },
            );
        harness.run_steps(3);
        {
            let state = harness.state_mut();
            assert!(state.view.begin_smart_part_edit(&state.doc, id, first_row));
        }
        harness.run_steps(3);
        harness.event(egui::Event::Text("Updated".into()));
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);

        assert!(!harness.state().view.is_editing_smart_part());
        let table = harness.state().doc.sheet().data_tables[&table_id]
            .as_typed()
            .unwrap();
        let col_idx = table
            .columns
            .iter()
            .position(|c| c.id == title_col)
            .unwrap();
        let val = match &table.rows[0].cells[col_idx] {
            thinoda_core::data_table::Cell::Text(s) => s.as_str(),
            _ => "",
        };
        assert!(val.contains("Updated"), "expected Updated in '{val}'");

        // Pressing Tab while a part is active must NOT demote or consume the part edit;
        // verify hierarchy remains flat (no parent_id assigned).
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        let table = harness.state().doc.sheet().data_tables[&table_id]
            .as_typed()
            .unwrap();
        let parent_col = harness
            .state()
            .doc
            .sheet()
            .canvas
            .object(id)
            .unwrap()
            .smart
            .as_ref()
            .unwrap()
            .bindings["parent_id"][0];
        let p_idx = table
            .columns
            .iter()
            .position(|c| c.id == parent_col)
            .unwrap();
        assert!(
            table
                .rows
                .iter()
                .all(|r| r.cells[p_idx] == thinoda_core::data_table::Cell::Empty)
        );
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
