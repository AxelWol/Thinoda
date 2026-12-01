use std::{collections::HashMap, sync::Arc};

use resvg::usvg::{self, fontdb::Database};
use thinoda_core::{
    Rect, Sheet, TopicId, Vec2,
    layout::{ApproxMeasure, TextMeasure},
    theme::resolve_style,
};

use crate::IoError;

use super::esc;

const DEFAULT_FAMILY: &str = "Segoe UI, Helvetica, Arial, sans-serif";

#[derive(Clone)]
pub(super) struct Line {
    pub text: String,
    pub bounds: Rect,
}

pub(super) struct Block {
    pub lines: Vec<Line>,
    pub line_height: f32,
    pub size: Vec2,
}

pub(super) fn equation_title(text: &str, family: &str) -> Result<Block, IoError> {
    wrap(
        text,
        14.0,
        false,
        420.0,
        family,
        &usvg::Options {
            fontdb: crate::fonts::database(),
            ..Default::default()
        },
    )
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct Key {
    text: String,
    size: u32,
    bold: bool,
    width: u32,
    family: Option<String>,
}

impl Key {
    fn new(text: &str, size: f32, bold: bool, width: f32, family: Option<&str>) -> Self {
        Self {
            text: text.into(),
            size: size.to_bits(),
            bold,
            width: width.to_bits(),
            family: family.map(str::to_owned),
        }
    }
}

/// Prepare fallible font shaping before entering the infallible layout backend.
/// Drawing reuses these exact lines, never rewraps at the measured ink width.
pub(super) struct ExportText {
    blocks: HashMap<Key, Block>,
    topics: HashMap<TopicId, Key>,
    fontdb: Arc<Database>,
}

impl ExportText {
    pub fn new(sheet: &Sheet, dark: bool, fontdb: Arc<Database>) -> Result<Self, IoError> {
        let mut result = Self {
            blocks: HashMap::new(),
            topics: HashMap::new(),
            fontdb: fontdb.clone(),
        };
        let options = usvg::Options {
            fontdb,
            ..Default::default()
        };
        let numbers = sheet.numbering_labels();
        for (&id, topic) in &sheet.topics {
            let style = resolve_style(sheet, id, dark);
            if let Some(label) = numbers.get(&id) {
                let key = Key::new(
                    label,
                    style.font_size,
                    style.bold,
                    f32::INFINITY,
                    style.font_family.as_deref(),
                );
                if let std::collections::hash_map::Entry::Vacant(entry) = result.blocks.entry(key) {
                    entry.insert(wrap(
                        label,
                        style.font_size,
                        style.bold,
                        f32::INFINITY,
                        style.font_family.as_deref().unwrap_or(DEFAULT_FAMILY),
                        &options,
                    )?);
                }
            }
            let title = if topic.title.trim().is_empty() {
                " "
            } else {
                &topic.title
            };
            let width = thinoda_core::layout::title_wrap_width(sheet, id, &style);
            let key = Key::new(
                title,
                style.font_size,
                style.bold,
                width,
                style.font_family.as_deref(),
            );
            result.topics.insert(id, key.clone());
            if let std::collections::hash_map::Entry::Vacant(entry) = result.blocks.entry(key) {
                let block = wrap(
                    title,
                    style.font_size,
                    style.bold,
                    width,
                    style.font_family.as_deref().unwrap_or(DEFAULT_FAMILY),
                    &options,
                )?;
                entry.insert(block);
            }
        }
        Ok(result)
    }

    pub fn topic(&self, id: TopicId) -> &Block {
        &self.blocks[&self.topics[&id]]
    }
}

impl TextMeasure for ExportText {
    fn measure(&self, text: &str, size: f32, bold: bool, width: f32) -> Vec2 {
        // Labels retain the layout engine's existing metrics.
        ApproxMeasure.measure(text, size, bold, width)
    }

    fn measure_with_family(
        &self,
        text: &str,
        size: f32,
        bold: bool,
        width: f32,
        family: Option<&str>,
    ) -> Vec2 {
        self.blocks[&Key::new(text, size, bold, width, family)].size
    }

    fn measure_markup_run(
        &self,
        text: &str,
        size: f32,
        style: thinoda_core::MarkupTextStyle,
        width: f32,
    ) -> Vec2 {
        if style.math {
            let equation_size = size.clamp(8.0, 32.0);
            if let Ok(layout) = thinoda_core::equations::layout_markup(
                text,
                equation_size,
                |character, glyph_size| {
                    let glyph =
                        ApproxMeasure.measure(&character.to_string(), glyph_size, false, width);
                    (glyph.x, glyph.y)
                },
            ) {
                let scale = size / equation_size;
                return Vec2::new(layout.width * scale, layout.height * scale);
            }
        }
        let family = if style.code {
            "monospace"
        } else {
            DEFAULT_FAMILY
        };
        let options = usvg::Options {
            fontdb: self.fontdb.clone(),
            ..Default::default()
        };
        wrap(text, size, style.strong, width, family, &options)
            .map(|block| Vec2::new(block.size.x, size * ApproxMeasure::LINE_HEIGHT))
            .unwrap_or_else(|_| ApproxMeasure.measure(text, size, style.strong, width))
    }
}

fn wrap(
    text: &str,
    size: f32,
    bold: bool,
    width: f32,
    family: &str,
    options: &usvg::Options<'_>,
) -> Result<Block, IoError> {
    let mut cache = HashMap::<String, Rect>::new();
    let mut measure = |text: &str| -> Result<Rect, IoError> {
        if let Some(bounds) = cache.get(text) {
            return Ok(*bounds);
        }
        let source = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"><text id=\"line\" font-family=\"{}\" font-size=\"{size}\" font-weight=\"{}\">{}</text></svg>",
            esc(family),
            if bold { "bold" } else { "normal" },
            esc(text),
        );
        let tree = usvg::Tree::from_str(&source, options)
            .map_err(|e| IoError::Invalid(format!("export text layout: {e}")))?;
        let bounds = if text.is_empty() {
            Rect::default()
        } else {
            let node = tree
                .node_by_id("line")
                .ok_or_else(|| IoError::Invalid(format!("no export font could render {text:?}")))?;
            let bbox = node.bounding_box();
            Rect::from_min_size(
                Vec2::new(bbox.x(), bbox.y()),
                Vec2::new(bbox.width(), bbox.height()),
            )
        };
        cache.insert(text.into(), bounds);
        Ok(bounds)
    };
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if measure(&candidate)?.size.x <= width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                lines.push(Line {
                    bounds: measure(&current)?,
                    text: std::mem::take(&mut current),
                });
            }
            for ch in word.chars() {
                let candidate = format!("{current}{ch}");
                if !current.is_empty() && measure(&candidate)?.size.x > width {
                    lines.push(Line {
                        bounds: measure(&current)?,
                        text: std::mem::take(&mut current),
                    });
                }
                current.push(ch);
            }
        }
        lines.push(Line {
            bounds: measure(&current)?,
            text: current,
        });
    }
    let line_height = lines
        .iter()
        .map(|line| line.bounds.size.y + size * 0.25)
        .fold(size * ApproxMeasure::LINE_HEIGHT, f32::max);
    let measured_width = lines
        .iter()
        .map(|line| line.bounds.size.x)
        .fold(size * 0.5, f32::max);
    Ok(Block {
        size: Vec2::new(measured_width, lines.len() as f32 * line_height),
        lines,
        line_height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use thinoda_core::{MarkupProfile, markup};

    #[test]
    fn export_text_shapes_markup_runs_with_font_database_metrics() {
        let sheet = Sheet::new("Export", "Root");
        let export = ExportText::new(&sheet, false, crate::fonts::database()).unwrap();
        let doc = markup::parse("[x](https://example.test)", MarkupProfile::Inline);
        let layout = doc.shape(&export, 14.0, 420.0);
        assert_eq!(layout.lines.len(), 1);
        assert_eq!(layout.links.len(), 1);
        assert!(layout.size.x > 0.0 && layout.size.y > 0.0);
    }

    #[test]
    fn wrapped_export_layout_matches_shared_fixture_breaks_and_baselines() {
        let sheet = Sheet::new("Export", "Root");
        let export = ExportText::new(&sheet, false, crate::fonts::database()).unwrap();
        let doc = markup::parse(
            "alpha **bravo** charlie delta echo foxtrot golf hotel india juliet",
            MarkupProfile::Inline,
        );
        let layout = doc.shape(&export, 14.0, 224.0);
        let line_text = layout
            .lines
            .iter()
            .map(|line| {
                line.runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            line_text,
            [
                "alpha bravo charlie delta echo ",
                "foxtrot golf hotel india juliet"
            ]
        );

        let shared = doc.shape(&ApproxMeasure, 14.0, 224.0);
        assert_eq!(layout.lines.len(), shared.lines.len());
        for (export_line, shared_line) in layout.lines.iter().zip(&shared.lines) {
            assert!(
                (export_line.baseline - shared_line.baseline).abs() <= 2.0,
                "export/shared baseline difference exceeds 2 pt: {} vs {}",
                export_line.baseline,
                shared_line.baseline
            );
        }
    }
}
