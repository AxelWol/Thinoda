//! Native DrawingML primitives. No rasterization of slide text or geometry.

use super::text::ExportText;
use crate::presentation::xml_escape as esc;
use crate::{ExportOptions, IoError, VisualExportContext};
use std::collections::HashMap;
use thinoda_core::{
    Color, Rect, ResolvedPresentationSlide, Sheet, TextAlign, TopicId, TopicShape, Vec2,
    board::{CardKind, rotate_around},
    layout::{ConnectorKind, Icon},
    theme::Theme,
};

pub(crate) struct NativeSlide {
    pub shapes: String,
    /// Archive path and visual PNG/JPEG bytes, only for actual topic images.
    pub media: Vec<(String, Vec<u8>)>,
    pub relationships: String,
    pub background: String,
}

struct Drawing {
    xml: String,
    next_id: u32,
    frame: Rect,
    scale: f32,
    width: u64,
    height: u64,
    rotation: Option<Rotation>,
}

#[derive(Clone, Copy)]
struct Rotation {
    center: Vec2,
    degrees: f32,
}

fn fill(color: Option<Color>) -> String {
    color.map_or_else(|| "<a:noFill/>".into(), |c| {
        format!(r#"<a:solidFill><a:srgbClr val="{:02X}{:02X}{:02X}"><a:alpha val="{}"/></a:srgbClr></a:solidFill>"#,
            c.r, c.g, c.b, u32::from(c.a) * 100_000 / 255)
    })
}

impl Drawing {
    fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn emu(&self, value: f32) -> i64 {
        (value * self.scale).round() as i64
    }

    fn transform(&self, rect: Rect) -> String {
        let (rect, rotation) = self.rotation.map_or((rect, String::new()), |rotation| {
            let center = rotate_around(rect.center(), rotation.center, rotation.degrees);
            let angle = ((rotation.degrees * 60_000.0).round() as i64).rem_euclid(21_600_000);
            let attribute = if angle == 0 {
                String::new()
            } else {
                format!(r#" rot="{angle}""#)
            };
            (Rect::from_center_size(center, rect.size), attribute)
        });
        format!(
            r#"<a:xfrm{rotation}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
            self.emu(rect.min.x - self.frame.min.x),
            self.emu(rect.min.y - self.frame.min.y),
            self.emu(rect.size.x).max(1),
            self.emu(rect.size.y).max(1)
        )
    }

    fn line(&self, color: Color, width: f32, dashed: bool, arrow: bool) -> String {
        format!(
            r#"<a:ln w="{}">{}<a:prstDash val="{}"/>{}</a:ln>"#,
            self.emu(width).clamp(0, 20_116_800),
            fill(Some(color)),
            if dashed { "dash" } else { "solid" },
            if arrow {
                r#"<a:tailEnd type="triangle"/>"#
            } else {
                ""
            }
        )
    }

    // These private emitters deliberately mirror a DrawingML primitive's attributes.
    #[allow(clippy::too_many_arguments)]
    fn shape(
        &mut self,
        id: u32,
        name: &str,
        rect: Rect,
        geom: &str,
        color: Option<Color>,
        stroke: Color,
        width: f32,
        dashed: bool,
    ) {
        let adjustments = if geom == "capsule" {
            r#"<a:avLst><a:gd name="adj" fmla="val 50000"/></a:avLst>"#
        } else {
            "<a:avLst/>"
        };
        let geom = if geom == "capsule" { "roundRect" } else { geom };
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="{geom}">{adjustments}</a:prstGeom>{}{}</p:spPr></p:sp>"#,
            esc(name), self.transform(rect), fill(color), self.line(stroke, width, dashed, false)));
    }

    fn point(&self, point: Vec2) -> String {
        let point = self.rotation.map_or(point, |rotation| {
            rotate_around(point, rotation.center, rotation.degrees)
        });
        format!(
            r#"<a:pt x="{}" y="{}"/>"#,
            self.emu(point.x - self.frame.min.x),
            self.emu(point.y - self.frame.min.y)
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn path(
        &mut self,
        name: &str,
        points: &[Vec2],
        cubic: bool,
        color: Color,
        width: f32,
        dashed: bool,
        arrow: bool,
    ) {
        let id = self.id();
        let mut path = format!("<a:moveTo>{}</a:moveTo>", self.point(points[0]));
        if cubic {
            path.push_str(&format!(
                "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                self.point(points[1]),
                self.point(points[2]),
                self.point(points[3])
            ));
        } else {
            for point in &points[1..] {
                path.push_str(&format!("<a:lnTo>{}</a:lnTo>", self.point(*point)));
            }
        }
        // PowerPoint repairs custom geometry inside p:cxnSp even though the
        // Open XML SDK accepts it. Preserve exact paths as native freeform
        // shapes instead. They remain editable but are not auto-attached to
        // topic connection sites when the exported deck is rearranged.
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}" fill="none">{path}</a:path></a:pathLst></a:custGeom><a:noFill/>{}</p:spPr></p:sp>"#,
            esc(name), self.width, self.height, self.width, self.height,
            self.line(color, width, dashed, arrow)));
    }

    fn quadratic(&mut self, name: &str, points: [Vec2; 5], color: Color, width: f32) {
        let id = self.id();
        let path = format!(
            "<a:moveTo>{}</a:moveTo><a:quadBezTo>{}{}</a:quadBezTo><a:quadBezTo>{}{}</a:quadBezTo>",
            self.point(points[0]),
            self.point(points[1]),
            self.point(points[2]),
            self.point(points[3]),
            self.point(points[4])
        );
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}" fill="none">{path}</a:path></a:pathLst></a:custGeom><a:noFill/>{}</p:spPr></p:sp>"#,
            esc(name), self.width, self.height, self.width, self.height,
            self.line(color, width, false, false)));
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        name: &str,
        rect: Rect,
        text: &str,
        size: f32,
        family: &str,
        color: Color,
        bold: bool,
        italic: bool,
        underline: bool,
        strike: bool,
        align: TextAlign,
    ) {
        let id = self.id();
        let size = (size * self.scale / 127.0).round().clamp(100.0, 400_000.0) as u32;
        let family = esc(family
            .split(',')
            .next()
            .unwrap_or("Segoe UI")
            .trim()
            .trim_matches('"'));
        let align = match align {
            TextAlign::Left => "l",
            TextAlign::Center => "ctr",
            TextAlign::Right => "r",
        };
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="{align}"/><a:r><a:rPr lang="en-US" sz="{size}" b="{}" i="{}" u="{}" strike="{}">{}<a:latin typeface="{family}"/><a:ea typeface="{family}"/><a:cs typeface="{family}"/></a:rPr><a:t>{}</a:t></a:r><a:endParaRPr sz="{size}"/></a:p></p:txBody></p:sp>"#,
            esc(name), self.transform(rect), u8::from(bold), u8::from(italic),
            if underline { "sng" } else { "none" }, if strike { "sngStrike" } else { "noStrike" },
            fill(Some(color)), esc(text)));
    }

    fn rich_label_line(
        &mut self,
        layout: &thinoda_core::label_style::LabelLayout,
        line: &thinoda_core::label_style::LabelLine,
        style: &thinoda_core::label_style::LabelStyle,
        color: Color,
        opacity: f32,
    ) {
        let id = self.id();
        let left = if line.align == layout.align {
            layout.frame.min.x
        } else {
            line.rect.min.x
        };
        let rect = Rect::from_min_size(
            Vec2::new(left, line.rect.min.y),
            Vec2::new(
                (layout.frame.max().x - left).max(line.rect.size.x),
                line.rect.size.y,
            ),
        );
        let align = match line.align {
            TextAlign::Left => "l",
            TextAlign::Center => "ctr",
            TextAlign::Right => "r",
        };
        let mut runs = String::new();
        for run in &line.runs {
            runs.push_str(&self.rich_run(
                &run.text,
                &run.style,
                layout.size,
                style,
                color,
                opacity,
            ));
        }
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Label"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="{align}"/>{runs}</a:p></p:txBody></p:sp>"#,
            self.transform(rect),
        ));
    }

    fn rich_run(
        &self,
        text: &str,
        run: &thinoda_core::InlineTextStyle,
        base_size: f32,
        style: &thinoda_core::label_style::LabelStyle,
        color: Color,
        opacity: f32,
    ) -> String {
        use thinoda_core::rich_text::InlineBaseline;

        let size = (thinoda_core::label_style::run_font_size(base_size, run) * self.scale / 127.0)
            .round()
            .clamp(100.0, 400_000.0) as u32;
        let family = esc(run
            .font_family
            .as_deref()
            .or(style.font_family.as_deref())
            .unwrap_or("Segoe UI")
            .split(',')
            .next()
            .unwrap_or("Segoe UI")
            .trim()
            .trim_matches('"'));
        let baseline = match run.baseline {
            Some(InlineBaseline::Subscript) => r#" baseline="-25000""#,
            Some(InlineBaseline::Superscript) => r#" baseline="30000""#,
            _ => "",
        };
        let color = run.color.map_or(color, |value| {
            Color::rgba(
                value.r,
                value.g,
                value.b,
                (f32::from(value.a) * opacity.clamp(0.0, 1.0)).round() as u8,
            )
        });
        let preserve =
            if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
                r#" xml:space="preserve""#
            } else {
                ""
            };
        format!(
            r#"<a:r><a:rPr lang="en-US" sz="{size}" b="{}" i="{}" u="{}" strike="{}"{baseline}>{}<a:latin typeface="{family}"/><a:ea typeface="{family}"/><a:cs typeface="{family}"/></a:rPr><a:t{preserve}>{}</a:t></a:r>"#,
            u8::from(run.bold.unwrap_or(style.bold)),
            u8::from(run.italic.unwrap_or(style.italic)),
            if run.underline.unwrap_or(style.underline) {
                "sng"
            } else {
                "none"
            },
            if run.strikethrough.unwrap_or(style.strikethrough) {
                "sngStrike"
            } else {
                "noStrike"
            },
            fill(Some(color)),
            esc(text),
        )
    }

    fn rich_card_title(
        &mut self,
        text: &str,
        rich: &thinoda_core::InlineText,
        layout: &thinoda_core::label_style::LabelLayout,
        style: &thinoda_core::label_style::LabelStyle,
        color: Color,
    ) -> Result<(), IoError> {
        use thinoda_core::{InlineTextStyle, ListKind};

        let id = self.id();
        let top = layout
            .lines
            .first()
            .map_or(layout.frame.min.y, |line| line.rect.min.y);
        let rect = Rect::from_min_size(
            Vec2::new(layout.frame.min.x, top),
            Vec2::new(
                layout.frame.size.x,
                (layout.frame.max().y - top)
                    .max(layout.block.size.y)
                    .max(layout.line_height),
            ),
        );
        let align = match style.align {
            TextAlign::Left => "l",
            TextAlign::Center => "ctr",
            TextAlign::Right => "r",
        };
        let line_spacing = (layout.line_height * self.scale / 127.0)
            .round()
            .clamp(1.0, 158_400.0) as u32;
        let default_size = (layout.size * self.scale / 127.0)
            .round()
            .clamp(100.0, 400_000.0) as u32;
        let family = esc(style
            .font_family
            .as_deref()
            .unwrap_or("Segoe UI")
            .split(',')
            .next()
            .unwrap_or("Segoe UI")
            .trim()
            .trim_matches('"'));
        let defaults = format!(
            r#"<a:defRPr lang="en-US" sz="{default_size}" b="{}" i="{}" u="{}" strike="{}">{}<a:latin typeface="{family}"/><a:ea typeface="{family}"/><a:cs typeface="{family}"/></a:defRPr>"#,
            u8::from(style.bold),
            u8::from(style.italic),
            if style.underline { "sng" } else { "none" },
            if style.strikethrough {
                "sngStrike"
            } else {
                "noStrike"
            },
            fill(Some(color)),
        );
        let mut numbered_prefixes = HashMap::new();
        let mut paragraph_left = vec![None; text.split('\n').count()];
        for line in &layout.lines {
            let index = line.paragraph_index.ok_or_else(|| {
                IoError::Invalid("rich card layout is missing a paragraph index".into())
            })?;
            let left = paragraph_left.get_mut(index).ok_or_else(|| {
                IoError::Invalid("rich card layout paragraph index is out of range".into())
            })?;
            if left.is_none() {
                *left = Some(line.rect.min.x);
            }
        }
        let mut index = 0;
        while index < rich.paragraphs.len() {
            if rich.paragraphs[index].list != ListKind::Numbered {
                index += 1;
                continue;
            }
            let first = index;
            index += 1;
            while index < rich.paragraphs.len()
                && rich.paragraphs[index].list == ListKind::Numbered
                && rich.paragraphs[index].index == rich.paragraphs[index - 1].index + 1
            {
                index += 1;
            }
            let prefix_chars = (index - first).to_string().len() + 2;
            for paragraph in &rich.paragraphs[first..index] {
                numbered_prefixes.insert(paragraph.index as usize, prefix_chars);
            }
        }
        let mut paragraphs = String::new();
        let mut scalar = 0usize;
        let mut run_index = 0usize;
        let mut previous_list = None;
        let mut explicit_numbering = false;
        let mut number = 0usize;
        for (index, paragraph) in text.split('\n').enumerate() {
            let list = rich
                .paragraphs
                .iter()
                .find(|p| p.index as usize == index)
                .map(|p| p.list);
            let bullet = match list {
                Some(ListKind::Bulleted) => "<a:buChar char=\"•\"/>".to_owned(),
                Some(ListKind::Numbered) if explicit_numbering => {
                    number += 1;
                    format!(r#"<a:buAutoNum type="arabicPeriod" startAt="{number}"/>"#)
                }
                Some(ListKind::Numbered) if previous_list == list => {
                    number += 1;
                    r#"<a:buAutoNum type="arabicPeriod"/>"#.to_owned()
                }
                Some(ListKind::Numbered) => {
                    number = 1;
                    r#"<a:buAutoNum type="arabicPeriod" startAt="1"/>"#.to_owned()
                }
                None => "<a:buNone/>".to_owned(),
            };
            if list != Some(ListKind::Numbered) {
                explicit_numbering = false;
            } else if paragraph.is_empty() {
                // PowerPoint skips empty items and does not continue after a non-1 startAt.
                explicit_numbering = true;
            }
            previous_list = list;
            let (paragraph_align, indent) = if list.is_some() {
                let left = paragraph_left[index].ok_or_else(|| {
                    IoError::Invalid("rich card layout is missing a list paragraph".into())
                })?;
                let prefix_chars = numbered_prefixes.get(&index).copied().unwrap_or(2);
                let prefix = self
                    .emu(
                        style.size() * thinoda_core::label_style::GLYPH_WIDTH * prefix_chars as f32,
                    )
                    .clamp(1, 51_206_400);
                let offset = self.emu((left - layout.frame.min.x).max(0.0));
                let margin = offset.saturating_add(prefix).min(51_206_400);
                ("l", format!(r#" marL="{margin}" indent="-{prefix}""#))
            } else {
                (align, String::new())
            };
            let mut runs = String::new();
            let mut segment = String::new();
            let mut segment_style = InlineTextStyle::default();
            for ch in paragraph.chars() {
                while run_index < rich.runs.len() && rich.runs[run_index].end as usize <= scalar {
                    run_index += 1;
                }
                let current = rich
                    .runs
                    .get(run_index)
                    .filter(|run| run.start as usize <= scalar && scalar < run.end as usize)
                    .map_or_else(InlineTextStyle::default, |run| run.style.clone());
                if !segment.is_empty() && segment_style != current {
                    runs.push_str(&self.rich_run(
                        &segment,
                        &segment_style,
                        layout.size,
                        style,
                        color,
                        1.0,
                    ));
                    segment.clear();
                }
                segment_style = current;
                segment.push(ch);
                scalar += 1;
            }
            if !segment.is_empty() {
                runs.push_str(&self.rich_run(
                    &segment,
                    &segment_style,
                    layout.size,
                    style,
                    color,
                    1.0,
                ));
            }
            scalar += 1;
            paragraphs.push_str(&format!(
                r#"<a:p><a:pPr algn="{paragraph_align}"{indent}><a:lnSpc><a:spcPts val="{line_spacing}"/></a:lnSpc>{bullet}{defaults}</a:pPr>{runs}<a:endParaRPr sz="{default_size}"/></a:p>"#
            ));
        }
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Card title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="t"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"#,
            self.transform(rect),
        ));
        Ok(())
    }

    fn label(&mut self, rect: Rect, value: &str, size: f32, color: Color) {
        self.text(
            "Label",
            rect,
            value,
            size,
            "Segoe UI",
            color,
            false,
            false,
            false,
            false,
            TextAlign::Center,
        );
    }

    /// Freeform polyline/polygon with optional fill, as an editable custom shape.
    fn poly(
        &mut self,
        name: &str,
        points: &[Vec2],
        closed: bool,
        color: Option<Color>,
        stroke: Option<(Color, f32)>,
        stencil_stroke: Option<super::board::StencilStrokeGeometry>,
    ) -> Result<(), IoError> {
        if points.is_empty() {
            return Ok(());
        }
        let id = self.id();
        let coordinates: Vec<_> = points
            .iter()
            .map(|point| {
                let point = self.rotation.map_or(*point, |rotation| {
                    rotate_around(*point, rotation.center, rotation.degrees)
                });
                (
                    self.emu(point.x - self.frame.min.x),
                    self.emu(point.y - self.frame.min.y),
                )
            })
            .collect();
        let (min_x, min_y, max_x, max_y) = coordinates.iter().fold(
            (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
            |(min_x, min_y, max_x, max_y), &(x, y)| {
                (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
            },
        );
        let width = max_x
            .checked_sub(min_x)
            .ok_or_else(|| IoError::Invalid("PowerPoint path width is out of range".into()))?
            .max(1);
        let height = max_y
            .checked_sub(min_y)
            .ok_or_else(|| IoError::Invalid("PowerPoint path height is out of range".into()))?
            .max(1);
        let point = |(x, y): (i64, i64)| format!(r#"<a:pt x="{}" y="{}"/>"#, x - min_x, y - min_y);
        let mut path = format!("<a:moveTo>{}</a:moveTo>", point(coordinates[0]));
        for &coordinate in &coordinates[1..] {
            path.push_str(&format!("<a:lnTo>{}</a:lnTo>", point(coordinate)));
        }
        if closed {
            path.push_str("<a:close/>");
        }
        let line = if let Some((color, width)) = stroke {
            let (cap, join) = if let Some(geometry) = stencil_stroke {
                use thinoda_core::stencil::{LineCap, LineJoin};
                let cap = match geometry.cap {
                    LineCap::Flat => "flat",
                    LineCap::Round => "rnd",
                    LineCap::Square => "sq",
                };
                let join = match geometry.join {
                    LineJoin::Miter => {
                        let limit = f64::from(geometry.miter_limit) * 100_000.0;
                        if !limit.is_finite() || !(0.0..=f64::from(i32::MAX)).contains(&limit) {
                            return Err(IoError::Invalid(
                                "stencil miter limit is outside the PPTX range".into(),
                            ));
                        }
                        format!(r#"<a:miter lim="{}"/>"#, limit.round() as i32)
                    }
                    LineJoin::Round => "<a:round/>".to_owned(),
                    LineJoin::Bevel => "<a:bevel/>".to_owned(),
                };
                (cap, join)
            } else {
                ("rnd", "<a:round/>".to_owned())
            };
            format!(
                r#"<a:ln w="{}" cap="{cap}">{}{join}</a:ln>"#,
                self.emu(width).clamp(0, 20_116_800),
                fill(Some(color))
            )
        } else {
            "<a:ln><a:noFill/></a:ln>".to_owned()
        };
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{min_x}" y="{min_y}"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{width}" h="{height}"{}>{path}</a:path></a:pathLst></a:custGeom>{}{line}</p:spPr></p:sp>"#,
            esc(name),
            if color.is_some() { "" } else { r#" fill="none""# },
            fill(color)));
        Ok(())
    }

    /// Closed polygon with a gradient fill. The shape box is the polygon's
    /// bounds, so DrawingML stretches the gradient over it; rotated linear and
    /// radial gradients are approximated by their angle and the box centre.
    fn gradient_poly(
        &mut self,
        name: &str,
        points: &[Vec2],
        paint: &thinoda_core::shape_style::ShapePaint,
    ) {
        use thinoda_core::shape_style::ShapePaint;
        if points.len() < 3 {
            return;
        }
        let (min, max) = points.iter().fold(
            (
                Vec2::new(f32::INFINITY, f32::INFINITY),
                Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY),
            ),
            |(lo, hi), p| {
                (
                    Vec2::new(lo.x.min(p.x), lo.y.min(p.y)),
                    Vec2::new(hi.x.max(p.x), hi.y.max(p.y)),
                )
            },
        );
        let (w, h) = (
            self.emu(max.x - min.x).max(1),
            self.emu(max.y - min.y).max(1),
        );
        let id = self.id();
        let point = |p: Vec2| {
            format!(
                r#"<a:pt x="{}" y="{}"/>"#,
                self.emu(p.x - min.x),
                self.emu(p.y - min.y)
            )
        };
        let mut path = format!("<a:moveTo>{}</a:moveTo>", point(points[0]));
        for p in &points[1..] {
            path.push_str(&format!("<a:lnTo>{}</a:lnTo>", point(*p)));
        }
        path.push_str("<a:close/>");
        let stop = |position: u32, color: Color| {
            format!(
                r#"<a:gs pos="{position}"><a:srgbClr val="{:02X}{:02X}{:02X}"><a:alpha val="{}"/></a:srgbClr></a:gs>"#,
                color.r,
                color.g,
                color.b,
                u32::from(color.a) * 100_000 / 255
            )
        };
        let shade = match *paint {
            ShapePaint::Linear { from, to, .. } => {
                let angle = (to.y - from.y).atan2(to.x - from.x).to_degrees();
                format!(
                    r#"<a:lin ang="{}" scaled="0"/>"#,
                    ((angle * 60_000.0).round() as i64).rem_euclid(21_600_000)
                )
            }
            ShapePaint::Radial { .. } => {
                r#"<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#.to_owned()
            }
        };
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{w}" h="{h}">{path}</a:path></a:pathLst></a:custGeom><a:gradFill rotWithShape="1"><a:gsLst>{}{}</a:gsLst>{shade}</a:gradFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#,
            esc(name),
            self.emu(min.x - self.frame.min.x),
            self.emu(min.y - self.frame.min.y),
            stop(0, paint.start()),
            stop(100_000, paint.end()),
        ));
    }

    fn rectangle_sides(
        &mut self,
        name: &str,
        paths: &[thinoda_core::board::RectangleSidePath],
        color: Color,
        width: f32,
    ) {
        let mut path = String::new();
        for side_path in paths {
            let Some(first) = side_path.points.first() else {
                continue;
            };
            path.push_str(&format!("<a:moveTo>{}</a:moveTo>", self.point(*first)));
            for point in &side_path.points[1..] {
                path.push_str(&format!("<a:lnTo>{}</a:lnTo>", self.point(*point)));
            }
        }
        if path.is_empty() {
            return;
        }
        let id = self.id();
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}" fill="none">{path}</a:path></a:pathLst></a:custGeom><a:noFill/><a:ln w="{}" cap="sq">{}<a:miter/></a:ln></p:spPr></p:sp>"#,
            esc(name),
            self.width,
            self.height,
            self.width,
            self.height,
            self.emu(width).clamp(0, 20_116_800),
            fill(Some(color)),
        ));
    }

    fn board_object(
        &mut self,
        sheet: &thinoda_core::Sheet,
        item: &thinoda_core::SceneItem,
        object: &thinoda_core::board::CanvasObject,
        background: Color,
        dark: bool,
        visual: VisualExportContext,
    ) -> Result<(), IoError> {
        for prim in super::board::object_prims(item, object, background, dark, visual) {
            match prim {
                super::board::Prim::Path {
                    points,
                    closed,
                    fill,
                    stroke,
                    stencil_stroke,
                    ..
                } => self.poly(
                    &format!("Canvas object {}", object.id),
                    &points,
                    closed,
                    fill,
                    stroke,
                    stencil_stroke,
                )?,
                super::board::Prim::Gradient { points, paint } => {
                    self.gradient_poly(&format!("Canvas object {}", object.id), &points, &paint)
                }
                super::board::Prim::RectangleSides {
                    paths,
                    stroke,
                    width,
                } => self.rectangle_sides(
                    &format!("Canvas object {}", object.id),
                    &paths,
                    stroke,
                    width,
                ),
                super::board::Prim::Circle {
                    center,
                    radius,
                    fill,
                    stroke,
                    width,
                } => {
                    if radius > 0.0 {
                        let id = self.id();
                        self.shape(
                            id,
                            &format!("Canvas object {}", object.id),
                            Rect::from_center_size(center, Vec2::new(radius * 2.0, radius * 2.0)),
                            "ellipse",
                            fill,
                            stroke,
                            width,
                            false,
                        );
                    }
                }
                super::board::Prim::Quadratic {
                    points,
                    stroke,
                    width,
                } => self.quadratic(
                    &format!("Canvas object {}", object.id),
                    points,
                    stroke,
                    width,
                ),
                super::board::Prim::Text {
                    rect,
                    pivot,
                    rotation,
                    lines,
                    size,
                    color,
                    backdrop,
                    group_backdrop: _,
                } => {
                    let previous_rotation = self.rotation;
                    self.rotation = (rotation != 0.0).then_some(Rotation {
                        center: pivot,
                        degrees: rotation,
                    });
                    if let Some(backdrop) = backdrop {
                        let id = self.id();
                        self.shape(
                            id,
                            "Connector label background",
                            rect,
                            "roundRect",
                            Some(backdrop),
                            Color::TRANSPARENT,
                            0.0,
                            false,
                        );
                    }
                    let line_height = size * 1.25;
                    let top = rect.center().y - line_height * lines.len() as f32 / 2.0;
                    for (index, line) in lines.iter().enumerate() {
                        self.label(
                            Rect::from_min_size(
                                Vec2::new(rect.min.x, top + line_height * index as f32),
                                Vec2::new(rect.size.x, line_height),
                            ),
                            line,
                            size,
                            color,
                        );
                    }
                    self.rotation = previous_rotation;
                }
                super::board::Prim::StyledLabel {
                    layout,
                    style,
                    color,
                    opacity,
                } => {
                    if layout.lines.is_empty() {
                        continue;
                    }
                    let previous_rotation = self.rotation;
                    self.rotation = (layout.rotation != 0.0).then_some(Rotation {
                        center: layout.pivot,
                        degrees: layout.rotation,
                    });
                    let fade = |c: Color| {
                        Color::rgba(
                            c.r,
                            c.g,
                            c.b,
                            (f32::from(c.a) * opacity.clamp(0.0, 1.0)).round() as u8,
                        )
                    };
                    if style.background.is_some() || style.border.is_some() {
                        let id = self.id();
                        self.shape(
                            id,
                            "Label background",
                            layout.box_rect(),
                            "rect",
                            style.background.map(fade),
                            style.border.map_or(Color::TRANSPARENT, fade),
                            if style.border.is_some() { 1.0 } else { 0.0 },
                            false,
                        );
                    }
                    let family = style.font_family.as_deref().unwrap_or("Segoe UI");
                    for line in &layout.lines {
                        if !line.runs.is_empty() {
                            self.rich_label_line(&layout, line, &style, color, opacity);
                            continue;
                        }
                        self.text(
                            "Label",
                            Rect::from_min_size(
                                Vec2::new(layout.frame.min.x, line.rect.min.y),
                                Vec2::new(layout.frame.size.x, line.rect.size.y),
                            ),
                            &line.text,
                            layout.size,
                            family,
                            color,
                            style.bold,
                            style.italic,
                            style.underline,
                            style.strikethrough,
                            layout.align,
                        );
                    }
                    self.rotation = previous_rotation;
                }
            }
        }
        if object.smart.is_some() {
            self.smart_object(sheet, object, visual)?;
        }
        Ok(())
    }

    fn smart_object(
        &mut self,
        sheet: &thinoda_core::Sheet,
        object: &thinoda_core::board::CanvasObject,
        visual: VisualExportContext,
    ) -> Result<(), IoError> {
        let Some(scene) = super::smart_scene(sheet, object, visual.as_of()) else {
            self.label(
                object.rect,
                "Smart Object data or definition is unavailable",
                12.0,
                Color::rgb(155, 28, 28),
            );
            return Ok(());
        };
        let rotate_pt = |p: [f64; 2]| -> Vec2 {
            let v = Vec2::new(p[0] as f32, p[1] as f32);
            if object.rotation.abs() > 1e-4 {
                thinoda_core::board::rotate_around(v, object.rect.center(), object.rotation)
            } else {
                v
            }
        };
        for mark in &scene.marks {
            match mark {
                thinoda_core::smart_view::SmartMark::Rect { bounds, fill, .. } => {
                    if object.rotation.abs() > 1e-4 {
                        let pts = vec![
                            rotate_pt([bounds.x, bounds.y]),
                            rotate_pt([bounds.x + bounds.width, bounds.y]),
                            rotate_pt([bounds.x + bounds.width, bounds.y + bounds.height]),
                            rotate_pt([bounds.x, bounds.y + bounds.height]),
                        ];
                        self.poly("Smart Object mark", &pts, true, Some(*fill), None, None)?;
                    } else {
                        let id = self.id();
                        self.shape(
                            id,
                            "Smart Object mark",
                            Rect::from_min_size(
                                Vec2::new(bounds.x as f32, bounds.y as f32),
                                Vec2::new(
                                    bounds.width.max(0.0) as f32,
                                    bounds.height.max(0.0) as f32,
                                ),
                            ),
                            "rect",
                            Some(*fill),
                            Color::TRANSPARENT,
                            0.0,
                            false,
                        );
                    }
                }
                thinoda_core::smart_view::SmartMark::Path {
                    points,
                    closed,
                    fill,
                    stroke,
                    ..
                } => {
                    let points = points
                        .iter()
                        .map(|point| rotate_pt(*point))
                        .collect::<Vec<_>>();
                    self.poly(
                        "Smart Object path",
                        &points,
                        *closed,
                        *fill,
                        Some((*stroke, 1.5)),
                        None,
                    )?;
                }
                thinoda_core::smart_view::SmartMark::Arc {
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
                        .clamp(2, 128);
                    let mut points = Vec::with_capacity((steps + 1) * 2);
                    for step in 0..=steps {
                        let angle = start_radians
                            + (end_radians - start_radians) * step as f64 / steps as f64;
                        points.push(rotate_pt([
                            center[0] + angle.cos() * outer_radius,
                            center[1] + angle.sin() * outer_radius,
                        ]));
                    }
                    if *inner_radius > 0.0 {
                        for step in (0..=steps).rev() {
                            let angle = start_radians
                                + (end_radians - start_radians) * step as f64 / steps as f64;
                            points.push(rotate_pt([
                                center[0] + angle.cos() * inner_radius,
                                center[1] + angle.sin() * inner_radius,
                            ]));
                        }
                    } else {
                        points.push(rotate_pt(*center));
                    }
                    self.poly("Smart Object arc", &points, true, Some(*fill), None, None)?;
                }
                thinoda_core::smart_view::SmartMark::Point {
                    center,
                    radius,
                    fill,
                    ..
                } => {
                    let id = self.id();
                    let diameter = (*radius * 2.0).max(0.0) as f32;
                    self.shape(
                        id,
                        "Smart Object point",
                        Rect::from_center_size(rotate_pt(*center), Vec2::new(diameter, diameter)),
                        "ellipse",
                        Some(*fill),
                        Color::TRANSPARENT,
                        0.0,
                        false,
                    );
                }
                thinoda_core::smart_view::SmartMark::Axis {
                    start,
                    end,
                    ticks,
                    horizontal,
                    ..
                } => {
                    let start = rotate_pt(*start);
                    let end = rotate_pt(*end);
                    self.path(
                        "Smart Object axis",
                        &[start, end],
                        false,
                        Color::rgb(102, 102, 102),
                        1.0,
                        false,
                        false,
                    );
                    let count = (*ticks).clamp(1, thinoda_core::smart_view::MAX_TICKS_PER_AXIS);
                    for index in 0..=count {
                        let point = start + (end - start) * (index as f32 / count as f32);
                        let tick = point
                            + if *horizontal {
                                Vec2::new(0.0, 4.0)
                            } else {
                                Vec2::new(-4.0, 0.0)
                            };
                        self.path(
                            "Smart Object tick",
                            &[point, tick],
                            false,
                            Color::rgb(102, 102, 102),
                            1.0,
                            false,
                            false,
                        );
                    }
                }
                thinoda_core::smart_view::SmartMark::Legend { bounds, color, .. } => {
                    let id = self.id();
                    let c = rotate_pt([
                        bounds.x + bounds.width * 0.5,
                        bounds.y + bounds.height * 0.5,
                    ]);
                    self.shape(
                        id,
                        "Smart Object legend",
                        Rect::from_center_size(
                            c,
                            Vec2::new(bounds.width.max(0.0) as f32, bounds.height.max(0.0) as f32),
                        ),
                        "rect",
                        Some(*color),
                        Color::TRANSPARENT,
                        0.0,
                        false,
                    );
                }
            }
        }
        for run in &scene.text_runs {
            let center = rotate_pt([
                run.bounds.x + run.bounds.width * 0.5,
                run.bounds.y + run.bounds.height * 0.5,
            ]);
            self.label(
                Rect::from_center_size(
                    center,
                    Vec2::new(
                        run.bounds.width.max(0.0) as f32,
                        run.bounds.height.max(0.0) as f32,
                    ),
                ),
                &run.text,
                11.0,
                run.color.unwrap_or(Color::rgb(34, 34, 34)),
            );
        }
        if scene.placeholder {
            self.label(
                object.rect,
                &scene.accessible_summary,
                12.0,
                Color::rgb(155, 28, 28),
            );
        }
        Ok(())
    }
}

#[expect(clippy::too_many_arguments)]
pub(crate) fn editable_slide(
    source: &Sheet,
    sheet: &Sheet,
    resolved: &ResolvedPresentationSlide,
    options: &ExportOptions,
    slide_number: usize,
    size: (u64, u64),
    mut image_budget: usize,
    visual: VisualExportContext,
) -> Result<NativeSlide, IoError> {
    crate::render::validate_equation_notes(sheet)?;
    let dimensions = thinoda_core::images::validate_visual(sheet).map_err(IoError::Invalid)?;
    let text = ExportText::new(sheet, options.dark, crate::fonts::database())?;
    let layout = &resolved.layout;
    let (width, height) = size;
    let mut draw = Drawing {
        xml: String::new(),
        next_id: 2,
        frame: resolved.frame,
        scale: width as f32 / resolved.frame.size.x,
        width,
        height,
        rotation: None,
    };
    let topic_ids: HashMap<TopicId, u32> = layout.order.iter().map(|id| (*id, draw.id())).collect();
    let grey = Color::rgb(0x77, 0x77, 0x77);
    let page = Theme::for_settings(&sheet.theme).background(&sheet.theme, options.dark);
    let scene = thinoda_core::build_scene(sheet, layout);
    let has_board_semantics = source.uses_board_semantics();
    for zone in &resolved.zones {
        let id = draw.id();
        let color = zone.color.unwrap_or(Color::rgb(0x5D, 0x7A, 0x91));
        let fill = super::zone_export_fill(zone);
        let title_color = super::frame_title_color(color, fill, page, has_board_semantics);
        draw.shape(
            id,
            &zone.name,
            zone.frame,
            "roundRect",
            Some(fill),
            color,
            1.0,
            false,
        );
        draw.label(
            Rect::from_min_size(
                zone.frame.min + Vec2::new(8.0, 3.0),
                Vec2::new(zone.frame.size.x - 16.0, 18.0),
            ),
            &zone.name,
            12.0,
            title_color,
        );
    }
    for (item, object) in super::board::band_items(sheet, &scene, thinoda_core::SceneBand::BelowMap)
    {
        let object = &*object;
        draw.board_object(sheet, item, object, page, options.dark, visual)?;
    }
    for boundary in &layout.boundaries {
        let source = sheet
            .boundaries
            .iter()
            .find(|b| b.id == boundary.id)
            .ok_or_else(|| IoError::Invalid("missing native boundary".into()))?;
        let color = source.color.unwrap_or(Color::rgb(0x8A, 0x9B, 0xB0));
        let id = draw.id();
        draw.shape(
            id,
            "Boundary",
            boundary.rect,
            "roundRect",
            Some(Color::rgba(
                color.r,
                color.g,
                color.b,
                (f32::from(color.a) * 0.12).round() as u8,
            )),
            color,
            1.0,
            true,
        );
        if let Some(title) = source.display_title() {
            let title = title.as_ref();
            draw.label(
                Rect::from_min_size(
                    boundary.rect.min + Vec2::new(6.0, 2.0),
                    Vec2::new(boundary.rect.size.x - 12.0, 18.0),
                ),
                title,
                12.0,
                grey,
            );
        }
    }
    for c in &layout.connectors {
        let points = match c.kind {
            ConnectorKind::Straight => vec![c.start, c.end],
            ConnectorKind::Curve => {
                let delta = c.end - c.start;
                let offset = if c.vertical {
                    Vec2::new(0.0, delta.y * 0.5)
                } else {
                    Vec2::new(delta.x * 0.5, 0.0)
                };
                vec![c.start, c.start + offset, c.end - offset, c.end]
            }
            ConnectorKind::Elbow
            | ConnectorKind::RoundedElbow
            | ConnectorKind::Tree
            | ConnectorKind::Brace => {
                let mid = (c.start + c.end) * 0.5;
                if c.vertical {
                    vec![
                        c.start,
                        Vec2::new(c.start.x, mid.y),
                        Vec2::new(c.end.x, mid.y),
                        c.end,
                    ]
                } else {
                    vec![
                        c.start,
                        Vec2::new(mid.x, c.start.y),
                        Vec2::new(mid.x, c.end.y),
                        c.end,
                    ]
                }
            }
        };
        draw.path(
            "Branch connector",
            &points,
            c.kind == ConnectorKind::Curve,
            c.color,
            c.width,
            false,
            false,
        );
    }
    for relationship in &layout.relationships {
        let source = sheet
            .relationships
            .iter()
            .find(|r| r.id == relationship.id)
            .ok_or_else(|| IoError::Invalid("missing native relationship".into()))?;
        draw.path(
            "Relationship",
            &[
                relationship.start,
                relationship.c1,
                relationship.c2,
                relationship.end,
            ],
            true,
            source.color.unwrap_or(grey),
            1.0,
            true,
            true,
        );
        let title = source.display_title();
        if !title.is_empty() {
            let size = Vec2::new((title.chars().count() as f32 * 7.0).max(10.0), 18.0);
            draw.label(
                Rect::from_center_size(relationship.mid, size),
                &title,
                12.0,
                grey,
            );
        }
    }
    for summary in &layout.summaries {
        draw.path(
            "Summary bracket",
            &[summary.start, summary.tip, summary.end],
            false,
            grey,
            2.0,
            false,
            false,
        );
    }
    let mut media = Vec::new();
    let mut image_relationships = HashMap::new();
    let mut relationships = String::from(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    );
    for id in &layout.order {
        let tl = &layout.topics[id];
        let topic = sheet
            .topic(*id)
            .ok_or_else(|| IoError::Invalid("missing native topic".into()))?;
        draw.rotation = topic
            .card
            .as_ref()
            .filter(|card| topic.parent.is_none() && card.rotation != 0.0)
            .map(|card| Rotation {
                center: tl.rect.center(),
                degrees: card.rotation,
            });
        let s = &tl.style;
        let card = topic
            .card
            .as_ref()
            .filter(|card| topic.parent.is_none() && super::board::export_card_background(card));
        let card_fill = card.and_then(|card| super::board::card_fill(card, options.dark));
        let mut stroke = s.border_color.unwrap_or(s.line_color);
        let stroke_width = if s.border_width > 0.0 {
            s.border_width
        } else {
            s.line_width
        };
        let mut geometry = match s.shape {
            TopicShape::RoundedRect => "roundRect",
            TopicShape::Rect => "rect",
            TopicShape::Ellipse => "ellipse",
            TopicShape::Capsule => "capsule",
            TopicShape::Diamond => "diamond",
            TopicShape::None | TopicShape::Underline => "rect",
        };
        let mut simple = matches!(s.shape, TopicShape::None | TopicShape::Underline);
        let mut topic_fill = s.fill;
        let mut text_color = s.text_color;
        if let Some(card) = card {
            geometry = "rect";
            simple = false;
            topic_fill = card_fill;
            stroke = match (card.kind, card_fill) {
                (CardKind::Sticky, Some(fill)) => super::board::card_edge(fill),
                _ => Color::TRANSPARENT,
            };
            if let Some(fill) = card_fill {
                text_color = topic
                    .style
                    .text_color
                    .unwrap_or_else(|| Color::highest_contrast_on(fill.over(page)));
            }
        }
        draw.shape(
            topic_ids[id],
            &format!("Topic {id}"),
            tl.rect,
            geometry,
            topic_fill,
            if simple { Color::TRANSPARENT } else { stroke },
            if card.is_some() { 1.0 } else { stroke_width },
            false,
        );
        if simple {
            draw.path(
                "Topic underline",
                &[Vec2::new(tl.rect.min.x, tl.rect.max().y), tl.rect.max()],
                false,
                stroke,
                stroke_width,
                false,
                false,
            );
        }
        if let (Some(rect), Some(reference)) = (tl.image_rect, topic.image.as_deref()) {
            let size = dimensions
                .get(reference)
                .ok_or_else(|| IoError::Invalid("missing native image dimensions".into()))?;
            let scale = (rect.size.x / size.x).min(rect.size.y / size.y);
            let rect = Rect::from_center_size(rect.center(), *size * scale);
            let relationship_id = if let Some(id) = image_relationships.get(reference) {
                *id
            } else {
                let resource = sheet.resources.get(reference).map_err(IoError::Invalid)?;
                let image = super::visual_image(resource, &mut image_budget)?;
                let extension = match image.media_type {
                    "image/png" => "png",
                    "image/jpeg" => "jpg",
                    other => {
                        return Err(IoError::Invalid(format!(
                            "editable PowerPoint does not support image type {other}"
                        )));
                    }
                };
                let image_number = media.len() + 1;
                let relationship_id = image_number + 1;
                let filename = format!("slide{slide_number}-photo{image_number}.{extension}");
                relationships.push_str(&format!(r#"<Relationship Id="rId{relationship_id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/{filename}"/>"#));
                media.push((format!("ppt/media/{filename}"), image.bytes.into_owned()));
                image_relationships.insert(reference, relationship_id);
                relationship_id
            };
            let id = draw.id();
            draw.xml.push_str(&format!(
                r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Topic photo"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId{relationship_id}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
                draw.transform(rect)));
        }
        let family = s.font_family.as_deref().unwrap_or("Segoe UI");
        let markup = topic
            .title_syntax
            .as_ref()
            .filter(|syntax| syntax.validate().is_ok() && topic.inline_text.is_empty())
            .map(|syntax| {
                thinoda_core::markup::parse(&topic.title, syntax.profile).styled_projection()
            });
        if let Some((visible, inline)) = markup {
            // Markup titles become editable runs; math keeps linear source.
            let style = thinoda_core::label_style::card_title_style(s);
            let rich = thinoda_core::label_style::layout_rich_in_frame(
                &style,
                tl.title_rect,
                &visible,
                &inline,
            );
            draw.rich_card_title(&visible, &inline, &rich, &style, text_color)?;
        } else if !topic.inline_text.is_empty() {
            let style = thinoda_core::label_style::card_title_style(s);
            let rich = thinoda_core::label_style::layout_rich_in_frame(
                &style,
                tl.title_rect,
                &topic.title,
                &topic.inline_text,
            );
            draw.rich_card_title(&topic.title, &topic.inline_text, &rich, &style, text_color)?;
        } else {
            let block = text.topic(*id);
            for (index, line) in block.lines.iter().enumerate() {
                let rect = Rect::from_min_size(
                    Vec2::new(
                        tl.title_rect.min.x,
                        tl.title_rect.min.y + index as f32 * block.line_height,
                    ),
                    Vec2::new(tl.title_rect.size.x, block.line_height),
                );
                draw.text(
                    &format!("Topic {id} text line {index}"),
                    rect,
                    &line.text,
                    s.font_size,
                    family,
                    text_color,
                    s.bold,
                    s.italic,
                    s.underline,
                    s.strikethrough,
                    s.align,
                );
            }
        }
        if let Some((number, rect)) = &tl.number {
            draw.text(
                "Structural number",
                *rect,
                number,
                s.font_size,
                family,
                s.text_color,
                s.bold,
                false,
                false,
                false,
                TextAlign::Center,
            );
        }
        for (index, (marker, rect)) in tl.markers.iter().enumerate() {
            let color = topic
                .marker_colors
                .get(&index)
                .copied()
                .unwrap_or(s.text_color);
            draw.label(*rect, thinoda_core::markers::glyph(marker), 14.0, color);
        }
        for (label, rect) in &tl.labels {
            let id = draw.id();
            draw.shape(
                id,
                "Label background",
                *rect,
                "roundRect",
                Some(Color::rgb(238, 238, 238)),
                Color::TRANSPARENT,
                0.0,
                false,
            );
            draw.label(*rect, label, 10.0, Color::rgb(51, 51, 51));
        }
        for (icon, rect) in &tl.icons {
            draw.label(
                *rect,
                match icon {
                    Icon::Link => "↗",
                    Icon::Notes => "≡",
                },
                12.0,
                s.text_color,
            );
        }
        if let Some(rect) = tl.todo_rect {
            let id = draw.id();
            draw.shape(
                id,
                "To-do checkbox",
                rect,
                "rect",
                None,
                s.text_color,
                1.0,
                false,
            );
            if topic.todo == Some(true) {
                draw.path(
                    "To-do check",
                    &[
                        rect.min + rect.size * 0.2,
                        Vec2::new(rect.center().x, rect.max().y - rect.size.y * 0.2),
                        rect.max() - rect.size * 0.2,
                    ],
                    false,
                    s.text_color,
                    1.5,
                    false,
                    false,
                );
            }
        }
        if let (Some(progress), Some(rect)) = (tl.todo_progress, tl.todo_rect)
            && progress.nested
            && progress.total > 0
        {
            let id = draw.id();
            let filled = Rect::from_min_size(
                rect.min,
                Vec2::new(
                    rect.size.x * progress.completed as f32 / progress.total as f32,
                    rect.size.y,
                ),
            );
            draw.shape(
                id,
                "To-do progress",
                filled,
                "rect",
                Some(s.text_color),
                Color::TRANSPARENT,
                0.0,
                false,
            );
        }
        draw.rotation = None;
    }
    for (item, object) in super::board::band_items(sheet, &scene, thinoda_core::SceneBand::AboveMap)
    {
        let object = &*object;
        draw.board_object(sheet, item, object, page, options.dark, visual)?;
    }
    if sheet
        .sankey
        .as_ref()
        .is_some_and(|settings| settings.color_scale)
        && let Some(bounds) = super::sankey_scale_legend_in_frame(resolved.frame)
    {
        let border = if options.dark {
            Color::rgb(0x75, 0x7B, 0x86)
        } else {
            Color::rgb(0xB0, 0xB7, 0xC2)
        };
        let foreground = Color::highest_contrast_on(page);
        let scale = bounds.size.x / 180.0;
        let bar = Rect::from_min_size(
            bounds.min + Vec2::new(8.0, 8.0) * scale,
            Vec2::new(bounds.size.x - 16.0 * scale, 8.0 * scale),
        );
        let id = draw.id();
        draw.shape(
            id,
            "Sankey weight color scale legend",
            bounds,
            "rect",
            Some(page),
            border,
            1.0,
            false,
        );
        let steps = thinoda_core::sankey::WEIGHT_COLOR_SCALE_GRADIENT_STEPS;
        for index in 0..steps {
            let rect = Rect::from_min_size(
                Vec2::new(
                    bar.min.x + bar.size.x * index as f32 / steps as f32,
                    bar.min.y,
                ),
                Vec2::new(bar.size.x / steps as f32, bar.size.y),
            );
            let value =
                (index as f64 + 0.5) / steps as f64 * thinoda_core::sankey::WEIGHT_COLOR_SCALE_MAX;
            let id = draw.id();
            draw.shape(
                id,
                "Sankey weight color scale segment",
                rect,
                "rect",
                Some(thinoda_core::sankey::weight_color(value)),
                Color::TRANSPARENT,
                0.0,
                false,
            );
        }
        for (index, mark) in thinoda_core::sankey::WEIGHT_COLOR_SCALE_MARKS
            .into_iter()
            .enumerate()
        {
            let x = bar.min.x + bar.size.x * index as f32 / 4.0;
            let label_width = 28.0 * scale;
            let label_x = match index {
                0 => x,
                4 => x - label_width,
                _ => x - label_width / 2.0,
            };
            draw.text(
                "Sankey weight color scale tick",
                Rect::from_min_size(
                    Vec2::new(label_x, bounds.min.y + 27.0 * scale),
                    Vec2::new(label_width, 13.0 * scale),
                ),
                &format!("{mark:.0}%"),
                10.0 * scale,
                "Segoe UI",
                foreground,
                false,
                false,
                false,
                false,
                TextAlign::Center,
            );
        }
    }
    if let Some(appendix) = crate::render::equation_appendix(sheet, layout)? {
        let start_y = resolved.frame.max().y - appendix.height;
        draw.text(
            "Notes equations heading",
            Rect::from_min_size(
                Vec2::new(resolved.frame.min.x + 16.0, start_y + 4.0),
                Vec2::new(240.0, 24.0),
            ),
            "Notes equations",
            16.0,
            "Segoe UI",
            grey,
            true,
            false,
            false,
            false,
            TextAlign::Center,
        );
        let mut y = start_y + 34.0;
        for row in &appendix.rows {
            for (index, line) in row.title.lines.iter().enumerate() {
                draw.text(
                    &format!("Notes equation topic {} line {index}", row.topic),
                    Rect::from_min_size(
                        Vec2::new(
                            resolved.frame.min.x + 16.0,
                            y + index as f32 * row.title.line_height,
                        ),
                        Vec2::new(line.bounds.size.x, row.title.line_height),
                    ),
                    &line.text,
                    14.0,
                    &row.font_family,
                    row.color,
                    false,
                    false,
                    false,
                    false,
                    TextAlign::Center,
                );
            }
            let origin_x = resolved.frame.min.x + 16.0;
            let origin_y = y + row.equation_y;
            for primitive in &row.layout.primitives {
                match primitive {
                    thinoda_core::equations::Primitive::Glyph {
                        character,
                        x,
                        y,
                        size,
                    } => draw.text(
                        "Equation glyph",
                        Rect::from_min_size(
                            Vec2::new(origin_x + x - size * 0.2, origin_y + y - size * 0.1),
                            Vec2::new(size * 0.62, size * 1.2),
                        ),
                        &character.to_string(),
                        *size,
                        &row.font_family,
                        row.color,
                        false,
                        false,
                        false,
                        false,
                        TextAlign::Center,
                    ),
                    thinoda_core::equations::Primitive::Rule { x, y, width } => draw.path(
                        "Equation fraction rule",
                        &[
                            Vec2::new(origin_x + x, origin_y + y),
                            Vec2::new(origin_x + x + width, origin_y + y),
                        ],
                        false,
                        row.color,
                        1.0,
                        false,
                        false,
                    ),
                }
            }
            y += row.height;
        }
    }
    relationships.push_str("</Relationships>");
    let background = fill(Some(
        Theme::for_settings(&sheet.theme).background(&sheet.theme, options.dark),
    ));
    Ok(NativeSlide {
        shapes: draw.xml,
        media,
        relationships,
        background,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;
    use thinoda_core::{PresentationSource, resolve_presentation_slide, resources::Resource};

    #[test]
    fn editable_polylines_use_tight_bounds_and_local_coordinates() {
        let mut drawing = Drawing {
            xml: String::new(),
            next_id: 1,
            frame: Rect::from_min_size(Vec2::new(10.0, 20.0), Vec2::new(100.0, 100.0)),
            scale: 100.0,
            width: 10_000,
            height: 10_000,
            rotation: None,
        };
        drawing
            .poly(
                "path",
                &[Vec2::new(15.0, 25.0), Vec2::new(35.0, 45.0)],
                false,
                None,
                Some((Color::BLACK, 2.0)),
                None,
            )
            .unwrap();
        assert!(
            drawing
                .xml
                .contains(r#"<a:off x="500" y="500"/><a:ext cx="2000" cy="2000"/>"#)
        );
        assert!(
            drawing
                .xml
                .contains(r#"<a:path w="2000" h="2000" fill="none">"#)
        );
        assert!(drawing.xml.contains(r#"<a:pt x="0" y="0"/>"#));
        assert!(drawing.xml.contains(r#"<a:pt x="2000" y="2000"/>"#));

        drawing.xml.clear();
        drawing
            .poly(
                "horizontal",
                &[Vec2::new(5.0, 25.0), Vec2::new(15.0, 25.0)],
                false,
                None,
                Some((Color::BLACK, 2.0)),
                None,
            )
            .unwrap();
        assert!(
            drawing
                .xml
                .contains(r#"<a:off x="-500" y="500"/><a:ext cx="1000" cy="1"/>"#)
        );
        assert!(
            drawing
                .xml
                .contains(r#"<a:path w="1000" h="1" fill="none">"#)
        );

        drawing.xml.clear();
        drawing
            .poly(
                "vertical",
                &[Vec2::new(15.0, 15.0), Vec2::new(15.0, 35.0)],
                false,
                None,
                Some((Color::BLACK, 2.0)),
                None,
            )
            .unwrap();
        assert!(
            drawing
                .xml
                .contains(r#"<a:off x="500" y="-500"/><a:ext cx="1" cy="2000"/>"#)
        );
        assert!(
            drawing
                .xml
                .contains(r#"<a:path w="1" h="2000" fill="none">"#)
        );
        assert!(drawing.xml.contains(r#"<a:pt x="0" y="0"/>"#));
        assert!(drawing.xml.contains(r#"<a:pt x="0" y="2000"/>"#));

        drawing.xml.clear();
        let error = drawing
            .poly(
                "overflow",
                &[Vec2::new(-f32::MAX, 0.0), Vec2::new(f32::MAX, 0.0)],
                false,
                None,
                Some((Color::BLACK, 2.0)),
                None,
            )
            .unwrap_err();
        assert!(matches!(error, IoError::Invalid(_)));
        assert!(drawing.xml.is_empty());
    }

    #[test]
    fn stencil_poly_uses_drawingml_stroke_geometry_and_rejects_unrepresentable_miters() {
        use super::super::board::StencilStrokeGeometry;
        use thinoda_core::stencil::{LineCap, LineJoin};

        let mut drawing = Drawing {
            xml: String::new(),
            next_id: 1,
            frame: Rect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 100.0)),
            scale: 12_700.0,
            width: 9_144_000,
            height: 6_858_000,
            rotation: None,
        };
        let points = [Vec2::ZERO, Vec2::new(10.0, 20.0), Vec2::new(20.0, 0.0)];
        for (join, cap, expected) in [
            (LineJoin::Miter, LineCap::Flat, r#"<a:miter lim="750000"/>"#),
            (LineJoin::Bevel, LineCap::Square, "<a:bevel/>"),
            (LineJoin::Round, LineCap::Round, "<a:round/>"),
        ] {
            drawing.xml.clear();
            drawing
                .poly(
                    "stencil",
                    &points,
                    true,
                    None,
                    Some((Color::BLACK, 2.0)),
                    Some(StencilStrokeGeometry {
                        join,
                        cap,
                        miter_limit: 7.5,
                    }),
                )
                .unwrap();
            assert!(drawing.xml.contains(expected));
            let cap = match cap {
                LineCap::Flat => "flat",
                LineCap::Square => "sq",
                LineCap::Round => "rnd",
            };
            assert!(drawing.xml.contains(&format!(r#"cap="{cap}""#)));
        }
        for invalid in [-1.0, f32::MAX] {
            let error = drawing
                .poly(
                    "stencil",
                    &points,
                    true,
                    None,
                    Some((Color::BLACK, 2.0)),
                    Some(StencilStrokeGeometry {
                        join: LineJoin::Miter,
                        cap: LineCap::Flat,
                        miter_limit: invalid,
                    }),
                )
                .unwrap_err();
            assert!(error.to_string().contains("miter limit"));
        }
        drawing.xml.clear();
        drawing
            .poly(
                "ordinary",
                &points,
                true,
                None,
                Some((Color::BLACK, 2.0)),
                None,
            )
            .unwrap();
        assert!(drawing.xml.contains(r#"cap="rnd""#));
        assert!(drawing.xml.contains("<a:round/>"));
    }

    #[test]
    fn dashed_stencil_segments_keep_geometry_in_powerpoint() {
        use thinoda_core::{
            ApproxMeasure, CanvasObject, SceneId, ShapeKind, SheetRootMode, layout::layout_sheet,
            scene::build_scene, stencil::LineCap, stencil::LineJoin, stencil_object::StencilRef,
        };

        let mut sheet = Sheet::new("Board", "");
        sheet.root_mode = SheetRootMode::Hidden;
        let mut object = CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::new(20.0, 20.0), Vec2::new(120.0, 80.0)),
        );
        object.stencil = Some(StencilRef::new("thinoda.general", "message"));
        object.style.stroke = Some(Color::rgb(18, 52, 86));
        let id = sheet.add_canvas_object(object).unwrap();
        let scene = build_scene(&sheet, &layout_sheet(&sheet, &ApproxMeasure, false));
        let mut item = scene.item(SceneId::Object(id)).unwrap().clone();
        for path in &mut item.stencil_render.as_mut().unwrap().paths {
            if let Some(stroke) = &mut path.stroke {
                stroke.join = LineJoin::Bevel;
                stroke.cap = LineCap::Square;
                stroke.dashed = Some(true);
                stroke.dash_pattern = vec![2.0, 2.0];
            }
        }
        let mut drawing = Drawing {
            xml: String::new(),
            next_id: 1,
            frame: Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 200.0)),
            scale: 12_700.0,
            width: 9_144_000,
            height: 6_858_000,
            rotation: None,
        };
        drawing
            .board_object(
                &sheet,
                &item,
                sheet.canvas.object(id).unwrap(),
                Color::WHITE,
                false,
                VisualExportContext::default(),
            )
            .unwrap();
        let strokes: Vec<_> = drawing
            .xml
            .split("<a:ln ")
            .skip(1)
            .filter(|line| line.contains("123456"))
            .collect();
        assert!(strokes.len() > 1);
        for stroke in strokes {
            let line = stroke.split("</a:ln>").next().unwrap();
            assert!(line.contains(r#"cap="sq""#));
            assert!(line.contains("<a:bevel/>"));
        }
    }

    #[test]
    fn editable_card_list_blocks_use_shared_layout_alignment() {
        use thinoda_core::{
            InlineParagraph, InlineText, ListKind,
            label_style::{LabelStyle, layout_rich_in_frame},
        };

        let text = "short\nlonger words that wrap\n\nplain\nsolo\nend";
        let rich = InlineText {
            paragraphs: [
                (0, ListKind::Bulleted),
                (1, ListKind::Bulleted),
                (2, ListKind::Bulleted),
                (4, ListKind::Numbered),
            ]
            .into_iter()
            .map(|(index, list)| InlineParagraph { index, list })
            .collect(),
            ..Default::default()
        };
        let frame = Rect::from_min_size(Vec2::ZERO, Vec2::new(100.0, 250.0));
        for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            let style = LabelStyle {
                align,
                font_size: Some(12.0),
                spacing: 0.0,
                ..Default::default()
            };
            let layout = layout_rich_in_frame(&style, frame, text, &rich);
            assert!(
                layout
                    .lines
                    .iter()
                    .filter(|line| line.paragraph_index == Some(1))
                    .count()
                    > 1
            );
            let mut draw = Drawing {
                xml: String::new(),
                next_id: 1,
                frame,
                scale: 12_700.0,
                width: 9_144_000,
                height: 6_858_000,
                rotation: None,
            };
            draw.rich_card_title(text, &rich, &layout, &style, Color::rgb(0, 0, 0))
                .unwrap();
            let paragraphs: Vec<_> = draw.xml.split("<a:p>").skip(1).collect();
            assert_eq!(paragraphs.len(), 6);
            for index in [0, 1, 2, 4] {
                let paragraph = paragraphs[index];
                assert!(paragraph.contains(r#"<a:pPr algn="l" "#));
                let attr = |name: &str| {
                    paragraph
                        .split_once(&format!(r#"{name}=""#))
                        .unwrap()
                        .1
                        .split('"')
                        .next()
                        .unwrap()
                        .parse::<i64>()
                        .unwrap()
                };
                let left = layout
                    .lines
                    .iter()
                    .find(|line| line.paragraph_index == Some(index))
                    .unwrap()
                    .rect
                    .min
                    .x;
                let expected = draw.emu((left - frame.min.x).max(0.0));
                assert_eq!(
                    attr("marL") + attr("indent"),
                    expected,
                    "{align:?} paragraph {index}"
                );
            }
            let expected_align = match align {
                TextAlign::Left => "l",
                TextAlign::Center => "ctr",
                TextAlign::Right => "r",
            };
            for index in [3, 5] {
                assert!(paragraphs[index].contains(&format!(r#"<a:pPr algn="{expected_align}">"#)));
                assert!(paragraphs[index].contains("<a:buNone/>"));
            }
        }
    }

    #[test]
    fn editable_sankey_slide_includes_scale_legend_when_enabled() {
        let mut sheet = thinoda_core::templates::instantiate("sankey-budget")
            .active()
            .clone();
        sheet.sankey.as_mut().unwrap().color_scale = false;
        sheet
            .add_presentation_slide(
                "Budget flow",
                PresentationSource::Viewport,
                Rect::from_min_size(Vec2::new(-200.0, -150.0), Vec2::new(900.0, 600.0)),
            )
            .unwrap();
        let layout = super::super::presentation_layout(&sheet, false).unwrap();
        let resolved =
            resolve_presentation_slide(&sheet, &sheet.presentation.slides[0], &layout).unwrap();
        let render = |sheet: &Sheet| {
            editable_slide(
                sheet,
                sheet,
                &resolved,
                &ExportOptions::default(),
                1,
                (9_144_000, 6_858_000),
                thinoda_core::resources::MAX_WORKBOOK_RESOURCE_BYTES,
                VisualExportContext::default(),
            )
            .unwrap()
        };
        assert!(
            !render(&sheet)
                .shapes
                .contains("Sankey weight color scale legend"),
            "disabled color scale must not add a legend"
        );

        sheet.sankey.as_mut().unwrap().color_scale = true;
        let slide = render(&sheet);
        assert!(
            slide
                .shapes
                .contains("name=\"Sankey weight color scale legend\"")
        );
        for mark in thinoda_core::sankey::WEIGHT_COLOR_SCALE_MARKS {
            assert!(slide.shapes.contains(&format!(">{mark:.0}%</a:t>")));
        }
    }

    #[test]
    fn editable_slide_renders_smart_object_marks_as_shapes() {
        use std::collections::BTreeMap;
        use thinoda_core::{
            CanvasObject, ShapeKind,
            data_table::{Cell, Column, ColumnId, ColumnKind, DataTable, DataTableId, Row, RowId},
            smart_object::{SmartObjectRef, SmartViewRef},
        };

        let mut sheet = Sheet::new("Smart chart", "Root");
        let category = ColumnId(1);
        let value = ColumnId(2);
        let table_id = DataTableId(1);
        let mut table = DataTable::new(table_id);
        table.columns = vec![
            Column::new(category, "Category", ColumnKind::Text),
            Column::new(value, "Value", ColumnKind::Number),
        ];
        table.rows.push(Row::new(
            RowId(1),
            vec![Cell::Text("A".into()), Cell::Number(12.5)],
        ));
        let definition =
            thinoda_core::smart_view::builtin_smart_view("thinoda.smart", "chart.column").unwrap();
        let mut object = CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        object.smart = Some(SmartObjectRef {
            table: table_id,
            view: SmartViewRef {
                package: definition.package.clone(),
                definition: definition.id.clone(),
                definition_hash: definition.content_hash(),
                package_resource: None,
            },
            edit_revision: 0,
            bindings: BTreeMap::from([
                ("category".into(), vec![category]),
                ("values".into(), vec![value]),
            ]),
            elements: BTreeMap::new(),
            options: BTreeMap::new(),
            series_orientation: Default::default(),
        });
        sheet.add_smart_object(object, table).unwrap();
        sheet
            .add_presentation_slide(
                "Smart chart",
                PresentationSource::Viewport,
                Rect::from_min_size(Vec2::ZERO, Vec2::new(160.0, 120.0)),
            )
            .unwrap();

        let layout = super::super::presentation_layout(&sheet, false).unwrap();
        let resolved =
            resolve_presentation_slide(&sheet, &sheet.presentation.slides[0], &layout).unwrap();
        let slide = editable_slide(
            &sheet,
            &sheet,
            &resolved,
            &ExportOptions::default(),
            1,
            (9_144_000, 6_858_000),
            thinoda_core::resources::MAX_WORKBOOK_RESOURCE_BYTES,
            VisualExportContext::default(),
        )
        .unwrap();
        assert!(slide.shapes.contains("name=\"Smart Object mark\""));
        assert!(slide.shapes.contains("name=\"Smart Object axis\""));
    }

    #[test]
    fn editable_slide_bounds_normalized_media_and_deduplicates_shared_photos() {
        let exif = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0,
        ];
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
        encoder.set_exif_metadata(exif.to_vec()).unwrap();
        encoder
            .write_image(&[127; 8 * 4 * 4], 8, 4, image::ExtendedColorType::Rgba8)
            .unwrap();
        let normalized = thinoda_core::images::normalized_visual_image(&bytes, 1024)
            .unwrap()
            .unwrap();
        let mut sheet = Sheet::new("Camera", "Root");
        let first = sheet.add_child(sheet.root, None, "Photo");
        let second = sheet.add_child(first, None, "Copy");
        thinoda_core::images::set_image(
            &mut sheet,
            first,
            Some((
                Resource::new("camera.png", "image/png", bytes).unwrap(),
                Vec2::new(8.0, 4.0),
            )),
        )
        .unwrap();
        let photo = sheet.topic(first).unwrap().clone();
        let copy = sheet.topic_mut(second).unwrap();
        copy.image = photo.image;
        copy.image_size = photo.image_size;
        sheet
            .add_presentation_slide(
                "Camera",
                PresentationSource::Branch(first),
                Rect::from_min_size(Vec2::new(-200.0, -150.0), Vec2::new(400.0, 300.0)),
            )
            .unwrap();
        let options = ExportOptions::default();
        let layout = super::super::presentation_layout(&sheet, false).unwrap();
        let resolved =
            resolve_presentation_slide(&sheet, &sheet.presentation.slides[0], &layout).unwrap();
        let size = (9_144_000, 6_858_000);
        assert!(
            editable_slide(
                &sheet,
                &sheet,
                &resolved,
                &options,
                1,
                size,
                normalized.len() - 1,
                VisualExportContext::default(),
            )
            .is_err()
        );
        let slide = editable_slide(
            &sheet,
            &sheet,
            &resolved,
            &options,
            1,
            size,
            normalized.len(),
            VisualExportContext::default(),
        )
        .unwrap();
        assert_eq!(slide.media.len(), 1);
        assert_eq!(slide.media[0].1, normalized);
        assert_eq!(slide.shapes.matches("r:embed=\"rId2\"").count(), 2);
    }
}
