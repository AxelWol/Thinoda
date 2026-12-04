//! Generic, bounded SmartArt diagram layout engine.
//!
//! Compiles a validated [`DiagramSpec`] + [`DiagramTree`] into renderer-neutral
//! [`SmartMark`], [`SmartTextRun`], and [`SmartHitRegion`] primitives while
//! honoring [`InterpreterBudget`], layout capacity overflow, contrast text
//! colors, and reverse direction.

use std::f64::consts::PI;

use crate::data_table::DataTable;
use crate::geometry::Color;
use crate::smart_diagram::{
    DiagramAccent, DiagramAlgorithm, DiagramBinding, DiagramChildStyle, DiagramColorMode,
    DiagramConnector, DiagramDiagnosticKind, DiagramDirection, DiagramNode, DiagramNodeKind,
    DiagramNodeShape, DiagramProgression, DiagramSpec, DiagramTree, MAX_DIAGRAM_NODES,
    build_diagram_tree,
};
use crate::smart_object::{SeriesOrientation, SmartObjectRef};
use crate::smart_view::{
    BuildFailure, OutputBuilder, SceneRect, SeriesKey, SmartHitRegion, SmartMark, SmartTextRole,
    SmartViewContext, SmartViewDefinition, SmartViewDiagnosticCode, contrast_text_color,
};

pub(crate) fn build_diagram_scene(
    table: &DataTable,
    object: &SmartObjectRef,
    definition: &SmartViewDefinition,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if object.series_orientation != SeriesOrientation::Columns {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::UnsupportedMark,
        ));
    }
    let Some(spec) = &definition.diagram else {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::InvalidDefinition,
        ));
    };
    if table.rows.len() > MAX_DIAGRAM_NODES {
        return Err(BuildFailure::diagnostic(
            SmartViewDiagnosticCode::LimitExceeded,
        ));
    }
    let binding = DiagramBinding::from_smart_object(object)
        .map_err(|_| BuildFailure::diagnostic(SmartViewDiagnosticCode::UnboundRole))?;
    binding.validate(table).map_err(|error| {
        if error.contains("missing column") {
            BuildFailure::diagnostic(SmartViewDiagnosticCode::MissingColumn)
        } else {
            BuildFailure::diagnostic(SmartViewDiagnosticCode::UnboundRole)
        }
    })?;

    output.skip_label_collision_check = true;
    emit_diagram_header(object, context, output)?;

    let tree = build_diagram_tree(table, &binding);
    for diag in &tree.diagnostics {
        let code = match diag.kind {
            DiagramDiagnosticKind::EmptyNodeId => SmartViewDiagnosticCode::EmptyNodeId,
            DiagramDiagnosticKind::DuplicateNodeId => SmartViewDiagnosticCode::DuplicateNodeId,
            DiagramDiagnosticKind::MissingParent => SmartViewDiagnosticCode::MissingParent,
            DiagramDiagnosticKind::CycleInHierarchy => SmartViewDiagnosticCode::CycleInHierarchy,
            DiagramDiagnosticKind::MaxDepthExceeded => SmartViewDiagnosticCode::MaxDepthExceeded,
            DiagramDiagnosticKind::MissingTitle => SmartViewDiagnosticCode::MissingTitle,
            DiagramDiagnosticKind::InvalidNodeType => SmartViewDiagnosticCode::InvalidNodeType,
            DiagramDiagnosticKind::InvalidColor => SmartViewDiagnosticCode::InvalidColor,
            DiagramDiagnosticKind::InvalidCell => SmartViewDiagnosticCode::InvalidCell,
        };
        output.diagnostics.add(code, diag.row, diag.column);
    }

    let area = diagram_content_bounds(object, context.rect);
    if tree.roots.is_empty() {
        output.text_colored(
            "Empty diagram — add an item",
            area,
            SmartTextRole::Subtitle,
            None,
        )?;
        output.accessible_details = Some("0 items".into());
        return Ok(());
    }

    let reverse = object
        .options
        .get("reverse")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let color_mode = object
        .options
        .get("colorMode")
        .and_then(serde_json::Value::as_str)
        .and_then(DiagramColorMode::from_option)
        .unwrap_or(spec.color_mode);

    let visible_roots = match spec.max_visible_roots {
        Some(cap) if tree.roots.len() > cap => &tree.roots[..cap],
        _ => tree.roots.as_slice(),
    };

    let mut ctx = LayoutEnv {
        spec,
        tree: &tree,
        binding: &binding,
        view_ctx: context,
        reverse,
        color_mode,
        branch_of: compute_branch_indices(&tree),
        rendered_rows: std::collections::HashSet::new(),
    };

    match spec.algorithm {
        DiagramAlgorithm::Grid => layout_grid(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Flow => layout_flow(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Cycle => layout_cycle(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Tree => layout_tree(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Radial => layout_radial(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Venn => layout_venn(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Target => layout_target(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Matrix => layout_matrix(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Pyramid => layout_pyramid(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Funnel => layout_funnel(&mut ctx, visible_roots, area, output)?,
        DiagramAlgorithm::Balance => layout_balance(&mut ctx, visible_roots, area, output)?,
    }

    // Count EVERY node not emitted into the diagram (hidden roots, descendants,
    // children in 1-level layouts, >6 children in panels, assistant subtrees).
    let hidden_nodes: Vec<&DiagramNode> = tree
        .nodes
        .iter()
        .filter(|node| !ctx.rendered_rows.contains(&node.row_id))
        .collect();
    let hidden_total = hidden_nodes.len();
    if hidden_total > 0 {
        let hidden_titles: Vec<String> = hidden_nodes
            .iter()
            .take(16)
            .map(|n| n.title.clone())
            .collect();
        output.diagnostics.add(
            SmartViewDiagnosticCode::NodesExceedLayoutCapacity,
            Some(hidden_nodes[0].row_id),
            None,
        );
        let badge_rect = SceneRect {
            x: (area.x + area.width - 48.0).max(area.x),
            y: (area.y + area.height - 22.0).max(area.y),
            width: 44.0,
            height: 20.0,
        };
        let badge_fill = Color::rgb(71, 85, 105);
        emit_shape(
            DiagramNodeShape::Pill,
            badge_rect,
            badge_fill,
            darken(badge_fill, 0.2),
            false,
            SeriesKey::Row(hidden_nodes[0].row_id),
            None,
            output,
        )?;
        output.text_colored(
            &format!("+{hidden_total}"),
            badge_rect,
            SmartTextRole::DataLabel,
            Some(contrast_text_color(badge_fill, context.background)),
        )?;
        output.hit(SmartHitRegion {
            bounds: badge_rect,
            row: None,
            column: None,
            series: None,
            tooltip: format!(
                "{hidden_total} more items not shown in this layout: {}",
                hidden_titles.join("; ")
            ),
            link: None,
            edit_bounds: None,
        })?;
    }

    let summary_items = tree
        .nodes
        .iter()
        .take(32)
        .map(|node| node.title.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let mut details = format!("items: {summary_items}");
    if hidden_total > 0 {
        details.push_str(&format!(" (+{hidden_total} hidden by layout capacity)"));
    }
    output.accessible_details = Some(details);
    Ok(())
}

struct LayoutEnv<'a> {
    spec: &'a DiagramSpec,
    tree: &'a DiagramTree,
    binding: &'a DiagramBinding,
    view_ctx: &'a SmartViewContext,
    reverse: bool,
    color_mode: DiagramColorMode,
    branch_of: Vec<usize>,
    rendered_rows: std::collections::HashSet<crate::data_table::RowId>,
}

impl<'a> LayoutEnv<'a> {
    fn palette_color(&self, index: usize) -> Color {
        if self.view_ctx.palette.is_empty() {
            Color::rgb(66, 133, 244)
        } else {
            self.view_ctx.palette[index % self.view_ctx.palette.len()]
        }
    }

    fn node_color(&self, node_idx: usize, slot: usize) -> Color {
        let node = &self.tree.nodes[node_idx];
        if let Some(explicit) = node.color {
            return explicit;
        }
        match self.color_mode {
            DiagramColorMode::ByNode => self.palette_color(slot),
            DiagramColorMode::ByLevel => self.palette_color(node.depth),
            DiagramColorMode::ByBranch => {
                let base = self.palette_color(self.branch_of[node_idx]);
                if node.depth == 0 {
                    base
                } else {
                    lighten(base, (node.depth as f64 * 0.14).min(0.42))
                }
            }
            DiagramColorMode::Monochrome => {
                let base = self.palette_color(0);
                let step = ((slot % 5) as f64) * 0.08;
                lighten(base, step)
            }
        }
    }

    fn neutral_surface(&self) -> Color {
        let bg = self
            .view_ctx
            .background
            .unwrap_or(Color::rgb(255, 255, 255));
        if is_dark(bg) {
            Color::rgb(44, 49, 60)
        } else {
            Color::rgb(244, 246, 250)
        }
    }

    fn connector_color(&self) -> Color {
        let bg = self
            .view_ctx
            .background
            .unwrap_or(Color::rgb(255, 255, 255));
        if is_dark(bg) {
            Color::rgb(156, 168, 188)
        } else {
            Color::rgb(96, 108, 128)
        }
    }

    fn emit_node_hit(
        &mut self,
        node: &DiagramNode,
        bounds: SceneRect,
        edit_bounds: SceneRect,
        output: &mut OutputBuilder<'_>,
    ) -> Result<(), BuildFailure> {
        self.rendered_rows.insert(node.row_id);
        let tooltip = if node.description.is_empty() {
            node.title.clone()
        } else {
            format!("{} — {}", node.title, node.description)
        };
        output.hit(SmartHitRegion {
            bounds,
            row: Some(node.row_id),
            column: Some(self.binding.title),
            series: Some(SeriesKey::Row(node.row_id)),
            tooltip,
            link: node.link.clone(),
            edit_bounds: Some(edit_bounds),
        })
    }
}

fn compute_branch_indices(tree: &DiagramTree) -> Vec<usize> {
    let mut branch = vec![0usize; tree.nodes.len()];
    for (root_slot, &root) in tree.roots.iter().enumerate() {
        let mut stack = vec![root];
        while let Some(idx) = stack.pop() {
            branch[idx] = root_slot;
            for &child in &tree.nodes[idx].children {
                stack.push(child);
            }
        }
    }
    branch
}

fn emit_diagram_header(
    object: &SmartObjectRef,
    context: &SmartViewContext,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let show_title = object.elements.get("title").copied().unwrap_or(false);
    if show_title
        && let Some(title) = object
            .options
            .get("titleText")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.trim().is_empty())
    {
        output.text_colored(
            title,
            SceneRect {
                x: context.rect.x + 8.0,
                y: context.rect.y + 4.0,
                width: (context.rect.width - 16.0).max(16.0),
                height: 22.0,
            },
            SmartTextRole::Title,
            None,
        )?;
    }
    let show_subtitle = object.elements.get("subtitle").copied().unwrap_or(false);
    if show_subtitle
        && let Some(subtitle) = object
            .options
            .get("subtitleText")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.trim().is_empty())
    {
        output.text_colored(
            subtitle,
            SceneRect {
                x: context.rect.x + 8.0,
                y: context.rect.y + 26.0,
                width: (context.rect.width - 16.0).max(16.0),
                height: 18.0,
            },
            SmartTextRole::Subtitle,
            None,
        )?;
    }
    Ok(())
}

fn diagram_content_bounds(object: &SmartObjectRef, rect: SceneRect) -> SceneRect {
    let has_title = object.elements.get("title").copied().unwrap_or(false)
        && object
            .options
            .get("titleText")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
    let has_subtitle = object.elements.get("subtitle").copied().unwrap_or(false)
        && object
            .options
            .get("subtitleText")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
    let top_pad = match (has_title, has_subtitle) {
        (true, true) => 48.0,
        (true, false) | (false, true) => 30.0,
        (false, false) => 10.0,
    };
    let pad = 10.0;
    SceneRect {
        x: rect.x + pad,
        y: rect.y + top_pad,
        width: (rect.width - pad * 2.0).max(20.0),
        height: (rect.height - top_pad - pad).max(20.0),
    }
}

// ============================================================================
// 1. GRID (Lists, Picture Cards, Meet the Team, Text Cards)
// ============================================================================

fn layout_grid(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let count = roots.len();
    let cols = match env.spec.direction {
        DiagramDirection::Vertical => 1,
        DiagramDirection::Horizontal => env.spec.columns.unwrap_or(count).min(count).max(1),
        _ => env
            .spec
            .columns
            .unwrap_or_else(|| {
                if count <= 3 {
                    count
                } else {
                    count.div_ceil(2).min(4)
                }
            })
            .max(1),
    };
    let rows = count.div_ceil(cols).max(1);
    let gap = 10.0;
    let stagger_x = if env.spec.alternating && rows > 1 && cols > 1 {
        0.25
    } else {
        0.0
    };
    let total_w_units = cols as f64 + stagger_x;
    let cell_w = ((area.width - gap * (cols.saturating_sub(1) as f64)) / total_w_units).max(16.0);
    let cell_h = ((area.height - gap * (rows.saturating_sub(1) as f64)) / rows as f64).max(18.0);

    for (slot, &node_idx) in roots.iter().enumerate() {
        output.evaluate()?;
        let r = slot / cols;
        let mut c = slot % cols;
        if env.reverse {
            c = cols.saturating_sub(1).saturating_sub(c);
        }
        let x_off = if env.spec.alternating && r % 2 == 1 {
            cell_w * stagger_x
        } else {
            0.0
        };
        let rect = SceneRect {
            x: area.x + x_off + c as f64 * (cell_w + gap),
            y: area.y + r as f64 * (cell_h + gap),
            width: cell_w,
            height: cell_h,
        };
        emit_rich_card(env, node_idx, slot, rect, output)?;
    }
    Ok(())
}

/// Renders a diagram card/block supporting accent styles, avatars, image slots,
/// and optional level-2 child panels or bullet rows.
fn emit_rich_card(
    env: &mut LayoutEnv<'_>,
    node_idx: usize,
    slot: usize,
    rect: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let node = &env.tree.nodes[node_idx];
    let accent_color = env.node_color(node_idx, slot);
    let series = SeriesKey::Row(node.row_id);

    // Handle grouped / stacked panel with children below header.
    let children = &node.children;
    if !children.is_empty()
        && matches!(
            env.spec.child_style,
            DiagramChildStyle::BelowPanel
                | DiagramChildStyle::StackedPanel
                | DiagramChildStyle::Bullets
        )
    {
        let header_h = (rect.height * 0.34).clamp(22.0, 44.0);
        let header_rect = SceneRect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: header_h,
        };
        let panel_rect = SceneRect {
            x: rect.x,
            y: rect.y + header_h + 4.0,
            width: rect.width,
            height: (rect.height - header_h - 4.0).max(14.0),
        };
        emit_shape(
            env.spec.node_shape,
            header_rect,
            accent_color,
            darken(accent_color, 0.2),
            env.reverse,
            series,
            Some(node.row_id),
            output,
        )?;
        let header_text_color = contrast_text_color(accent_color, env.view_ctx.background);
        output.text_colored(
            &node.title,
            inset(header_rect, 4.0),
            SmartTextRole::NodeTitle,
            Some(header_text_color),
        )?;
        env.emit_node_hit(node, header_rect, inset(header_rect, 4.0), output)?;

        // Draw child panel container.
        let surface = env.neutral_surface();
        emit_shape(
            DiagramNodeShape::RoundedRect,
            panel_rect,
            surface,
            accent_color,
            false,
            series,
            None,
            output,
        )?;
        let max_children = children.len().min(6);
        let child_gap = 3.0;
        let inner = inset(panel_rect, 5.0);
        let child_h = ((inner.height - child_gap * (max_children.saturating_sub(1) as f64))
            / max_children as f64)
            .max(12.0);
        let child_text_color = contrast_text_color(surface, env.view_ctx.background);
        for (ci, &child_idx) in children.iter().take(max_children).enumerate() {
            output.evaluate()?;
            let child = &env.tree.nodes[child_idx];
            let child_rect = SceneRect {
                x: inner.x,
                y: inner.y + ci as f64 * (child_h + child_gap),
                width: inner.width,
                height: child_h,
            };
            let label = if env.spec.child_style == DiagramChildStyle::Bullets {
                format!("• {}", child.title)
            } else {
                child.title.clone()
            };
            output.text_colored(
                &label,
                child_rect,
                SmartTextRole::NodeBody,
                Some(child_text_color),
            )?;
            env.emit_node_hit(child, child_rect, child_rect, output)?;
        }
        return Ok(());
    }

    // Standard single-item or accented/card/avatar/picture layout.
    match env.spec.accent {
        DiagramAccent::LeftBar | DiagramAccent::QuoteBar => {
            let surface = env.neutral_surface();
            emit_shape(
                DiagramNodeShape::RoundedRect,
                rect,
                surface,
                darken(surface, 0.14),
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let bar_w = if env.spec.accent == DiagramAccent::QuoteBar {
                6.0
            } else {
                5.0
            };
            let bar_x = if env.reverse {
                rect.x + rect.width - bar_w
            } else {
                rect.x
            };
            output.mark(SmartMark::Rect {
                bounds: SceneRect {
                    x: bar_x,
                    y: rect.y + 3.0,
                    width: bar_w,
                    height: (rect.height - 6.0).max(4.0),
                },
                fill: accent_color,
                series,
                row: Some(node.row_id),
                value: slot as f64,
            })?;
            let content = SceneRect {
                x: if env.reverse {
                    rect.x + 6.0
                } else {
                    rect.x + bar_w + 8.0
                },
                y: rect.y + 4.0,
                width: (rect.width - bar_w - 14.0).max(12.0),
                height: (rect.height - 8.0).max(12.0),
            };
            let text_color = contrast_text_color(surface, env.view_ctx.background);
            let heading = if env.spec.numbering {
                let num = if node.badge.is_empty() {
                    format!("{:02}", slot + 1)
                } else {
                    node.badge.clone()
                };
                format!("{num}  {}", node.title)
            } else if env.spec.accent == DiagramAccent::QuoteBar {
                format!("“ {}", node.title)
            } else {
                node.title.clone()
            };
            let title_bounds =
                emit_title_and_body(&heading, &node.description, content, text_color, output)?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
        DiagramAccent::TopBar | DiagramAccent::ShortLine => {
            let surface = env.neutral_surface();
            emit_shape(
                DiagramNodeShape::RoundedRect,
                rect,
                surface,
                darken(surface, 0.14),
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let bar_w = if env.spec.accent == DiagramAccent::ShortLine {
                (rect.width * 0.35).clamp(18.0, 52.0)
            } else {
                rect.width
            };
            let bar_x = if env.spec.accent == DiagramAccent::ShortLine {
                rect.x + 8.0
            } else {
                rect.x
            };
            output.mark(SmartMark::Rect {
                bounds: SceneRect {
                    x: bar_x,
                    y: rect.y
                        + if env.spec.accent == DiagramAccent::ShortLine {
                            6.0
                        } else {
                            0.0
                        },
                    width: bar_w,
                    height: 4.0,
                },
                fill: accent_color,
                series,
                row: Some(node.row_id),
                value: slot as f64,
            })?;
            let content = SceneRect {
                x: rect.x + 8.0,
                y: rect.y + 14.0,
                width: (rect.width - 16.0).max(12.0),
                height: (rect.height - 18.0).max(12.0),
            };
            let text_color = contrast_text_color(surface, env.view_ctx.background);
            let title_bounds =
                emit_title_and_body(&node.title, &node.description, content, text_color, output)?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
        DiagramAccent::CircleBadge | DiagramAccent::SquareBadge | DiagramAccent::NumberBadge => {
            let surface = env.neutral_surface();
            let badge_size = (rect.height * 0.62)
                .clamp(20.0, 38.0)
                .min(rect.width * 0.32);
            let badge_x = if env.reverse {
                rect.x + rect.width - badge_size - 4.0
            } else {
                rect.x + 4.0
            };
            let badge_rect = SceneRect {
                x: badge_x,
                y: rect.y + (rect.height - badge_size) * 0.5,
                width: badge_size,
                height: badge_size,
            };
            let body_x = if env.reverse {
                rect.x
            } else {
                rect.x + badge_size * 0.55
            };
            let body_rect = SceneRect {
                x: body_x,
                y: rect.y + 3.0,
                width: (rect.width - badge_size * 0.55).max(16.0),
                height: (rect.height - 6.0).max(16.0),
            };
            emit_shape(
                DiagramNodeShape::RoundedRect,
                body_rect,
                surface,
                accent_color,
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let badge_shape = if env.spec.accent == DiagramAccent::SquareBadge {
                DiagramNodeShape::RoundedRect
            } else {
                DiagramNodeShape::Circle
            };
            emit_shape(
                badge_shape,
                badge_rect,
                accent_color,
                darken(accent_color, 0.2),
                false,
                series,
                None,
                output,
            )?;
            let badge_label = if !node.badge.is_empty() {
                node.badge.clone()
            } else {
                format!("{}", slot + 1)
            };
            output.text_colored(
                &badge_label,
                badge_rect,
                SmartTextRole::NodeTitle,
                Some(contrast_text_color(accent_color, env.view_ctx.background)),
            )?;
            let text_area = SceneRect {
                x: if env.reverse {
                    body_rect.x + 6.0
                } else {
                    badge_rect.x + badge_rect.width + 6.0
                },
                y: body_rect.y + 4.0,
                width: (body_rect.width - badge_size * 0.55 - 12.0).max(12.0),
                height: (body_rect.height - 8.0).max(12.0),
            };
            let text_color = contrast_text_color(surface, env.view_ctx.background);
            let title_bounds = emit_title_and_body(
                &node.title,
                &node.description,
                text_area,
                text_color,
                output,
            )?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
        DiagramAccent::AvatarCircle | DiagramAccent::AvatarOval | DiagramAccent::ImageSlot => {
            let surface = env.neutral_surface();
            emit_shape(
                DiagramNodeShape::RoundedRect,
                rect,
                surface,
                darken(surface, 0.14),
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let media_h = (rect.height * 0.48).clamp(22.0, 68.0);
            let media_w = match env.spec.accent {
                DiagramAccent::AvatarCircle => media_h.min(rect.width - 14.0),
                DiagramAccent::AvatarOval => (media_h * 1.25).min(rect.width - 14.0),
                _ => (rect.width - 12.0).max(16.0),
            };
            let media_rect = SceneRect {
                x: rect.x + (rect.width - media_w) * 0.5,
                y: rect.y + 8.0,
                width: media_w,
                height: media_h.min(media_w * 1.1),
            };
            let media_shape = match env.spec.accent {
                DiagramAccent::AvatarCircle => DiagramNodeShape::Circle,
                DiagramAccent::AvatarOval => DiagramNodeShape::Ellipse,
                _ => DiagramNodeShape::RoundedRect,
            };
            emit_shape(
                media_shape,
                media_rect,
                accent_color,
                darken(accent_color, 0.2),
                false,
                series,
                None,
                output,
            )?;
            let avatar_text = if !node.badge.is_empty() {
                node.badge.clone()
            } else {
                initials_of(&node.title)
            };
            output.text_colored(
                &avatar_text,
                media_rect,
                SmartTextRole::NodeTitle,
                Some(contrast_text_color(accent_color, env.view_ctx.background)),
            )?;
            let text_area = SceneRect {
                x: rect.x + 6.0,
                y: media_rect.y + media_rect.height + 4.0,
                width: (rect.width - 12.0).max(12.0),
                height: (rect.y + rect.height - (media_rect.y + media_rect.height + 8.0)).max(14.0),
            };
            let text_color = contrast_text_color(surface, env.view_ctx.background);
            let title_bounds = emit_title_and_body(
                &node.title,
                &node.description,
                text_area,
                text_color,
                output,
            )?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
        DiagramAccent::None => {
            emit_shape(
                env.spec.node_shape,
                rect,
                accent_color,
                darken(accent_color, 0.2),
                env.reverse,
                series,
                Some(node.row_id),
                output,
            )?;
            let text_color = contrast_text_color(accent_color, env.view_ctx.background);
            let inner = inset(rect, 6.0);
            let title_bounds =
                emit_title_and_body(&node.title, &node.description, inner, text_color, output)?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
    }
    Ok(())
}

// ============================================================================
// 2. FLOW (Process, Chevrons, Step-Up, Bending Snake, Sequence Tracks)
// ============================================================================

fn layout_flow(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if env.spec.alternating {
        return layout_sequence_track(env, roots, area, output);
    }
    if env.spec.direction == DiagramDirection::Snake {
        return layout_snake_flow(env, roots, area, output);
    }
    let count = roots.len();
    let vertical = env.spec.direction == DiagramDirection::Vertical;
    let has_connector = env.spec.connector != DiagramConnector::None;
    let gap = if has_connector {
        22.0
    } else if env.spec.node_shape == DiagramNodeShape::Chevron {
        4.0
    } else {
        10.0
    };
    let conn_color = env.connector_color();

    let mut boxes = Vec::with_capacity(count);
    for (i, &node_idx) in roots.iter().enumerate() {
        let visual_i = if env.reverse { count - 1 - i } else { i };
        let frac = if count <= 1 {
            0.0
        } else {
            i as f64 / (count - 1) as f64
        };
        let rect = if vertical {
            let item_h =
                ((area.height - gap * (count.saturating_sub(1) as f64)) / count as f64).max(20.0);
            SceneRect {
                x: area.x,
                y: area.y + visual_i as f64 * (item_h + gap),
                width: area.width,
                height: item_h,
            }
        } else {
            let item_w =
                ((area.width - gap * (count.saturating_sub(1) as f64)) / count as f64).max(24.0);
            let (y, h) = match env.spec.progression {
                DiagramProgression::Flat => (area.y, area.height),
                DiagramProgression::StepUp => {
                    let h = (area.height * 0.42).max(28.0);
                    let travel = (area.height - h).max(0.0);
                    (area.y + travel * (1.0 - frac), h)
                }
                DiagramProgression::StepDown => {
                    let h = (area.height * 0.42).max(28.0);
                    let travel = (area.height - h).max(0.0);
                    (area.y + travel * frac, h)
                }
                DiagramProgression::IncreasingScale => {
                    let h = area.height * (0.45 + 0.55 * frac);
                    (area.y + area.height - h, h)
                }
            };
            SceneRect {
                x: area.x + visual_i as f64 * (item_w + gap),
                y,
                width: item_w,
                height: h,
            }
        };
        boxes.push((node_idx, i, rect));
    }

    // Draw connectors between consecutive logical steps.
    if has_connector {
        for pair in boxes.windows(2) {
            let (_, _, a) = pair[0];
            let (_, _, b) = pair[1];
            let (start, end) = if vertical {
                if env.reverse {
                    (
                        [a.x + a.width * 0.5, a.y - 2.0],
                        [b.x + b.width * 0.5, b.y + b.height + 2.0],
                    )
                } else {
                    (
                        [a.x + a.width * 0.5, a.y + a.height + 2.0],
                        [b.x + b.width * 0.5, b.y - 2.0],
                    )
                }
            } else if env.reverse {
                (
                    [a.x - 2.0, a.y + a.height * 0.5],
                    [b.x + b.width + 2.0, b.y + b.height * 0.5],
                )
            } else {
                (
                    [a.x + a.width + 2.0, a.y + a.height * 0.5],
                    [b.x - 2.0, b.y + b.height * 0.5],
                )
            };
            emit_connector_line(start, end, env.spec.connector, conn_color, output)?;
        }
    }

    for (node_idx, slot, rect) in boxes {
        output.evaluate()?;
        emit_rich_card(env, node_idx, slot, rect, output)?;
    }
    Ok(())
}

fn layout_snake_flow(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let count = roots.len();
    let cols = env.spec.columns.unwrap_or(3).max(2).min(count.max(1));
    let rows = count.div_ceil(cols).max(1);
    let gap_x = 18.0;
    let gap_y = 20.0;
    let cell_w = ((area.width - gap_x * (cols.saturating_sub(1) as f64)) / cols as f64).max(24.0);
    let cell_h = ((area.height - gap_y * (rows.saturating_sub(1) as f64)) / rows as f64).max(22.0);
    let conn_color = env.connector_color();

    let mut boxes = Vec::with_capacity(count);
    for (i, &node_idx) in roots.iter().enumerate() {
        let r = i / cols;
        let raw_c = i % cols;
        let ltr = r.is_multiple_of(2) ^ env.reverse;
        let c = if ltr { raw_c } else { cols - 1 - raw_c };
        let rect = SceneRect {
            x: area.x + c as f64 * (cell_w + gap_x),
            y: area.y + r as f64 * (cell_h + gap_y),
            width: cell_w,
            height: cell_h,
        };
        boxes.push((node_idx, i, rect, r, ltr));
    }

    for pair in boxes.windows(2) {
        let (_, _, a, ra, _) = pair[0];
        let (_, _, b, rb, _) = pair[1];
        let (start, end) = if ra == rb {
            if a.x < b.x {
                (
                    [a.x + a.width + 2.0, a.y + a.height * 0.5],
                    [b.x - 2.0, b.y + b.height * 0.5],
                )
            } else {
                (
                    [a.x - 2.0, a.y + a.height * 0.5],
                    [b.x + b.width + 2.0, b.y + b.height * 0.5],
                )
            }
        } else {
            (
                [a.x + a.width * 0.5, a.y + a.height + 2.0],
                [b.x + b.width * 0.5, b.y - 2.0],
            )
        };
        emit_connector_line(start, end, DiagramConnector::Arrow, conn_color, output)?;
    }

    for (node_idx, slot, rect, _, _) in boxes {
        output.evaluate()?;
        emit_rich_card(env, node_idx, slot, rect, output)?;
    }
    Ok(())
}

fn layout_sequence_track(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let count = roots.len();
    let track_y = area.y + area.height * 0.5;
    let margin = (area.width / (count.max(1) as f64 * 2.0)).clamp(20.0, 56.0);
    let left_x = area.x + margin;
    let right_x = (area.x + area.width - margin).max(left_x + 1.0);
    let conn_color = env.connector_color();
    emit_connector_line(
        [left_x, track_y],
        [right_x, track_y],
        DiagramConnector::Line,
        conn_color,
        output,
    )?;

    let card_w = ((area.width / count.max(1) as f64) - 8.0).clamp(44.0, 160.0);
    let card_h = (area.height * 0.34).clamp(28.0, 74.0);
    let dot_r = if env.spec.numbering { 13.0 } else { 9.0 };

    for (i, &node_idx) in roots.iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let visual_i = if env.reverse { count - 1 - i } else { i };
        let t = if count <= 1 {
            0.5
        } else {
            visual_i as f64 / (count - 1) as f64
        };
        let cx = left_x + (right_x - left_x) * t;
        let above = i % 2 == 0;
        let fill = env.node_color(node_idx, i);
        let series = SeriesKey::Row(node.row_id);

        let card_y = if above {
            (track_y - dot_r - 12.0 - card_h).max(area.y)
        } else {
            (track_y + dot_r + 12.0).min(area.y + area.height - card_h)
        };
        let card_rect = SceneRect {
            x: (cx - card_w * 0.5).clamp(area.x, (area.x + area.width - card_w).max(area.x)),
            y: card_y,
            width: card_w,
            height: card_h,
        };
        let stem_end_y = if above {
            card_rect.y + card_rect.height
        } else {
            card_rect.y
        };
        emit_connector_line(
            [cx, track_y + if above { -dot_r } else { dot_r }],
            [cx, stem_end_y],
            DiagramConnector::Line,
            fill,
            output,
        )?;
        let surface = env.neutral_surface();
        emit_shape(
            DiagramNodeShape::RoundedRect,
            card_rect,
            surface,
            fill,
            false,
            series,
            Some(node.row_id),
            output,
        )?;
        let text_color = contrast_text_color(surface, env.view_ctx.background);
        let title_bounds = emit_title_and_body(
            &node.title,
            &node.description,
            inset(card_rect, 4.0),
            text_color,
            output,
        )?;

        // Milestone dot on the spine.
        output.mark(SmartMark::Point {
            center: [cx, track_y],
            radius: dot_r,
            fill,
            series,
            row: Some(node.row_id),
            value: i as f64,
        })?;
        if env.spec.numbering {
            let num = if node.badge.is_empty() {
                format!("{}", i + 1)
            } else {
                node.badge.clone()
            };
            output.text_colored(
                &num,
                SceneRect {
                    x: cx - dot_r,
                    y: track_y - dot_r,
                    width: dot_r * 2.0,
                    height: dot_r * 2.0,
                },
                SmartTextRole::DataLabel,
                Some(contrast_text_color(fill, env.view_ctx.background)),
            )?;
        }
        env.emit_node_hit(node, card_rect, title_bounds, output)?;
    }
    Ok(())
}

// ============================================================================
// 3. CYCLE (Basic, Block, Segmented Ring, Radial Cycle)
// ============================================================================

fn layout_cycle(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let cx = area.x + area.width * 0.5;
    let cy = area.y + area.height * 0.5;
    let radius = (area.width.min(area.height) * 0.5 - 8.0).max(20.0);
    let dir = if env.reverse { -1.0 } else { 1.0 };

    if env.spec.variant.as_deref() == Some("segmented") {
        let count = roots.len();
        let inner_r = radius * 0.42;
        let gap_rad = 0.06_f64.min(PI / (count.max(1) as f64 * 3.0));
        let slice = 2.0 * PI / count.max(1) as f64;
        for (i, &node_idx) in roots.iter().enumerate() {
            output.evaluate()?;
            let node = &env.tree.nodes[node_idx];
            let a0 = -PI * 0.5 + dir * (i as f64 * slice + gap_rad * 0.5);
            let a1 = -PI * 0.5 + dir * ((i + 1) as f64 * slice - gap_rad * 0.5);
            let (start_radians, end_radians) = if a0 <= a1 { (a0, a1) } else { (a1, a0) };
            let fill = env.node_color(node_idx, i);
            let series = SeriesKey::Row(node.row_id);
            output.mark(SmartMark::Arc {
                center: [cx, cy],
                inner_radius: inner_r,
                outer_radius: radius,
                start_radians,
                end_radians,
                fill,
                row: Some(node.row_id),
                series,
                value: 1.0,
            })?;
            let mid = (start_radians + end_radians) * 0.5;
            let mid_r = (inner_r + radius) * 0.5;
            let lw = (radius - inner_r).max(32.0);
            let label_rect = SceneRect {
                x: cx + mid.cos() * mid_r - lw * 0.5,
                y: cy + mid.sin() * mid_r - 12.0,
                width: lw,
                height: 24.0,
            };
            output.text_colored(
                &node.title,
                label_rect,
                SmartTextRole::NodeTitle,
                Some(contrast_text_color(fill, env.view_ctx.background)),
            )?;
            env.emit_node_hit(node, label_rect, label_rect, output)?;
        }
        return Ok(());
    }

    // Optional center hub for radial cycle.
    let (hub_opt, ring_nodes): (Option<usize>, Vec<usize>) = if env.spec.has_hub {
        if roots.len() == 1 && !env.tree.nodes[roots[0]].children.is_empty() {
            (Some(roots[0]), env.tree.nodes[roots[0]].children.clone())
        } else if roots.len() > 1 {
            (Some(roots[0]), roots[1..].to_vec())
        } else {
            (Some(roots[0]), Vec::new())
        }
    } else {
        (None, roots.to_vec())
    };

    let orbit_r = (radius * 0.66).max(16.0);
    let node_w = (area.width * 0.28).clamp(52.0, 124.0);
    let node_h = (area.height * 0.22).clamp(28.0, 56.0);
    let conn_color = env.connector_color();

    // Draw background ring / arc arrows between ring nodes.
    let n = ring_nodes.len();
    if n >= 2 {
        for i in 0..n {
            let a0 = -PI * 0.5 + dir * (i as f64 * 2.0 * PI / n as f64);
            let a1 = -PI * 0.5 + dir * ((i + 1) as f64 * 2.0 * PI / n as f64);
            let trim = 0.28_f64.min((PI / n as f64) * 0.45);
            let s = a0 + dir * trim;
            let e = a1 - dir * trim;
            emit_arc_connector(
                [cx, cy],
                orbit_r,
                s,
                e,
                env.spec.connector,
                conn_color,
                output,
            )?;
        }
    }

    if let Some(hub_idx) = hub_opt {
        output.evaluate()?;
        let hub = &env.tree.nodes[hub_idx];
        let hub_r = (radius * 0.28).clamp(22.0, 52.0);
        let hub_rect = SceneRect {
            x: cx - hub_r,
            y: cy - hub_r,
            width: hub_r * 2.0,
            height: hub_r * 2.0,
        };
        let fill = env.node_color(hub_idx, 0);
        emit_shape(
            DiagramNodeShape::Circle,
            hub_rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(hub.row_id),
            Some(hub.row_id),
            output,
        )?;
        output.text_colored(
            &hub.title,
            inset(hub_rect, 4.0),
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(hub, hub_rect, inset(hub_rect, 4.0), output)?;
    }

    let slot_offset = usize::from(hub_opt.is_some());
    for (i, &node_idx) in ring_nodes.iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let angle = -PI * 0.5 + dir * (i as f64 * 2.0 * PI / n.max(1) as f64);
        let nx = cx + angle.cos() * orbit_r;
        let ny = cy + angle.sin() * orbit_r;
        let rect = SceneRect {
            x: (nx - node_w * 0.5).clamp(area.x, (area.x + area.width - node_w).max(area.x)),
            y: (ny - node_h * 0.5).clamp(area.y, (area.y + area.height - node_h).max(area.y)),
            width: node_w,
            height: node_h,
        };
        if hub_opt.is_some() {
            emit_connector_line(
                [cx, cy],
                [nx, ny],
                DiagramConnector::Line,
                conn_color,
                output,
            )?;
        }
        let fill = env.node_color(node_idx, i + slot_offset);
        emit_shape(
            env.spec.node_shape,
            rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(node.row_id),
            Some(node.row_id),
            output,
        )?;
        let title_bounds = emit_title_and_body(
            &node.title,
            &node.description,
            inset(rect, 4.0),
            contrast_text_color(fill, env.view_ctx.background),
            output,
        )?;
        env.emit_node_hit(node, rect, title_bounds, output)?;
    }
    Ok(())
}

// ============================================================================
// 4. TREE (Org Chart, Name & Title Org Chart, Horizontal, Hierarchy List)
// ============================================================================

fn layout_tree(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if env.spec.direction == DiagramDirection::Indented {
        return layout_indented_hierarchy(env, roots, area, output);
    }
    let horizontal = env.spec.direction == DiagramDirection::LeftRight;

    // Compute leaf-width weights and max depth across visible roots.
    let mut weights = vec![1.0_f64; env.tree.nodes.len()];
    let mut max_depth = 0usize;
    for &root in roots {
        compute_tree_weights(
            env.tree,
            root,
            env.spec.assistants,
            &mut weights,
            &mut max_depth,
        );
    }
    let levels = (max_depth + 1).max(1);
    let total_weight: f64 = roots.iter().map(|&r| weights[r]).sum::<f64>().max(1.0);
    let gap_major = 20.0;
    let gap_minor = 10.0;
    let conn_color = env.connector_color();

    let mut placed: Vec<(usize, SceneRect)> = Vec::new();
    let mut edges: Vec<([f64; 2], [f64; 2])> = Vec::new();

    if horizontal {
        let level_w = ((area.width - gap_major * (levels.saturating_sub(1) as f64))
            / levels as f64)
            .max(40.0);
        let mut cursor_y = area.y;
        for &root in roots {
            let span_h = area.height * (weights[root] / total_weight);
            place_tree_horizontal(
                env,
                root,
                0,
                levels,
                level_w,
                gap_major,
                gap_minor,
                area,
                cursor_y,
                span_h,
                &weights,
                &mut placed,
                &mut edges,
            );
            cursor_y += span_h;
        }
    } else {
        let level_h = ((area.height - gap_major * (levels.saturating_sub(1) as f64))
            / levels as f64)
            .max(26.0);
        let mut cursor_x = area.x;
        for &root in roots {
            let span_w = area.width * (weights[root] / total_weight);
            place_tree_vertical(
                env,
                root,
                0,
                level_h,
                gap_major,
                gap_minor,
                area,
                cursor_x,
                span_w,
                &weights,
                &mut placed,
                &mut edges,
            );
            cursor_x += span_w;
        }
    }

    // Draw orthogonal elbow connectors first so shapes sit cleanly on top.
    for (p, c) in edges {
        output.evaluate()?;
        let pts = if horizontal {
            let mid_x = (p[0] + c[0]) * 0.5;
            vec![p, [mid_x, p[1]], [mid_x, c[1]], c]
        } else {
            let mid_y = (p[1] + c[1]) * 0.5;
            vec![p, [p[0], mid_y], [c[0], mid_y], c]
        };
        output.mark(SmartMark::Path {
            points: pts,
            closed: false,
            fill: None,
            stroke: conn_color,
            series: SeriesKey::Row(env.tree.nodes[roots[0]].row_id),
        })?;
    }

    let name_title = env.spec.variant.as_deref() == Some("name-title");
    for (slot, (node_idx, rect)) in placed.into_iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let fill = env.node_color(node_idx, slot);
        let series = SeriesKey::Row(node.row_id);
        if name_title {
            let top_h = (rect.height * 0.54).max(14.0);
            let top_rect = SceneRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: top_h,
            };
            let bot_rect = SceneRect {
                x: rect.x,
                y: rect.y + top_h,
                width: rect.width,
                height: (rect.height - top_h).max(10.0),
            };
            let surface = env.neutral_surface();
            emit_shape(
                DiagramNodeShape::RoundedRect,
                rect,
                surface,
                fill,
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            output.mark(SmartMark::Rect {
                bounds: top_rect,
                fill,
                series,
                row: Some(node.row_id),
                value: slot as f64,
            })?;
            output.text_colored(
                &node.title,
                inset(top_rect, 2.0),
                SmartTextRole::NodeTitle,
                Some(contrast_text_color(fill, env.view_ctx.background)),
            )?;
            if !node.description.is_empty() {
                output.text_colored(
                    &node.description,
                    inset(bot_rect, 2.0),
                    SmartTextRole::NodeBody,
                    Some(contrast_text_color(surface, env.view_ctx.background)),
                )?;
            }
            env.emit_node_hit(node, rect, top_rect, output)?;
        } else {
            emit_shape(
                env.spec.node_shape,
                rect,
                fill,
                darken(fill, 0.2),
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let text_color = contrast_text_color(fill, env.view_ctx.background);
            let title_bounds = emit_title_and_body(
                &node.title,
                &node.description,
                inset(rect, 3.0),
                text_color,
                output,
            )?;
            env.emit_node_hit(node, rect, title_bounds, output)?;
        }
    }
    Ok(())
}

fn compute_tree_weights(
    tree: &DiagramTree,
    idx: usize,
    separate_assistants: bool,
    weights: &mut [f64],
    max_depth: &mut usize,
) -> f64 {
    let node = &tree.nodes[idx];
    *max_depth = (*max_depth).max(node.depth);
    let regular_children: Vec<usize> = node
        .children
        .iter()
        .copied()
        .filter(|&c| !separate_assistants || tree.nodes[c].kind != DiagramNodeKind::Assistant)
        .collect();
    for &child in &node.children {
        if separate_assistants && tree.nodes[child].kind == DiagramNodeKind::Assistant {
            compute_tree_weights(tree, child, separate_assistants, weights, max_depth);
        }
    }
    let w = if regular_children.is_empty() {
        1.0
    } else {
        regular_children
            .iter()
            .map(|&c| compute_tree_weights(tree, c, separate_assistants, weights, max_depth))
            .sum::<f64>()
            .max(1.0)
    };
    weights[idx] = w;
    w
}

#[allow(clippy::too_many_arguments)]
fn place_tree_vertical(
    env: &LayoutEnv<'_>,
    idx: usize,
    depth: usize,
    level_h: f64,
    gap_y: f64,
    gap_x: f64,
    area: SceneRect,
    span_x: f64,
    span_w: f64,
    weights: &[f64],
    placed: &mut Vec<(usize, SceneRect)>,
    edges: &mut Vec<([f64; 2], [f64; 2])>,
) {
    let box_w = (span_w - gap_x).clamp(44.0, 148.0).min(span_w.max(20.0));
    let box_h = level_h.clamp(24.0, 56.0);
    let x = span_x + (span_w - box_w) * 0.5;
    let y = area.y + depth as f64 * (level_h + gap_y);
    let rect = SceneRect {
        x,
        y,
        width: box_w,
        height: box_h,
    };
    placed.push((idx, rect));

    let node = &env.tree.nodes[idx];
    let mut assistants = Vec::new();
    let mut regulars = Vec::new();
    for &c in &node.children {
        if env.spec.assistants && env.tree.nodes[c].kind == DiagramNodeKind::Assistant {
            assistants.push(c);
        } else {
            regulars.push(c);
        }
    }
    if env.reverse {
        regulars.reverse();
    }

    // Place assistant nodes neatly to the right (or left when reversed) along the trunk!
    for (ai, asst_idx) in assistants.into_iter().enumerate() {
        let aw = (box_w * 0.85).clamp(40.0, 120.0);
        let ah = (box_h * 0.78).clamp(20.0, 40.0);
        let ay = y + box_h + gap_y * 0.25 + ai as f64 * (ah + 4.0);
        let ax = if env.reverse {
            (x - aw - 12.0).max(area.x)
        } else {
            (x + box_w + 12.0).min((area.x + area.width - aw).max(area.x))
        };
        let asst_rect = SceneRect {
            x: ax,
            y: ay,
            width: aw,
            height: ah,
        };
        placed.push((asst_idx, asst_rect));
        let anchor_x = if env.reverse { ax + aw } else { ax };
        edges.push(([x + box_w * 0.5, y + box_h], [anchor_x, ay + ah * 0.5]));
    }

    let child_weight_sum: f64 = regulars.iter().map(|&c| weights[c]).sum::<f64>().max(1.0);
    let mut cx = span_x;
    for child in regulars {
        let cw = span_w * (weights[child] / child_weight_sum);
        let child_center_x = cx + cw * 0.5;
        let child_y = area.y + (depth + 1) as f64 * (level_h + gap_y);
        edges.push(([x + box_w * 0.5, y + box_h], [child_center_x, child_y]));
        place_tree_vertical(
            env,
            child,
            depth + 1,
            level_h,
            gap_y,
            gap_x,
            area,
            cx,
            cw,
            weights,
            placed,
            edges,
        );
        cx += cw;
    }
}

#[allow(clippy::too_many_arguments)]
fn place_tree_horizontal(
    env: &LayoutEnv<'_>,
    idx: usize,
    depth: usize,
    levels: usize,
    level_w: f64,
    gap_x: f64,
    gap_y: f64,
    area: SceneRect,
    span_y: f64,
    span_h: f64,
    weights: &[f64],
    placed: &mut Vec<(usize, SceneRect)>,
    edges: &mut Vec<([f64; 2], [f64; 2])>,
) {
    let visual_depth = if env.reverse {
        levels.saturating_sub(1).saturating_sub(depth)
    } else {
        depth
    };
    let box_w = level_w.clamp(44.0, 148.0);
    let box_h = (span_h - gap_y).clamp(22.0, 48.0).min(span_h.max(16.0));
    let x = area.x + visual_depth as f64 * (level_w + gap_x);
    let y = span_y + (span_h - box_h) * 0.5;
    let rect = SceneRect {
        x,
        y,
        width: box_w,
        height: box_h,
    };
    placed.push((idx, rect));

    let children = &env.tree.nodes[idx].children;
    let child_weight_sum: f64 = children.iter().map(|&c| weights[c]).sum::<f64>().max(1.0);
    let mut cy = span_y;
    for &child in children {
        let ch = span_h * (weights[child] / child_weight_sum);
        let child_visual_depth = if env.reverse {
            levels.saturating_sub(1).saturating_sub(depth + 1)
        } else {
            depth + 1
        };
        let child_x = area.x + child_visual_depth as f64 * (level_w + gap_x);
        let (p_x, c_x) = if env.reverse {
            (x, child_x + box_w)
        } else {
            (x + box_w, child_x)
        };
        edges.push(([p_x, y + box_h * 0.5], [c_x, cy + ch * 0.5]));
        place_tree_horizontal(
            env,
            child,
            depth + 1,
            levels,
            level_w,
            gap_x,
            gap_y,
            area,
            cy,
            ch,
            weights,
            placed,
            edges,
        );
        cy += ch;
    }
}

fn layout_indented_hierarchy(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let mut ordered = Vec::new();
    for &root in roots {
        collect_preorder(env.tree, root, &mut ordered);
    }
    let count = ordered.len().max(1);
    let gap = 5.0;
    let row_h =
        ((area.height - gap * (count.saturating_sub(1) as f64)) / count as f64).clamp(16.0, 42.0);
    for (slot, node_idx) in ordered.into_iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let indent = (node.depth as f64 * 24.0).min(area.width * 0.45);
        let rect = SceneRect {
            x: if env.reverse { area.x } else { area.x + indent },
            y: area.y + slot as f64 * (row_h + gap),
            width: (area.width - indent).max(36.0),
            height: row_h,
        };
        let fill = env.node_color(node_idx, slot);
        emit_shape(
            env.spec.node_shape,
            rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(node.row_id),
            Some(node.row_id),
            output,
        )?;
        output.text_colored(
            &node.title,
            inset(rect, 4.0),
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(node, rect, inset(rect, 4.0), output)?;
    }
    Ok(())
}

fn collect_preorder(tree: &DiagramTree, idx: usize, out: &mut Vec<usize>) {
    out.push(idx);
    for &child in &tree.nodes[idx].children {
        collect_preorder(tree, child, out);
    }
}

// ============================================================================
// 5. RADIAL (Center Hub + Satellites)
// ============================================================================

fn layout_radial(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let (center_idx, satellites): (usize, Vec<usize>) =
        if roots.len() == 1 && !env.tree.nodes[roots[0]].children.is_empty() {
            (roots[0], env.tree.nodes[roots[0]].children.clone())
        } else {
            (roots[0], roots[1..].to_vec())
        };
    let cx = area.x + area.width * 0.5;
    let cy = area.y + area.height * 0.5;
    let radius = (area.width.min(area.height) * 0.5 - 8.0).max(20.0);
    let hub_r = (radius * 0.34).clamp(24.0, 56.0);
    let sat_r = (radius * 0.24).clamp(18.0, 40.0);
    let orbit_r = (radius - sat_r).max(hub_r + 12.0);
    let conn_color = env.connector_color();
    let dir = if env.reverse { -1.0 } else { 1.0 };

    let n = satellites.len();
    for (i, &sat_idx) in satellites.iter().enumerate() {
        output.evaluate()?;
        let angle = -PI * 0.5 + dir * (i as f64 * 2.0 * PI / n.max(1) as f64);
        let sx = cx + angle.cos() * orbit_r;
        let sy = cy + angle.sin() * orbit_r;
        let start = [
            cx + angle.cos() * (hub_r + 2.0),
            cy + angle.sin() * (hub_r + 2.0),
        ];
        let end = [
            sx - angle.cos() * (sat_r + 2.0),
            sy - angle.sin() * (sat_r + 2.0),
        ];
        match env.spec.connector {
            DiagramConnector::OutwardArrow => {
                emit_connector_line(start, end, DiagramConnector::Arrow, conn_color, output)?;
            }
            DiagramConnector::InwardArrow => {
                emit_connector_line(end, start, DiagramConnector::Arrow, conn_color, output)?;
            }
            _ => {
                emit_connector_line(start, end, DiagramConnector::Line, conn_color, output)?;
            }
        }
        let sat = &env.tree.nodes[sat_idx];
        let sat_rect = SceneRect {
            x: sx - sat_r,
            y: sy - sat_r,
            width: sat_r * 2.0,
            height: sat_r * 2.0,
        };
        let fill = env.node_color(sat_idx, i + 1);
        emit_shape(
            env.spec.node_shape,
            sat_rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(sat.row_id),
            Some(sat.row_id),
            output,
        )?;
        output.text_colored(
            &sat.title,
            inset(sat_rect, 4.0),
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(sat, sat_rect, inset(sat_rect, 4.0), output)?;
    }

    output.evaluate()?;
    let center = &env.tree.nodes[center_idx];
    let hub_rect = SceneRect {
        x: cx - hub_r,
        y: cy - hub_r,
        width: hub_r * 2.0,
        height: hub_r * 2.0,
    };
    let fill = env.node_color(center_idx, 0);
    emit_shape(
        DiagramNodeShape::Circle,
        hub_rect,
        fill,
        darken(fill, 0.2),
        false,
        SeriesKey::Row(center.row_id),
        Some(center.row_id),
        output,
    )?;
    output.text_colored(
        &center.title,
        inset(hub_rect, 4.0),
        SmartTextRole::NodeTitle,
        Some(contrast_text_color(fill, env.view_ctx.background)),
    )?;
    env.emit_node_hit(center, hub_rect, inset(hub_rect, 4.0), output)?;
    Ok(())
}

// ============================================================================
// 6. VENN (Basic Overlapping Ring, Linear Venn, Stacked Venn)
// ============================================================================

fn layout_venn(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let n = roots.len();
    let cx = area.x + area.width * 0.5;
    let cy = area.y + area.height * 0.5;
    let linear = env.spec.variant.as_deref() == Some("linear");
    let dir = if env.reverse { -1.0 } else { 1.0 };

    for (i, &node_idx) in roots.iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let (x, y, r, label_x, label_y) = if linear {
            let r = (area.height * 0.44)
                .min(area.width / (n.max(1) as f64 * 0.72 + 1.0))
                .max(20.0);
            let span = (area.width - r * 2.0).max(0.0);
            let visual_i = if env.reverse { n - 1 - i } else { i };
            let t = if n <= 1 {
                0.5
            } else {
                visual_i as f64 / (n - 1) as f64
            };
            let px = area.x + r + span * t;
            (px, cy, r, px, cy)
        } else {
            let max_r = (area.width.min(area.height) * 0.5 - 4.0).max(20.0);
            let r = max_r * 0.62;
            let offset = if n <= 1 { 0.0 } else { max_r * 0.34 };
            let angle = -PI * 0.5 + dir * (i as f64 * 2.0 * PI / n.max(1) as f64);
            let px = cx + angle.cos() * offset;
            let py = cy + angle.sin() * offset;
            let lx = cx + angle.cos() * (offset + r * 0.32);
            let ly = cy + angle.sin() * (offset + r * 0.32);
            (px, py, r, lx, ly)
        };
        let base = env.node_color(node_idx, i);
        let translucent = Color::rgba(base.r, base.g, base.b, 155);
        let rect = SceneRect {
            x: x - r,
            y: y - r,
            width: r * 2.0,
            height: r * 2.0,
        };
        emit_shape(
            DiagramNodeShape::Circle,
            rect,
            translucent,
            darken(base, 0.2),
            false,
            SeriesKey::Row(node.row_id),
            Some(node.row_id),
            output,
        )?;
        let label_rect = SceneRect {
            x: label_x - r * 0.65,
            y: label_y - 14.0,
            width: r * 1.3,
            height: 28.0,
        };
        output.text_colored(
            &node.title,
            label_rect,
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(translucent, env.view_ctx.background)),
        )?;
        env.emit_node_hit(node, label_rect, label_rect, output)?;
    }
    Ok(())
}

// ============================================================================
// 7. TARGET (Concentric Rings)
// ============================================================================

fn layout_target(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let n = roots.len();
    let cx = area.x + area.width * 0.5;
    let cy = area.y + area.height * 0.5;
    let max_r = (area.width.min(area.height) * 0.5 - 6.0).max(20.0);

    // Paint outermost ring first so inner rings stack cleanly on top.
    for rev_i in (0..n).rev() {
        output.evaluate()?;
        let node_idx = roots[rev_i];
        let node = &env.tree.nodes[node_idx];
        let r = max_r * ((rev_i + 1) as f64 / n as f64);
        let prev_r = max_r * (rev_i as f64 / n as f64);
        let rect = SceneRect {
            x: cx - r,
            y: cy - r,
            width: r * 2.0,
            height: r * 2.0,
        };
        let fill = env.node_color(node_idx, rev_i);
        emit_shape(
            DiagramNodeShape::Circle,
            rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(node.row_id),
            Some(node.row_id),
            output,
        )?;
        let band_y = if rev_i == 0 {
            cy - 11.0
        } else {
            cy - (r + prev_r) * 0.5 - 10.0
        };
        let label_rect = SceneRect {
            x: cx - r * 0.65,
            y: band_y,
            width: r * 1.3,
            height: 22.0,
        };
        output.text_colored(
            &node.title,
            label_rect,
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(node, label_rect, label_rect, output)?;
    }
    Ok(())
}

// ============================================================================
// 8. MATRIX (Basic 2x2, Titled Center Hub, Grid Matrix)
// ============================================================================

fn layout_matrix(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let titled = env.spec.variant.as_deref() == Some("titled-hub");
    let grid_axes = env.spec.variant.as_deref() == Some("grid-axes");
    let (hub_opt, quads): (Option<usize>, &[usize]) = if titled && !roots.is_empty() {
        (Some(roots[0]), &roots[1..roots.len().min(5)])
    } else {
        (None, &roots[..roots.len().min(4)])
    };

    let pad = if grid_axes { 14.0 } else { 4.0 };
    let inner = SceneRect {
        x: area.x + pad,
        y: area.y + pad,
        width: (area.width - pad * 2.0).max(32.0),
        height: (area.height - pad * 2.0).max(32.0),
    };
    let gap = 10.0;
    let cell_w = ((inner.width - gap) * 0.5).max(16.0);
    let cell_h = ((inner.height - gap) * 0.5).max(16.0);

    if grid_axes {
        let axis_color = env.connector_color();
        let mid_x = inner.x + inner.width * 0.5;
        let mid_y = inner.y + inner.height * 0.5;
        emit_connector_line(
            [area.x + 4.0, mid_y],
            [area.x + area.width - 4.0, mid_y],
            DiagramConnector::BiArrow,
            axis_color,
            output,
        )?;
        emit_connector_line(
            [mid_x, area.y + area.height - 4.0],
            [mid_x, area.y + 4.0],
            DiagramConnector::BiArrow,
            axis_color,
            output,
        )?;
    }

    let slot_offset = usize::from(hub_opt.is_some());
    for (qi, &node_idx) in quads.iter().enumerate() {
        output.evaluate()?;
        let r = qi / 2;
        let mut c = qi % 2;
        if env.reverse {
            c = 1 - c;
        }
        let rect = SceneRect {
            x: inner.x + c as f64 * (cell_w + gap),
            y: inner.y + r as f64 * (cell_h + gap),
            width: cell_w,
            height: cell_h,
        };
        let node = &env.tree.nodes[node_idx];
        let fill = env.node_color(node_idx, qi + slot_offset);
        emit_shape(
            DiagramNodeShape::RoundedRect,
            rect,
            fill,
            darken(fill, 0.2),
            false,
            SeriesKey::Row(node.row_id),
            Some(node.row_id),
            output,
        )?;
        let title_bounds = emit_title_and_body(
            &node.title,
            &node.description,
            inset(rect, 6.0),
            contrast_text_color(fill, env.view_ctx.background),
            output,
        )?;
        env.emit_node_hit(node, rect, title_bounds, output)?;
    }

    if let Some(hub_idx) = hub_opt {
        output.evaluate()?;
        let hub = &env.tree.nodes[hub_idx];
        let hub_w = (inner.width * 0.28).clamp(52.0, 120.0);
        let hub_h = (inner.height * 0.28).clamp(36.0, 76.0);
        let hub_rect = SceneRect {
            x: inner.x + (inner.width - hub_w) * 0.5,
            y: inner.y + (inner.height - hub_h) * 0.5,
            width: hub_w,
            height: hub_h,
        };
        let fill = env.node_color(hub_idx, 0);
        emit_shape(
            DiagramNodeShape::Diamond,
            hub_rect,
            fill,
            darken(fill, 0.25),
            false,
            SeriesKey::Row(hub.row_id),
            Some(hub.row_id),
            output,
        )?;
        output.text_colored(
            &hub.title,
            inset(hub_rect, 6.0),
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(hub, hub_rect, inset(hub_rect, 6.0), output)?;
    }
    Ok(())
}

// ============================================================================
// 9. PYRAMID (Basic Up, Inverted Down, Pyramid List)
// ============================================================================

fn layout_pyramid(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let n = roots.len();
    let inverted = env.spec.variant.as_deref() == Some("down");
    let with_list = env.spec.variant.as_deref() == Some("list");
    let gap = 4.0;
    let tier_h = ((area.height - gap * (n.saturating_sub(1) as f64)) / n as f64).max(16.0);

    let (pyr_x, pyr_w) = if with_list {
        let pw = area.width * 0.44;
        if env.reverse {
            (area.x + area.width - pw, pw)
        } else {
            (area.x, pw)
        }
    } else {
        (area.x, area.width)
    };
    let cx = pyr_x + pyr_w * 0.5;

    for (i, &node_idx) in roots.iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let y0 = area.y + i as f64 * (tier_h + gap);
        let y1 = y0 + tier_h;
        let (f_top, f_bot) = if inverted {
            (1.0 - i as f64 / n as f64, 1.0 - (i + 1) as f64 / n as f64)
        } else {
            (i as f64 / n as f64, (i + 1) as f64 / n as f64)
        };
        let hw0 = pyr_w * 0.5 * f_top;
        let hw1 = pyr_w * 0.5 * f_bot;
        let pts = vec![
            [cx - hw0, y0],
            [cx + hw0, y0],
            [cx + hw1, y1],
            [cx - hw1, y1],
        ];
        let fill = env.node_color(node_idx, i);
        let series = SeriesKey::Row(node.row_id);
        output.mark(SmartMark::Path {
            points: pts,
            closed: true,
            fill: Some(fill),
            stroke: darken(fill, 0.2),
            series,
        })?;

        if with_list {
            let list_w = (area.width * 0.52).max(40.0);
            let list_x = if env.reverse {
                area.x
            } else {
                area.x + area.width - list_w
            };
            let callout = SceneRect {
                x: list_x,
                y: y0,
                width: list_w,
                height: tier_h,
            };
            let surface = env.neutral_surface();
            emit_shape(
                DiagramNodeShape::RoundedRect,
                callout,
                surface,
                fill,
                false,
                series,
                Some(node.row_id),
                output,
            )?;
            let title_bounds = emit_title_and_body(
                &node.title,
                &node.description,
                inset(callout, 4.0),
                contrast_text_color(surface, env.view_ctx.background),
                output,
            )?;
            env.emit_node_hit(node, callout, title_bounds, output)?;
        } else {
            let mid_w = (hw0 + hw1).max(28.0);
            let label_rect = SceneRect {
                x: cx - mid_w * 0.5,
                y: y0 + 2.0,
                width: mid_w,
                height: (tier_h - 4.0).max(12.0),
            };
            output.text_colored(
                &node.title,
                label_rect,
                SmartTextRole::NodeTitle,
                Some(contrast_text_color(fill, env.view_ctx.background)),
            )?;
            env.emit_node_hit(node, label_rect, label_rect, output)?;
        }
    }
    Ok(())
}

// ============================================================================
// 10. FUNNEL (Tapering Trapezoids with optional Value weighting)
// ============================================================================

fn layout_funnel(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let n = roots.len();
    let gap = 5.0;
    let tier_h = ((area.height - gap * (n.saturating_sub(1) as f64)) / n as f64).max(16.0);
    let cx = area.x + area.width * 0.5;
    let max_val = roots
        .iter()
        .filter_map(|&idx| env.tree.nodes[idx].value)
        .filter(|v| *v > 0.0)
        .fold(0.0_f64, f64::max);

    for (i, &node_idx) in roots.iter().enumerate() {
        output.evaluate()?;
        let node = &env.tree.nodes[node_idx];
        let y0 = area.y + i as f64 * (tier_h + gap);
        let y1 = y0 + tier_h;
        let top_ratio = if max_val > 0.0 {
            (node.value.unwrap_or(max_val * (1.0 - i as f64 / n as f64)) / max_val).clamp(0.24, 1.0)
        } else {
            1.0 - (i as f64 / n as f64) * 0.65
        };
        let bot_ratio = if i + 1 < n {
            if max_val > 0.0 {
                let next_v = env.tree.nodes[roots[i + 1]]
                    .value
                    .unwrap_or(max_val * (1.0 - (i + 1) as f64 / n as f64));
                (next_v / max_val).clamp(0.20, top_ratio)
            } else {
                1.0 - ((i + 1) as f64 / n as f64) * 0.65
            }
        } else {
            (top_ratio * 0.72).max(0.18)
        };
        let hw0 = area.width * 0.46 * top_ratio;
        let hw1 = area.width * 0.46 * bot_ratio;
        let pts = vec![
            [cx - hw0, y0],
            [cx + hw0, y0],
            [cx + hw1, y1],
            [cx - hw1, y1],
        ];
        let fill = env.node_color(node_idx, i);
        let series = SeriesKey::Row(node.row_id);
        output.mark(SmartMark::Path {
            points: pts,
            closed: true,
            fill: Some(fill),
            stroke: darken(fill, 0.2),
            series,
        })?;
        let label = match node.value {
            Some(v) => format!("{} ({})", node.title, format_compact_num(v)),
            None => node.title.clone(),
        };
        let label_w = (hw0 + hw1).max(36.0);
        let label_rect = SceneRect {
            x: cx - label_w * 0.5,
            y: y0 + 2.0,
            width: label_w,
            height: (tier_h - 4.0).max(12.0),
        };
        output.text_colored(
            &label,
            label_rect,
            SmartTextRole::NodeTitle,
            Some(contrast_text_color(fill, env.view_ctx.background)),
        )?;
        env.emit_node_hit(node, label_rect, label_rect, output)?;
    }
    Ok(())
}

// ============================================================================
// 11. BALANCE (Scales with Value-driven Tilt & Equation)
// ============================================================================

fn layout_balance(
    env: &mut LayoutEnv<'_>,
    roots: &[usize],
    area: SceneRect,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if env.spec.variant.as_deref() == Some("equation") {
        let count = roots.len();
        let op_w = 24.0;
        let total_ops = count.saturating_sub(1) as f64 * op_w;
        let item_w = ((area.width - total_ops) / count.max(1) as f64).max(24.0);
        let item_h = (area.height * 0.62).clamp(32.0, 120.0);
        let y = area.y + (area.height - item_h) * 0.5;
        let op_color = env.connector_color();

        for (i, &node_idx) in roots.iter().enumerate() {
            output.evaluate()?;
            let visual_i = if env.reverse { count - 1 - i } else { i };
            let x = area.x + visual_i as f64 * (item_w + op_w);
            let rect = SceneRect {
                x,
                y,
                width: item_w,
                height: item_h,
            };
            let node = &env.tree.nodes[node_idx];
            let fill = env.node_color(node_idx, i);
            let shape = if i + 1 == count {
                DiagramNodeShape::Pill
            } else {
                env.spec.node_shape
            };
            emit_shape(
                shape,
                rect,
                fill,
                darken(fill, 0.2),
                false,
                SeriesKey::Row(node.row_id),
                Some(node.row_id),
                output,
            )?;
            let title_bounds = emit_title_and_body(
                &node.title,
                &node.description,
                inset(rect, 5.0),
                contrast_text_color(fill, env.view_ctx.background),
                output,
            )?;
            env.emit_node_hit(node, rect, title_bounds, output)?;

            if i + 1 < count {
                let sym = if i + 2 == count { "=" } else { "+" };
                let sym_x = if env.reverse { x - op_w } else { x + item_w };
                output.text_colored(
                    sym,
                    SceneRect {
                        x: sym_x,
                        y,
                        width: op_w,
                        height: item_h,
                    },
                    SmartTextRole::Title,
                    Some(op_color),
                )?;
            }
        }
        return Ok(());
    }

    // Balance scales: left root[0] vs right root[1] (with value or child-count tilt).
    let left_idx = if env.reverse && roots.len() >= 2 {
        roots[1]
    } else {
        roots[0]
    };
    let right_idx = if roots.len() >= 2 {
        Some(if env.reverse { roots[0] } else { roots[1] })
    } else {
        None
    };

    let weight_of = |idx: usize| -> f64 {
        let node = &env.tree.nodes[idx];
        node.value
            .filter(|v| *v > 0.0)
            .unwrap_or_else(|| (node.children.len() + 1) as f64)
    };
    let lw = weight_of(left_idx);
    let rw = right_idx.map_or(lw, weight_of);
    let tilt = ((rw - lw) / (lw + rw).max(1.0)).clamp(-0.6, 0.6) * (area.height * 0.14);

    let cx = area.x + area.width * 0.5;
    let fulcrum_y = area.y + area.height - 34.0;
    let base_y = area.y + area.height - 6.0;
    let beam_half = (area.width * 0.36).max(36.0);
    let conn_color = env.connector_color();

    // Fulcrum triangle.
    output.mark(SmartMark::Path {
        points: vec![[cx, fulcrum_y], [cx - 22.0, base_y], [cx + 22.0, base_y]],
        closed: true,
        fill: Some(conn_color),
        stroke: darken(conn_color, 0.2),
        series: SeriesKey::Row(env.tree.nodes[left_idx].row_id),
    })?;
    // Tilted beam.
    let left_end = [cx - beam_half, fulcrum_y - tilt];
    let right_end = [cx + beam_half, fulcrum_y + tilt];
    output.mark(SmartMark::Path {
        points: vec![left_end, right_end],
        closed: false,
        fill: None,
        stroke: conn_color,
        series: SeriesKey::Row(env.tree.nodes[left_idx].row_id),
    })?;

    let pan_w = (area.width * 0.42).max(48.0);
    let pan_h = (area.height * 0.58).max(44.0);
    let left_rect = SceneRect {
        x: area.x + 4.0,
        y: (left_end[1] - pan_h - 6.0).max(area.y),
        width: pan_w,
        height: pan_h.min((left_end[1] - area.y - 6.0).max(24.0)),
    };
    emit_rich_card(env, left_idx, 0, left_rect, output)?;

    if let Some(r_idx) = right_idx {
        let right_rect = SceneRect {
            x: area.x + area.width - pan_w - 4.0,
            y: (right_end[1] - pan_h - 6.0).max(area.y),
            width: pan_w,
            height: pan_h.min((right_end[1] - area.y - 6.0).max(24.0)),
        };
        emit_rich_card(env, r_idx, 1, right_rect, output)?;
    }
    Ok(())
}

// ============================================================================
// Shared Geometry & Text Helpers
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn emit_shape(
    shape: DiagramNodeShape,
    rect: SceneRect,
    fill: Color,
    stroke: Color,
    reverse: bool,
    series: SeriesKey,
    row: Option<crate::data_table::RowId>,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    match shape {
        DiagramNodeShape::Rect => output.mark(SmartMark::Rect {
            bounds: rect,
            fill,
            series,
            row,
            value: 0.0,
        }),
        DiagramNodeShape::RoundedRect | DiagramNodeShape::Card => {
            let r = (rect.width.min(rect.height) * 0.16).clamp(2.0, 12.0);
            output.mark(SmartMark::Path {
                points: rounded_rect_points(rect, r),
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Pill => {
            let r = rect.width.min(rect.height) * 0.5;
            output.mark(SmartMark::Path {
                points: rounded_rect_points(rect, r),
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Circle | DiagramNodeShape::Ellipse => {
            let (rx, ry) = if shape == DiagramNodeShape::Circle {
                let d = rect.width.min(rect.height) * 0.5;
                (d, d)
            } else {
                (rect.width * 0.5, rect.height * 0.5)
            };
            let cx = rect.x + rect.width * 0.5;
            let cy = rect.y + rect.height * 0.5;
            let steps = 28;
            let points = (0..steps)
                .map(|i| {
                    let a = i as f64 * 2.0 * PI / steps as f64;
                    [cx + a.cos() * rx, cy + a.sin() * ry]
                })
                .collect();
            output.mark(SmartMark::Path {
                points,
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Chevron => {
            let tip = (rect.width * 0.22).min(rect.height * 0.38).max(4.0);
            let x0 = rect.x;
            let x1 = rect.x + rect.width;
            let y0 = rect.y;
            let ym = rect.y + rect.height * 0.5;
            let y1 = rect.y + rect.height;
            let points = if reverse {
                vec![
                    [x1, y0],
                    [x0 + tip, y0],
                    [x0, ym],
                    [x0 + tip, y1],
                    [x1, y1],
                    [x1 - tip, ym],
                ]
            } else {
                vec![
                    [x0, y0],
                    [x1 - tip, y0],
                    [x1, ym],
                    [x1 - tip, y1],
                    [x0, y1],
                    [x0 + tip, ym],
                ]
            };
            output.mark(SmartMark::Path {
                points,
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Arrow => {
            let head = (rect.width * 0.26).min(rect.height * 0.5).max(6.0);
            let neck = rect.height * 0.22;
            let x0 = rect.x;
            let x1 = rect.x + rect.width;
            let y0 = rect.y;
            let ym = rect.y + rect.height * 0.5;
            let y1 = rect.y + rect.height;
            let points = if reverse {
                vec![
                    [x1, y0 + neck],
                    [x0 + head, y0 + neck],
                    [x0 + head, y0],
                    [x0, ym],
                    [x0 + head, y1],
                    [x0 + head, y1 - neck],
                    [x1, y1 - neck],
                ]
            } else {
                vec![
                    [x0, y0 + neck],
                    [x1 - head, y0 + neck],
                    [x1 - head, y0],
                    [x1, ym],
                    [x1 - head, y1],
                    [x1 - head, y1 - neck],
                    [x0, y1 - neck],
                ]
            };
            output.mark(SmartMark::Path {
                points,
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Hexagon => {
            let cut = (rect.width * 0.2).min(rect.height * 0.42);
            let x0 = rect.x;
            let x1 = rect.x + rect.width;
            let y0 = rect.y;
            let ym = rect.y + rect.height * 0.5;
            let y1 = rect.y + rect.height;
            output.mark(SmartMark::Path {
                points: vec![
                    [x0 + cut, y0],
                    [x1 - cut, y0],
                    [x1, ym],
                    [x1 - cut, y1],
                    [x0 + cut, y1],
                    [x0, ym],
                ],
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Trapezoid => {
            let cut = rect.width * 0.14;
            let x0 = rect.x;
            let x1 = rect.x + rect.width;
            let y0 = rect.y;
            let y1 = rect.y + rect.height;
            output.mark(SmartMark::Path {
                points: vec![[x0 + cut, y0], [x1 - cut, y0], [x1, y1], [x0, y1]],
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
        DiagramNodeShape::Diamond => {
            let xm = rect.x + rect.width * 0.5;
            let ym = rect.y + rect.height * 0.5;
            output.mark(SmartMark::Path {
                points: vec![
                    [xm, rect.y],
                    [rect.x + rect.width, ym],
                    [xm, rect.y + rect.height],
                    [rect.x, ym],
                ],
                closed: true,
                fill: Some(fill),
                stroke,
                series,
            })
        }
    }
}

fn rounded_rect_points(rect: SceneRect, radius: f64) -> Vec<[f64; 2]> {
    let r = radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.0);
    if r <= 0.5 {
        return vec![
            [rect.x, rect.y],
            [rect.x + rect.width, rect.y],
            [rect.x + rect.width, rect.y + rect.height],
            [rect.x, rect.y + rect.height],
        ];
    }
    let corners = [
        (rect.x + rect.width - r, rect.y + r, -PI * 0.5, 0.0),
        (
            rect.x + rect.width - r,
            rect.y + rect.height - r,
            0.0,
            PI * 0.5,
        ),
        (rect.x + r, rect.y + rect.height - r, PI * 0.5, PI),
        (rect.x + r, rect.y + r, PI, PI * 1.5),
    ];
    let mut pts = Vec::with_capacity(20);
    for (cx, cy, a0, a1) in corners {
        for step in 0..=4 {
            let a = a0 + (a1 - a0) * (step as f64 / 4.0);
            pts.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
    }
    pts
}

fn emit_connector_line(
    start: [f64; 2],
    end: [f64; 2],
    kind: DiagramConnector,
    color: Color,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let series = SeriesKey::Row(crate::data_table::RowId(1));
    output.mark(SmartMark::Path {
        points: vec![start, end],
        closed: false,
        fill: None,
        stroke: color,
        series,
    })?;
    if matches!(kind, DiagramConnector::Arrow | DiagramConnector::BiArrow) {
        emit_arrowhead(start, end, color, series, output)?;
    }
    if kind == DiagramConnector::BiArrow {
        emit_arrowhead(end, start, color, series, output)?;
    }
    Ok(())
}

fn emit_arrowhead(
    from: [f64; 2],
    tip: [f64; 2],
    color: Color,
    series: SeriesKey,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    let dx = tip[0] - from[0];
    let dy = tip[1] - from[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return Ok(());
    }
    let ux = dx / len;
    let uy = dy / len;
    let size = 6.5_f64.min(len * 0.5);
    let px = -uy * size * 0.55;
    let py = ux * size * 0.55;
    let base = [tip[0] - ux * size, tip[1] - uy * size];
    output.mark(SmartMark::Path {
        points: vec![
            tip,
            [base[0] + px, base[1] + py],
            [base[0] - px, base[1] - py],
        ],
        closed: true,
        fill: Some(color),
        stroke: color,
        series,
    })
}

fn emit_arc_connector(
    center: [f64; 2],
    radius: f64,
    start_a: f64,
    end_a: f64,
    kind: DiagramConnector,
    color: Color,
    output: &mut OutputBuilder<'_>,
) -> Result<(), BuildFailure> {
    if kind == DiagramConnector::None {
        return Ok(());
    }
    let steps = 10usize;
    let points: Vec<[f64; 2]> = (0..=steps)
        .map(|i| {
            let a = start_a + (end_a - start_a) * (i as f64 / steps as f64);
            [center[0] + a.cos() * radius, center[1] + a.sin() * radius]
        })
        .collect();
    let series = SeriesKey::Row(crate::data_table::RowId(1));
    output.mark(SmartMark::Path {
        points: points.clone(),
        closed: false,
        fill: None,
        stroke: color,
        series,
    })?;
    if matches!(kind, DiagramConnector::ArcArrow | DiagramConnector::BiArrow) && points.len() >= 2 {
        emit_arrowhead(
            points[points.len() - 2],
            points[points.len() - 1],
            color,
            series,
            output,
        )?;
    }
    if kind == DiagramConnector::BiArrow && points.len() >= 2 {
        emit_arrowhead(points[1], points[0], color, series, output)?;
    }
    Ok(())
}

fn emit_title_and_body(
    title: &str,
    body: &str,
    bounds: SceneRect,
    text_color: Color,
    output: &mut OutputBuilder<'_>,
) -> Result<SceneRect, BuildFailure> {
    if body.is_empty() || bounds.height < 34.0 {
        output.text_colored(title, bounds, SmartTextRole::NodeTitle, Some(text_color))?;
        return Ok(bounds);
    }
    let title_h = (bounds.height * 0.48).clamp(14.0, 26.0);
    let title_rect = SceneRect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: title_h,
    };
    let body_rect = SceneRect {
        x: bounds.x,
        y: bounds.y + title_h,
        width: bounds.width,
        height: (bounds.height - title_h).max(12.0),
    };
    output.text_colored(
        title,
        title_rect,
        SmartTextRole::NodeTitle,
        Some(text_color),
    )?;
    output.text_colored(body, body_rect, SmartTextRole::NodeBody, Some(text_color))?;
    Ok(title_rect)
}

fn inset(rect: SceneRect, margin: f64) -> SceneRect {
    let m = margin.min(rect.width * 0.25).min(rect.height * 0.25);
    SceneRect {
        x: rect.x + m,
        y: rect.y + m,
        width: (rect.width - m * 2.0).max(8.0),
        height: (rect.height - m * 2.0).max(8.0),
    }
}

fn initials_of(title: &str) -> String {
    let chars: String = title
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    if chars.is_empty() {
        "?".into()
    } else {
        chars.to_uppercase()
    }
}

fn format_compact_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

fn is_dark(color: Color) -> bool {
    (0.2126 * f64::from(color.r) + 0.7152 * f64::from(color.g) + 0.0722 * f64::from(color.b))
        < 128.0
}

fn darken(color: Color, amount: f64) -> Color {
    let f = (1.0 - amount).clamp(0.0, 1.0);
    Color::rgba(
        (f64::from(color.r) * f).round() as u8,
        (f64::from(color.g) * f).round() as u8,
        (f64::from(color.b) * f).round() as u8,
        color.a,
    )
}

fn lighten(color: Color, amount: f64) -> Color {
    let f = amount.clamp(0.0, 1.0);
    Color::rgba(
        (f64::from(color.r) + (255.0 - f64::from(color.r)) * f).round() as u8,
        (f64::from(color.g) + (255.0 - f64::from(color.g)) * f).round() as u8,
        (f64::from(color.b) + (255.0 - f64::from(color.b)) * f).round() as u8,
        color.a,
    )
}
