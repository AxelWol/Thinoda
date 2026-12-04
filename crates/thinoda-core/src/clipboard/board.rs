//! A self-contained, internal clipboard for mixed board selections.
//!
//! The OS clipboard still receives plain text. The private fragment is a small
//! rootless sheet, with a new empty anchor rather than the source sheet's root.

use super::{ClipboardPayload, MAX_TOPIC_CLIPBOARD_DEPTH, resolve_paste, same_normalized};
use crate::board::{
    BoardMember, CanvasGroupId, CanvasObjectId, CanvasObjectKind, Endpoint, MAX_CANVAS_OBJECTS,
    SheetRootMode,
};
use crate::data_table::{ColumnId, DataTableId, DataTableRecord, RowId};
use crate::drawio_passthrough::DrawioCellPassthrough;
use crate::geometry::{Rect, Vec2};
use crate::layout::{ApproxMeasure, Layout, layout_sheet};
use crate::model::{Sheet, Subtree, Topic, TopicId, valid_position};
use crate::scene::{SceneGeometry, SceneId, build_scene, topic_anchor_rect};
use crate::schedule::Weekday;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Write};

const BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-1\n";
const INLINE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-2\n";
const WAYPOINT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-3\n";
const MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-4\n";
const EXTENDED_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-5\n";
const SIZED_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-6\n";
const FILLED_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-7\n";
const DIAMOND_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-8\n";
const OVAL_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-9\n";
const HALF_CIRCLE_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-10\n";
const BAR_MARKER_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-11\n";
const ROUNDING_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-12\n";
const RECTANGLE_SIDES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-13\n";
const DOUBLE_ELLIPSE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-14\n";
const FIXED_PORT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-15\n";
const DRAWIO_ROUNDING_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-16\n";
const FINAL_STATE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-17\n";
const SANKEY_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-18\n";
const STENCIL_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-19\n";
const SCENE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-20\n";
const PINNED_STENCIL_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-20\n";
const CLOSED_STENCIL_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-21\n";
const SCENE_STENCIL_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-22\n";
const COLLAPSE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-23\n";
const LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-24\n";
const FILL_LAST_LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-25\n";
const GROW_PARENT_LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-26\n";
const FIT_PARENT_LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-27\n";
const DISTRIBUTE_LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-28\n";
const CROSS_AXIS_FILL_LAYOUT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-29\n";
const DRAWIO_PASSTHROUGH_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-30\n";
const MARKER_LIBRARY_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-31\n";
const LINE_JUMPS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-32\n";
const EDGE_ROUTES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-33\n";
const SEGMENT_ROUTES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-34\n";
const EDGE_SHAPES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-35\n";
const CONNECTOR_LABELS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-36\n";
const OBJECT_DATA_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-37\n";
const LAYERS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-38\n";
const TABLES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-39\n";
const SHAPE_STYLES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-40\n";
const LABEL_STYLES_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-41\n";
const RICH_LABELS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-42\n";
const RICH_CONNECTOR_LABELS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-43\n";
const RICH_EXTRA_CONNECTOR_LABELS_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-44\n";
const CARD_BASELINE_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-45\n";
const SMART_OBJECT_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-46\n";
const MARKUP_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-47\n";
const SMART_DIAGRAM_BOARD_PREFIX: &str = "THINODA-BOARD-CLIPBOARD-48\n";
/// Maximum size of the serialized internal board payload, including its prefix.
pub const MAX_BOARD_CLIPBOARD_BYTES: usize = 16 * 1024 * 1024;
const MAX_BOARD_CLIPBOARD_TOPICS: usize = MAX_CANVAS_OBJECTS;

/// Mixed board content and the plain text to write to the OS clipboard.
///
/// The fragment owns only the selection, its recursively owned summary trees,
/// and resources used by those topics. It never contains the source sheet's
/// hidden anchor. Use [`paste_board_selection`] rather than inserting the
/// fragment directly; all IDs and references must be reassigned on paste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardClipboardPayload {
    pub text: String,
    fragment: Sheet,
}

impl BoardClipboardPayload {
    /// Inert HTML projection of the markup labels and titles in this payload,
    /// for other applications' rich paste. `None` without markup.
    pub fn markup_html(&self) -> Option<String> {
        let mut html = String::new();
        let mut push = |source: &str, profile| {
            html.push_str("<p>");
            html.push_str(&crate::markup::parse(source, profile).html_projection());
            html.push_str("</p>");
        };
        for topic in self.fragment.topics.values() {
            if let Some(syntax) = topic
                .title_syntax
                .as_ref()
                .filter(|syntax| syntax.validate().is_ok())
            {
                push(&topic.title, syntax.profile);
            }
        }
        for object in &self.fragment.canvas.objects {
            if let Some(syntax) = object
                .label_syntax
                .as_ref()
                .filter(|syntax| syntax.validate().is_ok())
            {
                push(object.label(), syntax.profile);
            }
        }
        (!html.is_empty()).then_some(html)
    }

    fn prefix(&self) -> &'static str {
        if self.fragment.has_v2_smart_views() {
            SMART_DIAGRAM_BOARD_PREFIX
        } else if self.fragment.has_text_markup() {
            MARKUP_BOARD_PREFIX
        } else if self.fragment.has_smart_objects() {
            SMART_OBJECT_BOARD_PREFIX
        } else if self.fragment.has_card_baseline_overrides() {
            CARD_BASELINE_BOARD_PREFIX
        } else if self.fragment.has_rich_extra_connector_labels() {
            RICH_EXTRA_CONNECTOR_LABELS_BOARD_PREFIX
        } else if self.fragment.has_rich_connector_labels() {
            RICH_CONNECTOR_LABELS_BOARD_PREFIX
        } else if self.fragment.has_rich_labels() {
            RICH_LABELS_BOARD_PREFIX
        } else if self.fragment.has_label_styles() {
            LABEL_STYLES_BOARD_PREFIX
        } else if self.fragment.has_shape_styles() {
            SHAPE_STYLES_BOARD_PREFIX
        } else if self.fragment.has_tables() {
            TABLES_BOARD_PREFIX
        } else if self.fragment.has_layers() {
            LAYERS_BOARD_PREFIX
        } else if self.fragment.has_object_data() {
            OBJECT_DATA_BOARD_PREFIX
        } else if self.fragment.has_connector_labels() {
            CONNECTOR_LABELS_BOARD_PREFIX
        } else if self.fragment.has_connector_edge_shapes() {
            EDGE_SHAPES_BOARD_PREFIX
        } else if self.fragment.has_drawio_segment_routes() {
            SEGMENT_ROUTES_BOARD_PREFIX
        } else if self.fragment.has_drawio_edge_routes() {
            EDGE_ROUTES_BOARD_PREFIX
        } else if self.fragment.has_connector_line_jumps() {
            LINE_JUMPS_BOARD_PREFIX
        } else if self.fragment.has_library_connector_markers() {
            MARKER_LIBRARY_BOARD_PREFIX
        } else if self.fragment.has_drawio_passthrough() {
            DRAWIO_PASSTHROUGH_BOARD_PREFIX
        } else if self.fragment.has_scene_cross_axis_fill() {
            CROSS_AXIS_FILL_LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_distribute_resize() {
            DISTRIBUTE_LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_fit_parent_resize() {
            FIT_PARENT_LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_grow_parent_resize() {
            GROW_PARENT_LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_fill_last_resize() {
            FILL_LAST_LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_layout_policies() {
            LAYOUT_BOARD_PREFIX
        } else if self.fragment.has_scene_collapse() {
            COLLAPSE_BOARD_PREFIX
        } else if self.fragment.has_scene_hierarchy()
            && (self.fragment.has_stencil_definition_hashes()
                || self.fragment.has_stencil_definition_closures())
        {
            SCENE_STENCIL_BOARD_PREFIX
        } else if self.fragment.has_scene_hierarchy() {
            SCENE_BOARD_PREFIX
        } else if self.fragment.has_stencil_definition_closures() {
            CLOSED_STENCIL_BOARD_PREFIX
        } else if self.fragment.has_stencil_definition_hashes() {
            PINNED_STENCIL_BOARD_PREFIX
        } else if self.fragment.has_stencils() {
            STENCIL_BOARD_PREFIX
        } else if self.fragment.has_sankey() {
            SANKEY_BOARD_PREFIX
        } else if self.fragment.has_final_states() {
            FINAL_STATE_BOARD_PREFIX
        } else if self.fragment.has_drawio_rectangle_rounding() {
            DRAWIO_ROUNDING_BOARD_PREFIX
        } else if self.fragment.has_fixed_connector_ports() {
            FIXED_PORT_BOARD_PREFIX
        } else if self.fragment.has_double_ellipses() {
            DOUBLE_ELLIPSE_BOARD_PREFIX
        } else if self.fragment.has_rectangle_sides() {
            RECTANGLE_SIDES_BOARD_PREFIX
        } else if self.fragment.has_shape_rounding() {
            ROUNDING_BOARD_PREFIX
        } else if self.fragment.has_bar_connector_markers() {
            BAR_MARKER_BOARD_PREFIX
        } else if self.fragment.has_half_circle_connector_markers() {
            HALF_CIRCLE_MARKER_BOARD_PREFIX
        } else if self.fragment.has_oval_connector_markers() {
            OVAL_MARKER_BOARD_PREFIX
        } else if self.fragment.has_diamond_connector_markers() {
            DIAMOND_MARKER_BOARD_PREFIX
        } else if self.fragment.has_connector_marker_fills() {
            FILLED_MARKER_BOARD_PREFIX
        } else if self.fragment.has_connector_marker_sizes() {
            SIZED_MARKER_BOARD_PREFIX
        } else if self.fragment.has_extended_connector_markers() {
            EXTENDED_MARKER_BOARD_PREFIX
        } else if self.fragment.has_connector_markers() {
            MARKER_BOARD_PREFIX
        } else if self.fragment.has_connector_waypoints() {
            WAYPOINT_BOARD_PREFIX
        } else if self.fragment.has_inline_text() {
            INLINE_BOARD_PREFIX
        } else {
            BOARD_PREFIX
        }
    }

    /// Source topic roots after deduplication and group expansion. Useful when
    /// preparing a cut; the caller must still check locks before deleting.
    pub fn source_topic_roots(&self) -> &[TopicId] {
        &self.fragment.floating
    }

    /// Source topics, including descendants and summary topics.
    pub fn source_topic_ids(&self) -> impl Iterator<Item = TopicId> + '_ {
        self.fragment
            .topics
            .keys()
            .copied()
            .filter(|id| *id != self.fragment.root)
    }

    /// Source objects after group expansion, in their original paint order.
    pub fn source_object_ids(&self) -> impl Iterator<Item = CanvasObjectId> + '_ {
        self.fragment.canvas.objects.iter().map(|object| object.id)
    }

    /// Bounds of the copied content, measured with the approximate layout.
    ///
    /// Calculate these from the fragment rather than its source: source-only
    /// frames and clipping are not copied. The payload must be validated first.
    /// Returns `None` if the fragment has no measurable scene items; a valid
    /// clipboard payload does not necessarily have measurable bounds.
    pub fn content_bounds(&self) -> Option<Rect> {
        let layout = layout_sheet(&self.fragment, &ApproxMeasure, false);
        build_scene(&self.fragment, &layout)
            .items
            .into_iter()
            .filter(|item| !matches!(item.id, SceneId::Topic(id) if self.fragment.is_anchor(id)))
            .filter_map(|item| item.visible_bounds())
            .reduce(|a, b| a.union(&b))
    }

    /// Validates the current payload, including any changes to its public text.
    pub fn validate(&self) -> Result<(), String> {
        if self.text.trim().is_empty() {
            return Err("board clipboard text must not be empty".into());
        }
        if self.text.len() > MAX_BOARD_CLIPBOARD_BYTES {
            return Err("board clipboard payload exceeds 16 MiB".into());
        }
        let sheet = &self.fragment;
        if sheet.has_drawio_topic_source_ids() {
            return Err("board clipboard cannot carry draw.io topic source IDs".into());
        }
        if sheet.has_drawio_group_source_ids() {
            return Err("board clipboard cannot carry draw.io group source IDs".into());
        }
        if sheet.topics.len() > MAX_BOARD_CLIPBOARD_TOPICS + 1 {
            return Err(format!(
                "board clipboard exceeds {MAX_BOARD_CLIPBOARD_TOPICS} topics"
            ));
        }
        if sheet.floating.len() > sheet.topics.len() || sheet.summaries.len() > sheet.topics.len() {
            return Err("invalid board clipboard topic ownership".into());
        }
        if sheet.root_mode != SheetRootMode::Hidden
            || sheet.fim.is_some()
            || !sheet.title.is_empty()
            || !sheet.zones.is_empty()
            || !sheet.presentation.slides.is_empty()
            || !sheet.board.is_default()
        {
            return Err("invalid board clipboard fragment".into());
        }
        if sheet.topic(sheet.root) != Some(&Topic::new(sheet.root, "")) {
            return Err("board clipboard anchor must be empty".into());
        }
        if sheet.floating.is_empty() && sheet.canvas.objects.is_empty() {
            return Err("board clipboard selection is empty".into());
        }

        // Check the ownership graph independently of Sheet::validate. In
        // particular, summary topics are detached roots, and repeated roots or
        // summary cycles must not be allowed to mask an unreachable topic.
        let mut summary_children: HashMap<TopicId, Vec<TopicId>> = HashMap::new();
        let mut summary_ids = HashSet::new();
        for summary in &sheet.summaries {
            if !summary_ids.insert(summary.id) {
                return Err("duplicate board clipboard summary ID".into());
            }
            summary_children
                .entry(summary.parent)
                .or_default()
                .push(summary.topic);
        }
        let mut visited = HashSet::new();
        let mut pending: Vec<_> = sheet.floating.iter().map(|id| (*id, 0usize)).collect();
        while let Some((id, depth)) = pending.pop() {
            if depth > MAX_TOPIC_CLIPBOARD_DEPTH {
                return Err(format!(
                    "board clipboard topic depth exceeds {MAX_TOPIC_CLIPBOARD_DEPTH}"
                ));
            }
            if id == sheet.root || !visited.insert(id) {
                return Err("invalid or repeated board clipboard topic ownership".into());
            }
            let topic = sheet
                .topic(id)
                .ok_or_else(|| format!("board clipboard topic {id} is missing"))?;
            if topic
                .position
                .is_some_and(|position| !valid_position(position))
            {
                return Err(format!(
                    "board clipboard topic {id} has an invalid position"
                ));
            }
            pending.extend(topic.children.iter().map(|child| (*child, depth + 1)));
            if let Some(summaries) = summary_children.get(&id) {
                pending.extend(summaries.iter().map(|child| (*child, depth + 1)));
            }
        }
        if visited.len() + 1 != sheet.topics.len() {
            return Err("board clipboard contains unowned topics".into());
        }
        if sheet.floating.iter().any(|id| {
            sheet
                .topic(*id)
                .and_then(|topic| topic.position)
                .is_none_or(|position| !valid_position(position))
        }) {
            return Err("board clipboard floating topic has no valid position".into());
        }
        if has_duplicates(
            sheet
                .relationships
                .iter()
                .map(|relationship| relationship.id),
        ) || has_duplicates(sheet.boundaries.iter().map(|boundary| boundary.id))
        {
            return Err("duplicate board clipboard annotation ID".into());
        }

        // Bound serialized input before the more expensive model validation.
        let mut counter = SizeCounter::new(MAX_BOARD_CLIPBOARD_BYTES - self.prefix().len());
        if let Err(error) = serde_json::to_writer(&mut counter, self) {
            if counter.exceeded {
                return Err("board clipboard payload exceeds 16 MiB".into());
            }
            return Err(error.to_string());
        }
        sheet.validate()
    }
}

fn has_duplicates<T: Eq + std::hash::Hash>(values: impl Iterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    values.into_iter().any(|value| !seen.insert(value))
}

struct SizeCounter {
    bytes: usize,
    limit: usize,
    exceeded: bool,
}

impl SizeCounter {
    fn new(limit: usize) -> Self {
        Self {
            bytes: 0,
            limit,
            exceeded: false,
        }
    }
}

impl Write for SizeCounter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes) {
            self.exceeded = true;
            return Err(io::Error::other("board clipboard size limit"));
        }
        self.bytes += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Optional versioned encoding for storing/transferring the internal payload.
/// Normal OS text clipboard operations should use [`BoardClipboardPayload::text`].
pub fn encode_board_payload(payload: &BoardClipboardPayload) -> Result<String, String> {
    payload.validate()?;
    let json = serde_json::to_string(payload).map_err(|error| error.to_string())?;
    Ok(format!("{}{json}", payload.prefix()))
}

/// Decodes and validates a versioned board payload. Both LF and Windows CRLF
/// after the prefix are accepted; legacy topic/sheet payloads are not changed.
pub fn decode_board_payload(text: &str) -> Result<BoardClipboardPayload, String> {
    if text.len() > MAX_BOARD_CLIPBOARD_BYTES {
        return Err("board clipboard payload exceeds 16 MiB".into());
    }
    let (version, json) = text
        .strip_prefix(SMART_DIAGRAM_BOARD_PREFIX)
        .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-48\r\n"))
        .map(|json| (48, json))
        .or_else(|| {
            text.strip_prefix(MARKUP_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-47\r\n"))
                .map(|json| (47, json))
        })
        .or_else(|| {
            text.strip_prefix(SMART_OBJECT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-46\r\n"))
                .map(|json| (46, json))
        })
        .or_else(|| {
            text.strip_prefix(CARD_BASELINE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-45\r\n"))
                .map(|json| (45, json))
        })
        .or_else(|| {
            text.strip_prefix(RICH_EXTRA_CONNECTOR_LABELS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-44\r\n"))
                .map(|json| (44, json))
        })
        .or_else(|| {
            text.strip_prefix(RICH_CONNECTOR_LABELS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-43\r\n"))
                .map(|json| (43, json))
        })
        .or_else(|| {
            text.strip_prefix(RICH_LABELS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-42\r\n"))
                .map(|json| (42, json))
        })
        .or_else(|| {
            text.strip_prefix(LABEL_STYLES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-41\r\n"))
                .map(|json| (41, json))
        })
        .or_else(|| {
            text.strip_prefix(SHAPE_STYLES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-40\r\n"))
                .map(|json| (40, json))
        })
        .or_else(|| {
            text.strip_prefix(TABLES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-39\r\n"))
                .map(|json| (39, json))
        })
        .or_else(|| {
            text.strip_prefix(LAYERS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-38\r\n"))
                .map(|json| (38, json))
        })
        .or_else(|| {
            text.strip_prefix(OBJECT_DATA_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-37\r\n"))
                .map(|json| (37, json))
        })
        .or_else(|| {
            text.strip_prefix(CONNECTOR_LABELS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-36\r\n"))
                .map(|json| (36, json))
        })
        .or_else(|| {
            text.strip_prefix(EDGE_SHAPES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-35\r\n"))
                .map(|json| (35, json))
        })
        .or_else(|| {
            text.strip_prefix(SEGMENT_ROUTES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-34\r\n"))
                .map(|json| (34, json))
        })
        .or_else(|| {
            text.strip_prefix(EDGE_ROUTES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-33\r\n"))
                .map(|json| (33, json))
        })
        .or_else(|| {
            text.strip_prefix(LINE_JUMPS_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-32\r\n"))
                .map(|json| (32, json))
        })
        .or_else(|| {
            text.strip_prefix(MARKER_LIBRARY_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-31\r\n"))
                .map(|json| (31, json))
        })
        .or_else(|| {
            text.strip_prefix(DRAWIO_PASSTHROUGH_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-30\r\n"))
                .map(|json| (30, json))
        })
        .or_else(|| {
            text.strip_prefix(CROSS_AXIS_FILL_LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-29\r\n"))
                .map(|json| (29, json))
        })
        .or_else(|| {
            text.strip_prefix(DISTRIBUTE_LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-28\r\n"))
                .map(|json| (28, json))
        })
        .or_else(|| {
            text.strip_prefix(FIT_PARENT_LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-27\r\n"))
                .map(|json| (27, json))
        })
        .or_else(|| {
            text.strip_prefix(GROW_PARENT_LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-26\r\n"))
                .map(|json| (26, json))
        })
        .or_else(|| {
            text.strip_prefix(FILL_LAST_LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-25\r\n"))
                .map(|json| (25, json))
        })
        .or_else(|| {
            text.strip_prefix(LAYOUT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-24\r\n"))
                .map(|json| (24, json))
        })
        .or_else(|| {
            text.strip_prefix(COLLAPSE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-23\r\n"))
                .map(|json| (23, json))
        })
        .or_else(|| {
            text.strip_prefix(SCENE_STENCIL_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-22\r\n"))
                .map(|json| (22, json))
        })
        .or_else(|| {
            text.strip_prefix(CLOSED_STENCIL_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-21\r\n"))
                .map(|json| (21, json))
        })
        .or_else(|| {
            text.strip_prefix(SCENE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix(PINNED_STENCIL_BOARD_PREFIX))
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-20\r\n"))
                .map(|json| (20, json))
        })
        .or_else(|| {
            text.strip_prefix(STENCIL_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-19\r\n"))
                .map(|json| (19, json))
        })
        .or_else(|| {
            text.strip_prefix(SANKEY_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-18\r\n"))
                .map(|json| (18, json))
        })
        .or_else(|| {
            text.strip_prefix(FINAL_STATE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-17\r\n"))
                .map(|json| (17, json))
        })
        .or_else(|| {
            text.strip_prefix(DRAWIO_ROUNDING_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-16\r\n"))
                .map(|json| (16, json))
        })
        .or_else(|| {
            text.strip_prefix(FIXED_PORT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-15\r\n"))
                .map(|json| (15, json))
        })
        .or_else(|| {
            text.strip_prefix(DOUBLE_ELLIPSE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-14\r\n"))
                .map(|json| (14, json))
        })
        .or_else(|| {
            text.strip_prefix(RECTANGLE_SIDES_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-13\r\n"))
                .map(|json| (13, json))
        })
        .or_else(|| {
            text.strip_prefix(ROUNDING_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-12\r\n"))
                .map(|json| (12, json))
        })
        .or_else(|| {
            text.strip_prefix(BAR_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-11\r\n"))
                .map(|json| (11, json))
        })
        .or_else(|| {
            text.strip_prefix(HALF_CIRCLE_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-10\r\n"))
                .map(|json| (10, json))
        })
        .or_else(|| {
            text.strip_prefix(OVAL_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-9\r\n"))
                .map(|json| (9, json))
        })
        .or_else(|| {
            text.strip_prefix(DIAMOND_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-8\r\n"))
                .map(|json| (8, json))
        })
        .or_else(|| {
            text.strip_prefix(FILLED_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-7\r\n"))
                .map(|json| (7, json))
        })
        .or_else(|| {
            text.strip_prefix(SIZED_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-6\r\n"))
                .map(|json| (6, json))
        })
        .or_else(|| {
            text.strip_prefix(EXTENDED_MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-5\r\n"))
                .map(|json| (5, json))
        })
        .or_else(|| {
            text.strip_prefix(MARKER_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-4\r\n"))
                .map(|json| (4, json))
        })
        .or_else(|| {
            text.strip_prefix(WAYPOINT_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-3\r\n"))
                .map(|json| (3, json))
        })
        .or_else(|| {
            text.strip_prefix(INLINE_BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-2\r\n"))
                .map(|json| (2, json))
        })
        .or_else(|| {
            text.strip_prefix(BOARD_PREFIX)
                .or_else(|| text.strip_prefix("THINODA-BOARD-CLIPBOARD-1\r\n"))
                .map(|json| (1, json))
        })
        .ok_or("clipboard does not contain a supported Thinoda board selection")?;
    let mut payload: BoardClipboardPayload =
        serde_json::from_str(json).map_err(|error| error.to_string())?;
    if version < 48 && payload.fragment.has_v2_smart_views() {
        return Err("SmartArt diagrams require board clipboard version 48".into());
    }
    if version < 47 && payload.fragment.has_text_markup() {
        return Err("markup syntax requires board clipboard version 47".into());
    }
    if version < 46 && payload.fragment.has_smart_objects() {
        return Err("Smart Objects require board clipboard version 46".into());
    }
    if version < 45 && payload.fragment.has_card_baseline_overrides() {
        return Err("card baseline overrides require board clipboard version 45".into());
    }
    if version < 44 && payload.fragment.has_rich_extra_connector_labels() {
        return Err("rich extra connector labels require board clipboard version 44".into());
    }
    if version < 30 && payload.fragment.has_drawio_passthrough() {
        return Err("draw.io passthrough requires board clipboard version 30".into());
    }
    if version < 43 && payload.fragment.has_rich_connector_labels() {
        return Err("rich connector labels require board clipboard version 43".into());
    }
    if version < 42 && payload.fragment.has_rich_labels() {
        return Err("rich labels require board clipboard version 42".into());
    }
    if version < 41 && payload.fragment.has_label_styles() {
        return Err("label styles require board clipboard version 41".into());
    }
    if version < 40 && payload.fragment.has_shape_styles() {
        return Err("shape styles require board clipboard version 40".into());
    }
    if version < 39 && payload.fragment.has_tables() {
        return Err("tables require board clipboard version 39".into());
    }
    if version < 38 && payload.fragment.has_layers() {
        return Err("layers require board clipboard version 38".into());
    }
    if version < 37 && payload.fragment.has_object_data() {
        return Err("object data requires board clipboard version 37".into());
    }
    if version < 36 && payload.fragment.has_connector_labels() {
        return Err("connector labels require board clipboard version 36".into());
    }
    if version < 35 && payload.fragment.has_connector_edge_shapes() {
        return Err("connector edge shapes require board clipboard version 35".into());
    }
    if version < 34 && payload.fragment.has_drawio_segment_routes() {
        return Err("draw.io segment routes require board clipboard version 34".into());
    }
    if version < 33 && payload.fragment.has_drawio_edge_routes() {
        return Err("draw.io edge routes require board clipboard version 33".into());
    }
    if version < 32 && payload.fragment.has_connector_line_jumps() {
        return Err("connector line jumps require board clipboard version 32".into());
    }
    if version < 31 && payload.fragment.has_library_connector_markers() {
        return Err("draw.io library connector markers require board clipboard version 31".into());
    }
    if version < 25 && payload.fragment.has_scene_fill_last_resize() {
        return Err("fill-last stack resizing requires board clipboard version 25".into());
    }
    if version < 26 && payload.fragment.has_scene_grow_parent_resize() {
        return Err("grow-parent stack resizing requires board clipboard version 26".into());
    }
    if version < 27 && payload.fragment.has_scene_fit_parent_resize() {
        return Err("fit-parent stack resizing requires board clipboard version 27".into());
    }
    if version < 28 && payload.fragment.has_scene_distribute_resize() {
        return Err("distributed stack spacing requires board clipboard version 28".into());
    }
    if version < 29 && payload.fragment.has_scene_cross_axis_fill() {
        return Err("cross-axis stack fill requires board clipboard version 29".into());
    }
    if version < 23 && payload.fragment.has_scene_collapse() {
        return Err("collapsed containers require board clipboard version 23".into());
    }
    if version < 21 && payload.fragment.has_stencil_definition_closures() {
        return Err("stencil definition closures require board clipboard version 21".into());
    }
    if version < 20 && payload.fragment.has_stencil_definition_hashes() {
        return Err("pinned stencil definitions require board clipboard version 20".into());
    }
    if version < 4 && payload.fragment.has_connector_markers() {
        return Err("connector markers require board clipboard version 4".into());
    }
    if version < 5 && payload.fragment.has_extended_connector_markers() {
        return Err("classic and thin connector markers require board clipboard version 5".into());
    }
    if version < 6 && payload.fragment.has_connector_marker_sizes() {
        return Err("connector marker sizes require board clipboard version 6".into());
    }
    if version < 7 && payload.fragment.has_connector_marker_fills() {
        return Err("connector marker fills require board clipboard version 7".into());
    }
    if version < 8 && payload.fragment.has_diamond_connector_markers() {
        return Err("diamond connector markers require board clipboard version 8".into());
    }
    if version < 9 && payload.fragment.has_oval_connector_markers() {
        return Err("oval connector markers require board clipboard version 9".into());
    }
    if version < 10 && payload.fragment.has_half_circle_connector_markers() {
        return Err("half-circle connector markers require board clipboard version 10".into());
    }
    if version < 11 && payload.fragment.has_bar_connector_markers() {
        return Err("bar connector markers require board clipboard version 11".into());
    }
    if version < 12 && payload.fragment.has_shape_rounding() {
        return Err("shape rounding requires board clipboard version 12".into());
    }
    if version < 13 && payload.fragment.has_rectangle_sides() {
        return Err("rectangle outline sides require board clipboard version 13".into());
    }
    if version < 14 && payload.fragment.has_double_ellipses() {
        return Err("double ellipses require board clipboard version 14".into());
    }
    if version < 15 && payload.fragment.has_fixed_connector_ports() {
        return Err("fixed connector ports require board clipboard version 15".into());
    }
    if version < 16 && payload.fragment.has_drawio_rectangle_rounding() {
        return Err(
            "standard draw.io rectangle rounding requires board clipboard version 16".into(),
        );
    }
    if version < 20 && payload.fragment.has_scene_hierarchy() {
        return Err("scene hierarchy requires board clipboard version 20".into());
    }
    if version < 24 && payload.fragment.has_scene_layout_policies() {
        return Err("scene layout policies require board clipboard version 24".into());
    }
    if version < 19 && payload.fragment.has_stencils() {
        return Err("stencil shapes require board clipboard version 19".into());
    }
    if version < 18 && payload.fragment.has_sankey() {
        return Err("Sankey flows require a Sankey-aware board clipboard".into());
    }
    if version < 17 && payload.fragment.has_final_states() {
        return Err("final states require board clipboard version 17".into());
    }
    if version < 3 && payload.fragment.has_connector_waypoints() {
        return Err("connector waypoints require board clipboard version 3".into());
    }
    if version < 2 && payload.fragment.has_inline_text() {
        return Err("inline card text requires board clipboard version 2".into());
    }
    payload.fragment.hydrate_stencil_packages()?;
    payload.validate()?;
    Ok(payload)
}

/// The result of resolving the internal clipboard against OS text.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedBoardPaste<'a> {
    Board(&'a BoardClipboardPayload),
    /// Legacy subtrees or arbitrary OS text, resolved exactly as before.
    Topics(Vec<Subtree>),
}

/// Prefer board content only while its OS text still matches; otherwise use
/// the existing topic/text resolver. With no OS text, use the internal board
/// payload if present, just as the legacy resolver does for topic payloads.
///
/// Text equality is only a clipboard-ownership heuristic: identical text from
/// another application is indistinguishable. A host should keep one shared
/// internal clipboard for all documents, and clear the board payload whenever
/// it replaces the internal clipboard with another kind of content.
pub fn resolve_board_paste<'a>(
    board: Option<&'a BoardClipboardPayload>,
    legacy: Option<&ClipboardPayload>,
    os_text: Option<&str>,
) -> Result<ResolvedBoardPaste<'a>, String> {
    if os_text.is_some_and(|text| text.len() > MAX_BOARD_CLIPBOARD_BYTES) {
        return Err("clipboard text exceeds 16 MiB".into());
    }
    if let Some(board) = board
        && os_text.is_none_or(|text| same_normalized(text, &board.text))
    {
        board.validate()?;
        return Ok(ResolvedBoardPaste::Board(board));
    }
    Ok(ResolvedBoardPaste::Topics(resolve_paste(legacy, os_text)?))
}

/// Copies selected topics and canvas objects into a standalone board fragment.
///
/// `layout` must describe `sheet` as currently displayed: it is used to
/// preserve the rendered position of non-floating topic roots and to detach
/// connectors from unselected targets at their resolved path endpoints.
/// Descendants and recursively owned summaries travel with their selected
/// topic; complete mixed card/object groups are expanded automatically.
///
/// Copying locked members is allowed because it does not change them, and
/// their direct/group locks are retained. For a cut, the caller must reject
/// locked members before publishing or deleting anything. Hidden anchors are
/// ignored, just as in [`super::copy_topics`].
///
/// Hosts that would otherwise compute a layout for the copy should call
/// [`prepare_board_selection`] first, so excessive depth is rejected before
/// recursive layout runs.
pub fn copy_board_selection(
    sheet: &Sheet,
    layout: &Layout,
    topic_ids: &[TopicId],
    object_ids: &[CanvasObjectId],
) -> Result<Option<BoardClipboardPayload>, String> {
    prepare_board_selection(sheet, topic_ids, object_ids)?
        .map(|selection| selection.copy(layout))
        .transpose()
}

/// A checked board selection tied to its unchanged source sheet.
pub struct PreparedBoardSelection<'a> {
    sheet: &'a Sheet,
    roots: Vec<TopicId>,
    owned: HashSet<TopicId>,
    objects: HashSet<CanvasObjectId>,
}

/// Resolves groups and checks topic ownership and depth without building a layout.
pub fn prepare_board_selection<'a>(
    sheet: &'a Sheet,
    topic_ids: &[TopicId],
    object_ids: &[CanvasObjectId],
) -> Result<Option<PreparedBoardSelection<'a>>, String> {
    if sheet.fim.is_some() {
        return Err("FIM selections cannot be copied as board fragments".into());
    }
    sheet.validate()?;
    if sheet.has_semantic_model() {
        return Err(
            "socio-technical sheets cannot be copied as board fragments until semantic references can be remapped"
                .into(),
        );
    }

    let mut topics = Vec::new();
    let mut topic_set = HashSet::new();
    let mut members = Vec::new();
    let floating: HashSet<_> = sheet.floating.iter().copied().collect();
    for &id in topic_ids {
        if sheet.is_anchor(id) {
            continue;
        }
        if !sheet.contains(id) {
            return Err(format!("topic {id} not found"));
        }
        if topic_set.insert(id) {
            topics.push(id);
        }
        if id != sheet.root
            && floating.contains(&id)
            && sheet
                .topic(id)
                .is_some_and(|topic| topic.parent.is_none() && topic.card.is_some())
        {
            members.push(BoardMember::Card(id));
        }
    }
    members.extend(object_ids.iter().copied().map(BoardMember::Object));
    let mut objects = HashSet::new();
    if !members.is_empty() {
        for member in sheet.expand_board_selection(&members)? {
            match member {
                BoardMember::Card(id) => {
                    if topic_set.insert(id) {
                        topics.push(id);
                    }
                }
                BoardMember::Object(id) => {
                    objects.insert(id);
                }
            }
        }
    }
    if topics.is_empty() && objects.is_empty() {
        return Ok(None);
    }
    if !objects.is_empty() && sheet.has_scene_hierarchy() {
        objects = crate::scene_hierarchy::SceneHierarchy::from_canvas(&sheet.canvas)?
            .copy_closure(&objects.iter().copied().collect::<Vec<_>>())?
            .into_iter()
            .collect();
    }

    let mut summary_owner = HashMap::new();
    let mut summary_children: HashMap<TopicId, Vec<TopicId>> = HashMap::new();
    for summary in &sheet.summaries {
        if summary_owner
            .insert(summary.topic, summary.parent)
            .is_some()
        {
            return Err("summary topic has multiple owners".into());
        }
        summary_children
            .entry(summary.parent)
            .or_default()
            .push(summary.topic);
    }
    let parent_of = |id: TopicId| {
        sheet
            .topic(id)
            .and_then(|topic| topic.parent)
            .or_else(|| summary_owner.get(&id).copied())
    };
    let mut roots = Vec::new();
    for id in topics {
        let mut ancestor = parent_of(id);
        let mut seen = HashSet::from([id]);
        let mut covered = false;
        while let Some(parent) = ancestor {
            if !seen.insert(parent) {
                return Err("cyclic topic ownership in board selection".into());
            }
            if topic_set.contains(&parent) {
                covered = true;
                break;
            }
            ancestor = parent_of(parent);
        }
        if !covered {
            roots.push(id);
        }
    }

    let mut owned = HashSet::new();
    let mut pending: Vec<_> = roots.iter().map(|id| (*id, 0usize)).collect();
    while let Some((id, depth)) = pending.pop() {
        if depth > MAX_TOPIC_CLIPBOARD_DEPTH {
            return Err(format!(
                "board clipboard topic depth exceeds {MAX_TOPIC_CLIPBOARD_DEPTH}"
            ));
        }
        if !owned.insert(id) {
            return Err("invalid or repeated board clipboard topic ownership".into());
        }
        if owned.len() > MAX_BOARD_CLIPBOARD_TOPICS {
            return Err(format!(
                "board clipboard exceeds {MAX_BOARD_CLIPBOARD_TOPICS} topics"
            ));
        }
        let topic = sheet
            .topic(id)
            .ok_or_else(|| format!("topic {id} not found"))?;
        pending.extend(topic.children.iter().map(|child| (*child, depth + 1)));
        if let Some(summaries) = summary_children.get(&id) {
            pending.extend(summaries.iter().map(|child| (*child, depth + 1)));
        }
    }

    // Flow links travel with their endpoints, independent of tree ownership.
    for object in &sheet.canvas.objects {
        if let CanvasObjectKind::Connector(c) = &object.kind
            && c.sankey.is_some()
            && let Ok((from, to)) = crate::sankey::endpoints(c)
        {
            if owned.contains(&from) && owned.contains(&to) {
                objects.insert(object.id);
            } else if objects.contains(&object.id) {
                return Err("Select both endpoint topics when copying a Sankey link.".into());
            }
        }
    }
    Ok(Some(PreparedBoardSelection {
        sheet,
        roots,
        owned,
        objects,
    }))
}

impl PreparedBoardSelection<'_> {
    /// Builds the fragment using a layout of the prepared source sheet.
    pub fn copy(self, layout: &Layout) -> Result<BoardClipboardPayload, String> {
        copy_prepared_board_selection(self, layout)
    }
}

fn copy_prepared_board_selection(
    selection: PreparedBoardSelection<'_>,
    layout: &Layout,
) -> Result<BoardClipboardPayload, String> {
    let PreparedBoardSelection {
        sheet,
        roots,
        owned,
        objects,
    } = selection;
    let floating: HashSet<_> = sheet.floating.iter().copied().collect();
    let mut fragment = Sheet::new("", "");
    // Choose an anchor that cannot be mistaken for any copied topic. It is
    // never written as a selected root, text, or a connector target.
    let mut anchor = 0u64;
    while owned.contains(&TopicId(anchor)) || TopicId(anchor) == sheet.root {
        anchor = anchor
            .checked_add(1)
            .ok_or("no available board clipboard anchor ID")?;
    }
    fragment.topics.clear();
    fragment.root = TopicId(anchor);
    fragment
        .topics
        .insert(fragment.root, Topic::new(fragment.root, ""));
    fragment.root_mode = SheetRootMode::Hidden;
    fragment.sankey = sheet.sankey.clone();
    if let Some(settings) = &mut fragment.sankey {
        settings.sources.retain(|id, _| owned.contains(id));
        settings.stages.retain(|id, _| owned.contains(id));
        if settings.mode == crate::sankey::SankeyMode::Probability {
            let values = crate::sankey::evaluate(sheet)?;
            let mut incoming = HashSet::new();
            let mut outgoing = HashSet::new();
            for o in sheet
                .canvas
                .objects
                .iter()
                .filter(|o| objects.contains(&o.id))
            {
                if let CanvasObjectKind::Connector(c) = &o.kind
                    && c.sankey.is_some()
                    && let Ok((a, b)) = crate::sankey::endpoints(c)
                {
                    incoming.insert(b);
                    outgoing.insert(a);
                }
            }
            for id in outgoing.difference(&incoming) {
                if !settings.sources.contains_key(id) {
                    let mass = values.incoming.get(id).copied().unwrap_or(0.0);
                    settings
                        .sources
                        .insert(*id, crate::sankey::from_percent(mass)?);
                }
            }
        }
    }
    for &id in &owned {
        let mut topic = sheet.topic(id).expect("owned topic exists").clone();
        topic.drawio_source_id = None;
        fragment.topics.insert(id, topic);
    }
    for &id in &roots {
        let original = sheet.topic(id).expect("selected topic exists");
        let position = if floating.contains(&id) {
            original
                .position
                .or_else(|| layout.rect(id).map(|rect| rect.center()))
        } else {
            topic_anchor_rect(sheet, layout, id).map(|rect| rect.center())
        }
        .filter(|position| valid_position(*position))
        .ok_or_else(|| format!("cannot resolve the position of topic {id}"))?;
        let topic = fragment.topics.get_mut(&id).expect("root was copied");
        topic.parent = None;
        topic.position = Some(position);
        fragment.floating.push(id);
    }

    fragment.relationships = sheet
        .relationships
        .iter()
        .filter(|relationship| {
            owned.contains(&relationship.from) && owned.contains(&relationship.to)
        })
        .cloned()
        .collect();
    fragment.boundaries = sheet
        .boundaries
        .iter()
        .filter(|boundary| owned.contains(&boundary.parent))
        .cloned()
        .collect();
    fragment.summaries = sheet
        .summaries
        .iter()
        .filter(|summary| owned.contains(&summary.parent) && owned.contains(&summary.topic))
        .cloned()
        .collect();
    fragment.scheduling.tasks = sheet
        .scheduling
        .tasks
        .iter()
        .filter(|(id, _)| owned.contains(id))
        .map(|(id, task)| (*id, task.clone()))
        .collect();
    if !fragment.scheduling.tasks.is_empty() {
        // The source calendar is not copied; the destination is checked on paste.
        fragment.scheduling.calendar.working_weekdays = Weekday::ALL.into();
    }
    fragment.scheduling.dependencies = sheet
        .scheduling
        .dependencies
        .iter()
        .filter(|dependency| {
            owned.contains(&dependency.predecessor) && owned.contains(&dependency.successor)
        })
        .copied()
        .collect();
    for id in &owned {
        let topic = &sheet.topics[id];
        for reference in topic
            .image
            .as_deref()
            .into_iter()
            .chain(topic.attachment.as_ref().map(|a| a.resource.as_str()))
        {
            if let Some(id) = reference.strip_prefix(crate::resources::RESOURCE_PREFIX) {
                let resource = sheet
                    .resources
                    .entries
                    .get(id)
                    .ok_or_else(|| format!("missing embedded resource {id}"))?;
                fragment
                    .resources
                    .entries
                    .insert(id.to_owned(), resource.clone());
            }
        }
    }

    let mut copied_objects: Vec<_> = sheet
        .canvas
        .objects
        .iter()
        .filter(|object| objects.contains(&object.id))
        .cloned()
        .collect();
    for object in &copied_objects {
        let Some(smart) = &object.smart else {
            continue;
        };
        let record = sheet
            .data_tables
            .get(&smart.table)
            .ok_or("Smart Object table is missing")?;
        if matches!(record, DataTableRecord::Opaque(_)) {
            return Err("unsupported Smart Object table schemas cannot be copied safely".into());
        }
        fragment.data_tables.insert(smart.table, record.clone());
    }
    for object in &copied_objects {
        for reference in object
            .stencil
            .as_ref()
            .and_then(|stencil| stencil.package_resource.as_deref())
            .into_iter()
            .chain(
                object
                    .smart
                    .as_ref()
                    .and_then(|smart| smart.view.package_resource.as_deref()),
            )
        {
            let resource = sheet.resources.get(reference)?;
            let id = reference
                .strip_prefix(crate::resources::RESOURCE_PREFIX)
                .ok_or("invalid stencil package resource reference")?;
            fragment
                .resources
                .entries
                .insert(id.to_owned(), resource.clone());
        }
    }
    for object in &mut copied_objects {
        let Some(smart) = &mut object.smart else {
            continue;
        };
        if smart.view.package_resource.is_some() {
            continue;
        }
        let Some(definition) =
            crate::smart_view::builtin_smart_view(&smart.view.package, &smart.view.definition)
        else {
            continue;
        };
        if definition.content_hash() != smart.view.definition_hash.to_ascii_lowercase() {
            continue;
        }
        let bytes = serde_json::to_vec(definition).map_err(|error| error.to_string())?;
        let resource =
            crate::resources::Resource::new("smart-view.json", "application/json", bytes)?;
        smart.view.package_resource = Some(fragment.resources.insert(resource)?);
    }
    let requires_detachment = copied_objects.iter().any(|object| {
        if let CanvasObjectKind::Connector(connector) = &object.kind {
            [connector.from, connector.to]
                .into_iter()
                .any(|end| is_external(end, &owned, &objects))
        } else {
            false
        }
    });
    let paths = if requires_detachment {
        build_scene(sheet, layout)
            .items
            .into_iter()
            .filter_map(|item| match (item.id, item.geometry) {
                (SceneId::Object(id), SceneGeometry::Polyline { points, .. })
                    if objects.contains(&id) =>
                {
                    Some((id, points))
                }
                _ => None,
            })
            .collect::<HashMap<_, _>>()
    } else {
        HashMap::new()
    };
    fragment.canvas.scene.containers = sheet
        .canvas
        .scene
        .containers
        .iter()
        .filter(|id| objects.contains(id))
        .copied()
        .collect();
    fragment.canvas.scene.parents = sheet
        .canvas
        .scene
        .parents
        .iter()
        .filter(|(child, parent)| objects.contains(child) && objects.contains(parent))
        .map(|(child, parent)| (*child, *parent))
        .collect();
    fragment.canvas.scene.collapsed = sheet
        .canvas
        .scene
        .collapsed
        .iter()
        .filter(|(id, _)| objects.contains(id))
        .map(|(id, rect)| (*id, *rect))
        .collect();
    fragment.canvas.scene.layout_policies = sheet
        .canvas
        .scene
        .layout_policies
        .iter()
        .filter(|(id, _)| objects.contains(id))
        .map(|(id, policy)| (*id, *policy))
        .collect();
    fragment.canvas.scene.tables = sheet
        .canvas
        .scene
        .tables
        .iter()
        .filter(|(id, _)| objects.contains(id))
        .map(|(id, table)| (*id, table.clone()))
        .collect();
    for mut object in copied_objects {
        if let CanvasObjectKind::Connector(connector) = &mut object.kind {
            let from_external = is_external(connector.from, &owned, &objects);
            let to_external = is_external(connector.to, &owned, &objects);
            if from_external || to_external {
                let path = paths
                    .get(&object.id)
                    .filter(|path| path.len() >= 2)
                    .ok_or_else(|| format!("cannot resolve connector {}", object.id))?;
                if from_external {
                    connector.from = Endpoint::Point(path[0]);
                    connector.from_port = None;
                }
                if to_external {
                    connector.to = Endpoint::Point(*path.last().expect("path is nonempty"));
                    connector.to_port = None;
                }
            }
        }
        object.drawio = DrawioCellPassthrough::for_copy(&object.drawio);
        fragment.canvas.objects.push(object);
    }
    fragment.canvas.card_states = sheet
        .canvas
        .card_states
        .iter()
        .filter(|state| owned.contains(&state.topic))
        .copied()
        .collect();
    let groups: HashSet<_> = fragment
        .canvas
        .objects
        .iter()
        .filter_map(|object| object.group)
        .chain(
            fragment
                .canvas
                .card_states
                .iter()
                .filter_map(|state| state.group),
        )
        .collect();
    fragment.canvas.groups = sheet
        .canvas
        .groups
        .iter()
        .filter(|group| groups.contains(&group.id))
        .map(|group| {
            let mut group = group.clone();
            group.drawio_source_id = None;
            group
        })
        .collect();
    let layers: HashSet<_> = fragment
        .canvas
        .objects
        .iter()
        .filter_map(|object| object.layer)
        .collect();
    fragment.canvas.layers = sheet
        .canvas
        .layers
        .iter()
        .filter(|layer| layers.contains(&layer.id))
        .map(|layer| {
            let mut layer = layer.clone();
            layer.source_id = None;
            layer
        })
        .collect();

    let text = plain_text(sheet, &roots, &fragment.canvas.objects)?;
    let payload = BoardClipboardPayload { text, fragment };
    payload.validate()?;
    Ok(payload)
}

fn is_external(
    endpoint: Endpoint,
    topics: &HashSet<TopicId>,
    objects: &HashSet<CanvasObjectId>,
) -> bool {
    match endpoint {
        Endpoint::Topic(id) => !topics.contains(&id),
        Endpoint::Object(id) => !objects.contains(&id),
        Endpoint::Point(_) => false,
    }
}

fn plain_text(
    sheet: &Sheet,
    roots: &[TopicId],
    objects: &[crate::board::CanvasObject],
) -> Result<String, String> {
    if roots.is_empty()
        && let [object] = objects
        && let Some(smart) = &object.smart
    {
        let Some(DataTableRecord::Typed(table)) = sheet.data_tables.get(&smart.table) else {
            return Err("unsupported Smart Object table cannot be copied as plain text".into());
        };
        return Ok(data_table_to_tsv(table));
    }

    fn append(text: &mut String, title: &str, depth: usize) -> Result<(), String> {
        if text
            .len()
            .saturating_add(depth)
            .saturating_add(title.len())
            .saturating_add(1)
            > MAX_BOARD_CLIPBOARD_BYTES
        {
            return Err("board clipboard payload exceeds 16 MiB".into());
        }
        text.extend(std::iter::repeat_n('\t', depth));
        text.extend(title.chars().map(|ch| if ch == '\n' { ' ' } else { ch }));
        text.push('\n');
        Ok(())
    }

    let mut text = String::new();
    let mut pending: Vec<_> = roots.iter().rev().map(|id| (*id, 0usize)).collect();
    let mut visited = HashSet::new();
    while let Some((id, depth)) = pending.pop() {
        if !visited.insert(id) {
            return Err("invalid or repeated board clipboard topic ownership".into());
        }
        let topic = &sheet.topics[&id];
        append(&mut text, &topic.title, depth)?;
        pending.extend(topic.children.iter().rev().map(|id| (*id, depth + 1)));
    }
    for object in objects {
        if !object.label().trim().is_empty() {
            append(&mut text, object.label(), 0)?;
        }
    }
    if text.trim().is_empty() {
        text = "[Board selection]\n".into();
    }
    Ok(text)
}

fn data_table_to_tsv(table: &crate::data_table::DataTable) -> String {
    fn escape(value: &str) -> String {
        if value
            .chars()
            .any(|character| matches!(character, '\t' | '\n' | '\r' | '"'))
        {
            format!("\"{}\"", value.replace('"', "\"\""))
        } else {
            value.to_owned()
        }
    }

    fn cell_text(cell: &crate::data_table::Cell) -> String {
        use crate::data_table::Cell;
        match cell {
            Cell::Empty => String::new(),
            Cell::Text(value) | Cell::Link(value) => value.clone(),
            Cell::Number(value) => value.to_string(),
            Cell::Date(value) => value.to_string(),
            Cell::DateTime(value) => {
                let mut text = format!(
                    "{}T{:02}:{:02}:{:02}",
                    value.date, value.hour, value.minute, value.second
                );
                if let Some(offset) = value.offset_minutes {
                    if value.unknown_offset {
                        text.push_str("-00:00");
                    } else if offset == 0 {
                        text.push('Z');
                    } else {
                        let sign = if offset < 0 { '-' } else { '+' };
                        let minutes = i32::from(offset).abs();
                        text.push_str(&format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
                    }
                }
                text
            }
            Cell::Boolean(value) => value.to_string(),
            Cell::Invalid { raw, .. } => raw.clone(),
        }
    }

    let mut lines = Vec::with_capacity(table.rows.len() + 1);
    lines.push(
        table
            .columns
            .iter()
            .map(|column| escape(&column.name))
            .collect::<Vec<_>>()
            .join("\t"),
    );
    lines.extend(table.rows.iter().map(|row| {
        row.cells
            .iter()
            .map(|cell| escape(&cell_text(cell)))
            .collect::<Vec<_>>()
            .join("\t")
    }));
    lines.join("\n")
}

/// Pastes legacy subtrees or parsed OS text as floating roots.
///
/// The first root is centred at `origin`; later roots are placed below it with
/// spacing based on card height. Each subtree is remapped independently,
/// since plain-text parsing may reuse the same IDs in multiple subtrees.
/// Topic styles, cards, tasks and embedded resources survive. Legacy subtrees
/// do not carry board groups or lock state. As with [`paste_board_selection`],
/// validation is atomic and callers can wrap this in `Document::edit_sheet`.
pub fn paste_floating_subtrees(
    sheet: &mut Sheet,
    subtrees: &[Subtree],
    origin: Vec2,
) -> Result<Vec<TopicId>, String> {
    if subtrees.is_empty() {
        return Ok(Vec::new());
    }
    if sheet.fim.is_some() {
        return Err("topics cannot be pasted as floating roots into a FIM sheet".into());
    }
    if !valid_position(origin) {
        return Err("board clipboard origin is out of range".into());
    }
    let topic_count = subtrees
        .iter()
        .try_fold(0usize, |total, subtree| {
            total.checked_add(subtree.topics.len())
        })
        .ok_or("board clipboard has too many topics")?;
    if topic_count > MAX_BOARD_CLIPBOARD_TOPICS || subtrees.len() > MAX_BOARD_CLIPBOARD_TOPICS {
        return Err(format!(
            "board clipboard exceeds {MAX_BOARD_CLIPBOARD_TOPICS} topics"
        ));
    }
    let mut counter = SizeCounter::new(MAX_BOARD_CLIPBOARD_BYTES - BOARD_PREFIX.len());
    if let Err(error) = serde_json::to_writer(&mut counter, subtrees) {
        if counter.exceeded {
            return Err("board clipboard payload exceeds 16 MiB".into());
        }
        return Err(error.to_string());
    }

    // Use temporary IDs above every incoming ID. The eventual board paste
    // allocates above these too, so no pasted identity can alias a source ID.
    let mut next = subtrees
        .iter()
        .flat_map(|subtree| subtree.topics.iter().map(|topic| topic.id.0))
        .max()
        .unwrap_or(1)
        .max(1)
        .checked_add(1)
        .ok_or("board clipboard exhausts available IDs")?;
    let mut fragment = Sheet::new("", "");
    fragment.root_mode = SheetRootMode::Hidden;
    fragment.scheduling.calendar.working_weekdays = Weekday::ALL.into();
    let mut previous_height = 0.0;
    let mut y = origin.y;
    for (index, subtree) in subtrees.iter().enumerate() {
        if subtree.topics.is_empty() {
            return Err("board clipboard subtree is empty".into());
        }
        subtree.resources.validate()?;
        let mut ids = HashMap::new();
        for topic in &subtree.topics {
            let id = TopicId(next);
            next = next
                .checked_add(1)
                .filter(|next| *next < u64::MAX)
                .ok_or("board clipboard exhausts available IDs")?;
            if ids.insert(topic.id, id).is_some() {
                return Err("duplicate topic ID in board clipboard subtree".into());
            }
        }
        let map = |id: TopicId| {
            ids.get(&id)
                .copied()
                .ok_or_else(|| format!("board clipboard subtree topic {id} is not included"))
        };
        let root = subtree
            .topics
            .iter()
            .find(|topic| topic.id == subtree.root)
            .ok_or("board clipboard subtree root is missing")?;
        let height = root.card.map_or(48.0, |card| card.size.y.max(48.0));
        if index != 0 {
            y += previous_height / 2.0 + height / 2.0 + 20.0;
        }
        let position = Vec2::new(origin.x, y);
        if !valid_position(position) {
            return Err("board clipboard position is out of range".into());
        }
        previous_height = height;
        for original in &subtree.topics {
            let mut topic = original.clone();
            topic.drawio_source_id = None;
            topic.id = map(original.id)?;
            if original.id == subtree.root {
                topic.parent = None;
                topic.position = Some(position);
            } else {
                topic.parent = topic.parent.map(map).transpose()?;
            }
            topic.children = topic
                .children
                .iter()
                .copied()
                .map(map)
                .collect::<Result<_, _>>()?;
            fragment.topics.insert(topic.id, topic);
        }
        fragment.floating.push(map(subtree.root)?);
        for (&id, task) in &subtree.tasks {
            fragment.scheduling.tasks.insert(map(id)?, task.clone());
        }
        for dependency in &subtree.dependencies {
            let mut dependency = *dependency;
            dependency.predecessor = map(dependency.predecessor)?;
            dependency.successor = map(dependency.successor)?;
            fragment.scheduling.dependencies.push(dependency);
        }
    }
    fragment.resources = fragment.resources.merged(
        subtrees
            .iter()
            .flat_map(|subtree| subtree.resources.entries.values().cloned()),
    )?;

    // The existing topic-paste path also accepts an embedded resource already
    // in the destination when an older subtree omits its own copy.
    for topic in fragment.topics.values() {
        for reference in topic
            .image
            .as_deref()
            .into_iter()
            .chain(topic.attachment.as_ref().map(|a| a.resource.as_str()))
        {
            if let Some(id) = reference.strip_prefix(crate::resources::RESOURCE_PREFIX)
                && !fragment.resources.entries.contains_key(id)
                && let Some(resource) = sheet.resources.entries.get(id)
            {
                fragment
                    .resources
                    .entries
                    .insert(id.to_owned(), resource.clone());
            }
        }
    }
    let payload = BoardClipboardPayload {
        text: "[Board selection]\n".into(),
        fragment,
    };
    Ok(paste_board_selection(sheet, &payload, Vec2::ZERO)?.topics)
}

/// Fresh IDs of the pasted topic roots and canvas objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardPasteResult {
    pub topics: Vec<TopicId>,
    pub objects: Vec<CanvasObjectId>,
}

/// Pastes a board selection as independent floating topics and canvas objects.
///
/// `delta` translates the entire copied selection in sheet coordinates. All
/// topic, object, group and annotation IDs are fresh, internal references are
/// remapped, and free connector points and ink points move with the selection.
/// Resource limits, coordinates, groups and the complete result are validated
/// on a clone; failure never changes `sheet`. Wrap this in
/// `Document::edit_sheet` for one undoable operation.
pub fn paste_board_selection(
    sheet: &mut Sheet,
    payload: &BoardClipboardPayload,
    delta: Vec2,
) -> Result<BoardPasteResult, String> {
    payload.validate()?;
    if sheet.fim.is_some() {
        return Err("board fragments cannot be pasted into a FIM sheet".into());
    }
    if !valid_position(delta) {
        return Err("board clipboard offset is out of range".into());
    }
    let source = &payload.fragment;
    let mut candidate = sheet.clone();
    candidate.resources = candidate
        .resources
        .merged(source.resources.entries.values().cloned())?;

    let count = source
        .topics
        .len()
        .saturating_sub(1)
        .checked_add(source.canvas.objects.len())
        .and_then(|n| n.checked_add(source.canvas.groups.len()))
        .and_then(|n| n.checked_add(source.relationships.len()))
        .and_then(|n| n.checked_add(source.boundaries.len()))
        .and_then(|n| n.checked_add(source.summaries.len()))
        .and_then(|n| n.checked_add(source.data_tables.len()))
        .and_then(|n| {
            source.data_tables.values().try_fold(n, |total, record| {
                let DataTableRecord::Typed(table) = record else {
                    return None;
                };
                total
                    .checked_add(table.columns.len())?
                    .checked_add(table.rows.len())
            })
        })
        .and_then(|n| {
            let columns: HashSet<_> = source
                .data_tables
                .values()
                .filter_map(|record| match record {
                    DataTableRecord::Typed(table) => Some(table.columns.iter().map(|c| c.id)),
                    DataTableRecord::Opaque(_) => None,
                })
                .flatten()
                .collect();
            let unresolved: HashSet<_> = source
                .canvas
                .objects
                .iter()
                .filter_map(|object| object.smart.as_ref())
                .flat_map(|smart| smart.bindings.values().flatten().copied())
                .filter(|column| !columns.contains(column))
                .collect();
            n.checked_add(unresolved.len())
        })
        .ok_or("board clipboard has too many IDs")?;
    // Reserve a consecutive range using the sheet's shared allocator. Avoid
    // source IDs too, even when pasting into a different, initially empty
    // sheet. Only one full destination scan is needed; its next allocation
    // will bump past all inserted IDs.
    let source_max = source
        .topics
        .keys()
        .filter(|id| **id != source.root)
        .map(|id| id.0)
        .chain(source.canvas.objects.iter().map(|object| object.id.0))
        .chain(source.canvas.groups.iter().map(|group| group.id.0))
        .chain(source.relationships.iter().map(|item| item.id.0))
        .chain(source.boundaries.iter().map(|item| item.id.0))
        .chain(source.summaries.iter().map(|item| item.id.0))
        .chain(source.data_tables.keys().map(|id| id.0))
        .chain(source.data_tables.values().flat_map(|record| {
            match record {
                DataTableRecord::Typed(table) => table
                    .columns
                    .iter()
                    .map(|column| column.id.0)
                    .chain(table.rows.iter().map(|row| row.id.0))
                    .collect::<Vec<_>>(),
                DataTableRecord::Opaque(_) => Vec::new(),
            }
        }))
        .chain(
            source
                .canvas
                .objects
                .iter()
                .filter_map(|object| object.smart.as_ref())
                .flat_map(|smart| smart.bindings.values().flatten().map(|id| id.0)),
        )
        .max()
        .unwrap_or(0);
    let after_source = source_max
        .checked_add(1)
        .ok_or("board clipboard exhausts available IDs")?;
    // The shared allocator first advances past every existing ID. Guard its
    // arithmetic before calling it on an otherwise-valid but hostile sheet.
    if candidate
        .topics
        .keys()
        .map(|id| id.0)
        .chain(candidate.canvas.objects.iter().map(|object| object.id.0))
        .chain(candidate.canvas.groups.iter().map(|group| group.id.0))
        .chain(candidate.relationships.iter().map(|item| item.id.0))
        .chain(candidate.boundaries.iter().map(|item| item.id.0))
        .chain(candidate.summaries.iter().map(|item| item.id.0))
        .chain(candidate.zones.iter().map(|item| item.id.0))
        .chain(candidate.presentation.slides.iter().map(|item| item.id.0))
        .chain(candidate.data_tables.keys().map(|id| id.0))
        .chain(candidate.data_tables.values().flat_map(|record| {
            match record {
                DataTableRecord::Typed(table) => table
                    .columns
                    .iter()
                    .map(|column| column.id.0)
                    .chain(table.rows.iter().map(|row| row.id.0))
                    .collect::<Vec<_>>(),
                DataTableRecord::Opaque(_) => Vec::new(),
            }
        }))
        .chain(
            candidate
                .canvas
                .objects
                .iter()
                .filter_map(|object| object.smart.as_ref())
                .flat_map(|smart| smart.bindings.values().flatten().map(|id| id.0)),
        )
        .any(|id| id >= u64::MAX - 1)
    {
        return Err("destination sheet exhausts available IDs".into());
    }
    let first = candidate.alloc().max(after_source);
    let end = first
        .checked_add(count as u64)
        .filter(|end| *end < u64::MAX)
        .ok_or("board clipboard exhausts available IDs")?;
    let mut next = first;
    let mut fresh = || {
        let id = next;
        next += 1;
        id
    };
    let topic_map: BTreeMap<_, _> = source
        .topics
        .keys()
        .copied()
        .filter(|id| *id != source.root)
        .map(|id| (id, TopicId(fresh())))
        .collect();
    let object_map: HashMap<_, _> = source
        .canvas
        .objects
        .iter()
        .map(|object| (object.id, CanvasObjectId(fresh())))
        .collect();
    let group_map: HashMap<_, _> = source
        .canvas
        .groups
        .iter()
        .map(|group| (group.id, CanvasGroupId(fresh())))
        .collect();
    let table_map: HashMap<_, _> = source
        .data_tables
        .keys()
        .copied()
        .map(|id| (id, DataTableId(fresh())))
        .collect();
    let mut column_map = HashMap::new();
    let mut row_map = HashMap::new();
    for record in source.data_tables.values() {
        if let DataTableRecord::Typed(table) = record {
            for column in &table.columns {
                column_map.insert(column.id, ColumnId(fresh()));
            }
            for row in &table.rows {
                row_map.insert(row.id, RowId(fresh()));
            }
        }
    }
    let bound_columns: HashSet<_> = source
        .canvas
        .objects
        .iter()
        .filter_map(|object| object.smart.as_ref())
        .flat_map(|smart| smart.bindings.values().flatten().copied())
        .collect();
    for column in bound_columns {
        column_map
            .entry(column)
            .or_insert_with(|| ColumnId(fresh()));
    }
    let map_topic = |id: TopicId| {
        topic_map
            .get(&id)
            .copied()
            .ok_or_else(|| format!("board clipboard topic {id} is not included"))
    };
    if let Some(source_settings) = &source.sankey {
        let mut settings = source_settings.clone();
        settings.sources = settings
            .sources
            .into_iter()
            .map(|(id, value)| map_topic(id).map(|id| (id, value)))
            .collect::<Result<_, _>>()?;
        settings.stages = settings
            .stages
            .into_iter()
            .map(|(id, value)| map_topic(id).map(|id| (id, value)))
            .collect::<Result<_, _>>()?;
        if let Some(target) = &mut candidate.sankey {
            if target.mode != settings.mode {
                return Err(
                    "Cannot paste flows into a different Sankey mode; convert explicitly first."
                        .into(),
                );
            }
            target.sources.extend(settings.sources);
            target.stages.extend(settings.stages);
        } else {
            candidate.sankey = Some(settings);
        }
    }
    let map_object = |id: CanvasObjectId| {
        object_map
            .get(&id)
            .copied()
            .ok_or_else(|| format!("board clipboard object {id} is not included"))
    };
    let map_group = |id: CanvasGroupId| {
        group_map
            .get(&id)
            .copied()
            .ok_or_else(|| format!("board clipboard group {id} is not included"))
    };
    let translate = |point: Vec2| {
        let point = point + delta;
        if valid_position(point) {
            Ok(point)
        } else {
            Err("board clipboard position is out of range".to_string())
        }
    };

    for (&id, original) in &source.topics {
        if id == source.root {
            continue;
        }
        let mut topic = original.clone();
        topic.drawio_source_id = None;
        topic.id = map_topic(id)?;
        topic.parent = topic.parent.map(map_topic).transpose()?;
        topic.children = topic
            .children
            .iter()
            .copied()
            .map(&map_topic)
            .collect::<Result<_, _>>()?;
        topic.position = topic.position.map(translate).transpose()?;
        candidate.topics.insert(topic.id, topic);
    }
    let roots: Vec<_> = source
        .floating
        .iter()
        .copied()
        .map(&map_topic)
        .collect::<Result<_, _>>()?;
    candidate.floating.extend(roots.iter().copied());
    for (&id, task) in &source.scheduling.tasks {
        candidate
            .scheduling
            .tasks
            .insert(map_topic(id)?, task.clone());
    }
    for dependency in &source.scheduling.dependencies {
        let mut dependency = *dependency;
        dependency.predecessor = map_topic(dependency.predecessor)?;
        dependency.successor = map_topic(dependency.successor)?;
        candidate.scheduling.dependencies.push(dependency);
    }
    for relationship in &source.relationships {
        let mut relationship = relationship.clone();
        relationship.id = crate::model::RelationshipId(fresh());
        relationship.from = map_topic(relationship.from)?;
        relationship.to = map_topic(relationship.to)?;
        candidate.relationships.push(relationship);
    }
    for boundary in &source.boundaries {
        let mut boundary = boundary.clone();
        boundary.id = crate::model::BoundaryId(fresh());
        boundary.parent = map_topic(boundary.parent)?;
        candidate.boundaries.push(boundary);
    }
    for summary in &source.summaries {
        let mut summary = summary.clone();
        summary.id = crate::model::SummaryId(fresh());
        summary.parent = map_topic(summary.parent)?;
        summary.topic = map_topic(summary.topic)?;
        candidate.summaries.push(summary);
    }
    for (old_id, record) in &source.data_tables {
        let DataTableRecord::Typed(original) = record else {
            return Err("unsupported Smart Object table schemas cannot be pasted safely".into());
        };
        let mut table = original.clone();
        table.id = table_map[old_id];
        for column in &mut table.columns {
            column.id = column_map[&column.id];
        }
        for row in &mut table.rows {
            row.id = row_map[&row.id];
        }
        table.validate()?;
        candidate
            .data_tables
            .insert(table.id, DataTableRecord::Typed(table));
    }
    debug_assert_eq!(next, end);

    for group in &source.canvas.groups {
        let mut group = group.clone();
        group.drawio_source_id = None;
        group.id = map_group(group.id)?;
        candidate.canvas.groups.push(group);
    }
    for state in &source.canvas.card_states {
        let mut state = *state;
        state.topic = map_topic(state.topic)?;
        state.group = state.group.map(map_group).transpose()?;
        candidate.canvas.card_states.push(state);
    }
    let mut pasted_objects = Vec::new();
    for id in &source.canvas.scene.containers {
        candidate.canvas.scene.containers.insert(map_object(*id)?);
    }
    for (child, parent) in &source.canvas.scene.parents {
        candidate
            .canvas
            .scene
            .parents
            .insert(map_object(*child)?, map_object(*parent)?);
    }
    for (id, expanded) in &source.canvas.scene.collapsed {
        candidate
            .canvas
            .scene
            .collapsed
            .insert(map_object(*id)?, expanded.translate(delta));
    }
    for (id, policy) in &source.canvas.scene.layout_policies {
        candidate
            .canvas
            .scene
            .layout_policies
            .insert(map_object(*id)?, *policy);
    }
    for (id, table) in &source.canvas.scene.tables {
        let mut table = table.clone();
        for cell in &mut table.cells {
            cell.id = map_object(cell.id)?;
        }
        candidate
            .canvas
            .scene
            .tables
            .insert(map_object(*id)?, table);
    }
    // Copied layers land on a usable target layer of the same name, else on the base layer.
    let layer_map: HashMap<_, _> = source
        .canvas
        .layers
        .iter()
        .filter_map(|layer| {
            let target = candidate
                .canvas
                .layers
                .iter()
                .find(|target| target.name == layer.name && target.visible && !target.locked)?;
            Some((layer.id, target.id))
        })
        .collect();
    for original in &source.canvas.objects {
        let mut object = original.clone();
        object.id = map_object(original.id)?;
        if let Some(smart) = &mut object.smart {
            smart.remap_ids(&table_map, &column_map)?;
        }
        object.layer = object
            .layer
            .and_then(|layer| layer_map.get(&layer).copied());
        object.drawio = DrawioCellPassthrough::for_copy(&object.drawio);
        object.group = object.group.map(map_group).transpose()?;
        object.rect = object.rect.translate(delta);
        match &mut object.kind {
            CanvasObjectKind::Ink(ink) => {
                ink.points = ink
                    .points
                    .iter()
                    .copied()
                    .map(&translate)
                    .collect::<Result<Vec<_>, _>>()?
                    .into();
            }
            CanvasObjectKind::Connector(connector) => {
                let remap = |end| match end {
                    Endpoint::Topic(id) => map_topic(id).map(Endpoint::Topic),
                    Endpoint::Object(id) => map_object(id).map(Endpoint::Object),
                    Endpoint::Point(point) => translate(point).map(Endpoint::Point),
                };
                connector.from = remap(connector.from)?;
                connector.to = remap(connector.to)?;
                if !connector.waypoints.is_empty() {
                    connector.waypoints = connector
                        .waypoints
                        .iter()
                        .copied()
                        .map(&translate)
                        .collect::<Result<Vec<_>, _>>()?
                        .into();
                }
            }
            CanvasObjectKind::Shape { .. } => {}
        }
        pasted_objects.push(object.id);
        candidate.canvas.objects.push(object);
    }
    candidate.canvas.normalize_layer_order();
    candidate.hydrate_stencil_packages()?;
    candidate.validate()?;
    *sheet = candidate;
    Ok(BoardPasteResult {
        topics: roots,
        objects: pasted_objects,
    })
}

#[cfg(test)]
mod tests;
