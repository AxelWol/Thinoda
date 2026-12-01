//! Text measurement backed by egui's font system so layout matches rendering exactly.

use egui::{Color32, Context, FontFamily, FontId};
use thinoda_core::{TextMeasure, geometry::Vec2};

/// Extra width factor used to simulate bold text (egui's default fonts have no bold face).
pub(crate) const BOLD_WIDTH: f32 = 1.04;

// Subnormal imported sizes can underflow egui's glyph scale to zero.
pub(crate) fn render_font_size(size: f32) -> f32 {
    size.max(0.01)
}

pub(crate) fn font_family(ctx: &Context, name: Option<&str>) -> FontFamily {
    match name {
        Some("monospace") => FontFamily::Monospace,
        None | Some("" | "sans-serif") => FontFamily::Proportional,
        Some(name) => {
            let family = FontFamily::Name(name.into());
            if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
                family
            } else {
                FontFamily::Proportional
            }
        }
    }
}

/// A [`TextMeasure`] that lays text out with egui.
#[derive(Clone)]
pub struct EguiMeasure {
    ctx: Context,
}

impl EguiMeasure {
    pub fn new(ctx: &Context) -> Self {
        Self { ctx: ctx.clone() }
    }
}

impl TextMeasure for EguiMeasure {
    fn measure(&self, text: &str, font_size: f32, bold: bool, max_width: f32) -> Vec2 {
        self.measure_with_family(text, font_size, bold, max_width, None)
    }

    fn measure_with_family(
        &self,
        text: &str,
        font_size: f32,
        bold: bool,
        max_width: f32,
        family: Option<&str>,
    ) -> Vec2 {
        let font = FontId::new(render_font_size(font_size), font_family(&self.ctx, family));
        let g = self.ctx.fonts_mut(|f| {
            f.layout(
                text.to_owned(),
                font,
                Color32::BLACK,
                max_width / if bold { BOLD_WIDTH } else { 1.0 },
            )
        });
        let s = g.size();
        Vec2::new(
            (s.x * if bold { BOLD_WIDTH } else { 1.0 }).ceil(),
            s.y.ceil(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use thinoda_core::{ApproxMeasure, MarkupProfile, markup};

    #[test]
    fn canvas_and_approx_export_shaping_share_retained_line_breaks() {
        let doc = markup::parse("[a](https://example.test)", MarkupProfile::Inline);
        let ctx = Context::default();
        let mut canvas = None;
        let mut export = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            canvas = Some(doc.shape(&EguiMeasure::new(ui.ctx()), 14.0, 500.0));
            export = Some(doc.shape(&ApproxMeasure, 14.0, 500.0));
        });
        output.textures_delta.clear();
        let canvas = canvas.unwrap();
        let export = export.unwrap();

        assert_eq!(canvas.lines.len(), export.lines.len());
        assert_eq!(canvas.lines.len(), 1);
        assert!(canvas.lines[0].baseline > 0.0);
        assert!(export.lines[0].baseline > 0.0);
        assert_eq!(canvas.links.len(), 1);
        assert_eq!(export.links.len(), 1);
        assert_eq!(canvas.links[0].destination, export.links[0].destination);
    }

    #[test]
    fn wrapped_canvas_and_shared_export_layout_have_matching_baselines() {
        let doc = markup::parse(
            "alpha **bravo** charlie delta echo foxtrot golf hotel india juliet",
            MarkupProfile::Inline,
        );
        let ctx = Context::default();
        let mut canvas = None;
        let mut shared_export = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            canvas = Some(doc.shape(&EguiMeasure::new(ui.ctx()), 14.0, 224.0));
            shared_export = Some(doc.shape(&ApproxMeasure, 14.0, 224.0));
        });
        output.textures_delta.clear();
        let canvas = canvas.unwrap();
        let shared_export = shared_export.unwrap();
        let line_text = |layout: &thinoda_core::MarkupLayout| {
            layout
                .lines
                .iter()
                .map(|line| {
                    line.runs
                        .iter()
                        .map(|run| run.text.as_str())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
        };
        let expected = vec![
            "alpha bravo charlie delta echo ".to_owned(),
            "foxtrot golf hotel india juliet".to_owned(),
        ];
        assert_eq!(line_text(&canvas), expected);
        assert_eq!(line_text(&shared_export), expected);
        assert_eq!(canvas.lines.len(), 2, "fixture must exercise wrapping");
        assert_eq!(canvas.lines.len(), shared_export.lines.len());
        for (canvas_line, export_line) in canvas.lines.iter().zip(&shared_export.lines) {
            assert!(
                (canvas_line.baseline - export_line.baseline).abs() <= 2.0,
                "baseline difference exceeds 2 pt: {} vs {}",
                canvas_line.baseline,
                export_line.baseline
            );
        }
    }
}
