//! Read-only PresentationML projection. Keep the deck order and editable
//! hierarchy, not a second copy of the original (possibly hidden) slide data.

use crate::{
    Format, ImportReport, ImportWarning, IoError, render, validate_document_archive,
    zip_entry_with_limit,
};
use roxmltree::{Document, Node, ParsingOptions};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
};
use thinoda_core::{
    MAX_PRESENTATION_NAME_BYTES, MAX_PRESENTATION_SLIDES, PresentationSource, Sheet, Workbook,
};

const PRESENTATION: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const STRICT_PRESENTATION: &str = "http://purl.oclc.org/ooxml/presentationml/main";
const STRICT_DRAWING: &str = "http://purl.oclc.org/ooxml/drawingml/main";
const STRICT_RELS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const MAX_XML_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PARAGRAPHS: usize = 10_000;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

fn invalid(reason: &str) -> IoError {
    IoError::Invalid(format!("PowerPoint: {reason}"))
}

fn xml(bytes: &[u8]) -> Result<Document<'_>, IoError> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("expected UTF-8 XML"))?;
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 250_000,
            ..Default::default()
        },
    )
    .map_err(|error| IoError::Xml(format!("PowerPoint: {error}")))
}

fn presentation(node: Node<'_, '_>, tag: &str) -> bool {
    node.has_tag_name((PRESENTATION, tag)) || node.has_tag_name((STRICT_PRESENTATION, tag))
}

fn drawing(node: Node<'_, '_>, tag: &str) -> bool {
    node.has_tag_name((DRAWING, tag)) || node.has_tag_name((STRICT_DRAWING, tag))
}

fn relationship(node: Node<'_, '_>, kind: &str) -> bool {
    node.has_tag_name((PACKAGE, "Relationship"))
        && node.attribute("Type").is_some_and(|value| {
            value.rsplit_once('/').is_some_and(|(namespace, name)| {
                matches!(namespace, RELS | STRICT_RELS) && name == kind
            })
        })
}

fn internal_target<'a>(node: Node<'a, '_>) -> Result<&'a str, IoError> {
    if node
        .attribute("TargetMode")
        .is_some_and(|mode| mode != "Internal")
    {
        return Err(invalid("external presentation part"));
    }
    node.attribute("Target")
        .ok_or_else(|| invalid("missing relationship target"))
}

fn check_package(types: &[u8], root_rels: &[u8]) -> Result<(), IoError> {
    let content = xml(types)?;
    let root = content.root_element();
    if !root.has_tag_name((TYPES, "Types")) || !root.children().any(|node| {
        node.has_tag_name((TYPES, "Override"))
            && node.attribute("PartName") == Some("/ppt/presentation.xml")
            && node.attribute("ContentType") == Some("application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml")
    }) {
        return Err(invalid("expected a standard .pptx presentation"));
    }
    let package = xml(root_rels)?;
    let root = package.root_element();
    let mut main = root
        .children()
        .filter(|node| relationship(*node, "officeDocument"));
    let entry = main
        .next()
        .ok_or_else(|| invalid("missing presentation part"))?;
    if !root.has_tag_name((PACKAGE, "Relationships"))
        || main.next().is_some()
        || !matches!(
            internal_target(entry)?,
            "ppt/presentation.xml" | "/ppt/presentation.xml"
        )
    {
        return Err(invalid("unsupported presentation part"));
    }
    Ok(())
}

/// ZIP order, file numbers, numeric slide IDs and relationship IDs are all
/// independent. Only sldIdLst defines the order, including after reordering.
fn slide_paths(presentation_xml: &[u8], rels_xml: &[u8]) -> Result<Vec<String>, IoError> {
    let rels = xml(rels_xml)?;
    let root = rels.root_element();
    if !root.has_tag_name((PACKAGE, "Relationships")) {
        return Err(invalid("missing presentation relationships"));
    }
    let mut by_id = HashMap::new();
    for node in root.children().filter(Node::is_element) {
        let id = node
            .attribute("Id")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| invalid("missing relationship ID"))?;
        if by_id.insert(id, node).is_some() {
            return Err(invalid("duplicate relationship ID"));
        }
    }
    let document = xml(presentation_xml)?;
    let root = document.root_element();
    let mut lists = root.children().filter(|n| presentation(*n, "sldIdLst"));
    let list = lists.next().ok_or_else(|| invalid("missing slide list"))?;
    if !presentation(root, "presentation") || lists.next().is_some() {
        return Err(invalid("invalid slide list"));
    }
    let mut ids = HashSet::new();
    let mut targets = HashSet::new();
    let mut ordered = Vec::new();
    for slide in list.children().filter(Node::is_element) {
        if ordered.len() >= MAX_PRESENTATION_SLIDES {
            return Err(invalid("too many slides"));
        }
        let id = slide
            .attribute("id")
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or_else(|| invalid("missing slide ID"))?;
        if !presentation(slide, "sldId") || !ids.insert(id) {
            return Err(invalid("invalid or repeated slide ID"));
        }
        let part = slide
            .attribute((RELS, "id"))
            .or_else(|| slide.attribute((STRICT_RELS, "id")))
            .and_then(|key| by_id.remove(key))
            .filter(|node| relationship(*node, "slide"))
            .ok_or_else(|| invalid("missing or repeated slide relationship"))?;
        let raw = internal_target(part)?;
        let target = raw.strip_prefix("/ppt/").unwrap_or(raw);
        let filename = target
            .strip_prefix("slides/")
            .ok_or_else(|| invalid("unsupported slide path"))?;
        if filename.contains(['/', '\\', ':', '?', '#', '%'])
            || !filename.ends_with(".xml")
            || !targets.insert(filename)
        {
            return Err(invalid("invalid or repeated slide part"));
        }
        ordered.push(format!("ppt/{target}"));
    }
    Ok(ordered)
}

struct Paragraph {
    level: usize,
    text: String,
}

#[derive(Default)]
struct Outline {
    title: Option<String>,
    boxes: Vec<Vec<Paragraph>>,
}

#[derive(Default)]
struct Budget {
    paragraphs: usize,
    bytes: usize,
}

fn read_box(
    body: Node<'_, '_>,
    title: bool,
    slide: &mut Outline,
    budget: &mut Budget,
) -> Result<(), IoError> {
    let mut paragraphs = Vec::new();
    for p in body.children().filter(|node| drawing(*node, "p")) {
        let mut text = String::new();
        let mut level = 0;
        for part in p.children().filter(Node::is_element) {
            if drawing(part, "r") || drawing(part, "fld") {
                for run in part.children().filter(|node| drawing(*node, "t")) {
                    for fragment in run.children().filter(Node::is_text) {
                        text.push_str(fragment.text().unwrap_or_default());
                    }
                }
            } else if drawing(part, "br") {
                text.push('\n');
            } else if drawing(part, "tab") {
                text.push('\t');
            } else if drawing(part, "pPr")
                && let Some(lvl) = part.attribute("lvl")
            {
                level = lvl
                    .parse::<usize>()
                    .ok()
                    .filter(|v| *v <= 8)
                    .ok_or_else(|| invalid("invalid paragraph level"))?;
            }
        }
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        budget.paragraphs += 1;
        budget.bytes += text.len();
        if budget.paragraphs > MAX_PARAGRAPHS
            || budget.bytes > MAX_TEXT_BYTES
            || text.len() > 16_384
        {
            return Err(invalid("slide text exceeds the import limit"));
        }
        if title && slide.title.is_none() {
            slide.title = Some(text.to_owned());
        } else {
            paragraphs.push(Paragraph {
                level,
                text: text.to_owned(),
            });
        }
    }
    if !paragraphs.is_empty() {
        slide.boxes.push(paragraphs);
    }
    Ok(())
}

fn read_shapes(
    tree: Node<'_, '_>,
    depth: usize,
    slide: &mut Outline,
    budget: &mut Budget,
) -> Result<(), IoError> {
    if depth > 32 {
        return Err(invalid("too many nested shape groups"));
    }
    for shape in tree.children().filter(Node::is_element) {
        let properties = shape.children().find(|node| {
            ["nvSpPr", "nvGrpSpPr", "nvGraphicFramePr", "nvCxnSpPr"]
                .iter()
                .any(|name| presentation(*node, name))
        });
        if properties.is_some_and(|nv| {
            nv.children().any(|node| {
                presentation(node, "cNvPr")
                    && matches!(node.attribute("hidden"), Some("1" | "true" | "on"))
            })
        }) {
            continue;
        }
        if presentation(shape, "grpSp") {
            read_shapes(shape, depth + 1, slide, budget)?;
        } else if presentation(shape, "sp") || presentation(shape, "cxnSp") {
            let title = properties.is_some_and(|nv| {
                nv.children()
                    .filter(|n| presentation(*n, "nvPr"))
                    .any(|props| {
                        props.children().any(|node| {
                            presentation(node, "ph")
                                && matches!(node.attribute("type"), Some("title" | "ctrTitle"))
                        })
                    })
            });
            for body in shape
                .children()
                .filter(|node| presentation(*node, "txBody"))
            {
                read_box(body, title, slide, budget)?;
            }
        } else if presentation(shape, "graphicFrame") {
            let mut cells = vec![shape];
            for tag in ["graphic", "graphicData", "tbl", "tr", "tc", "txBody"] {
                cells = cells
                    .iter()
                    .flat_map(Node::children)
                    .filter(|node| drawing(*node, tag))
                    .collect();
            }
            for body in cells {
                read_box(body, false, slide, budget)?;
            }
        }
    }
    Ok(())
}

fn append_slide(sheet: &mut Sheet, bytes: &[u8], budget: &mut Budget) -> Result<bool, IoError> {
    let doc = xml(bytes)?;
    let root = doc.root_element();
    if !presentation(root, "sld") {
        return Err(invalid("expected a slide"));
    }
    let tree = root
        .children()
        .find(|n| presentation(*n, "cSld"))
        .and_then(|common| common.children().find(|n| presentation(*n, "spTree")))
        .ok_or_else(|| invalid("missing slide content"))?;
    if matches!(root.attribute("show"), Some("0" | "false" | "off")) {
        return Ok(false);
    }
    let mut slide = Outline::default();
    read_shapes(tree, 0, &mut slide, budget)?;
    let title = match slide.title {
        Some(title) => title,
        None => match slide.boxes.first_mut() {
            Some(first) => first.remove(0).text,
            None => return Ok(false),
        },
    };
    let branch = sheet.add_child(sheet.root, None, title);
    for paragraphs in slide.boxes {
        // Indentation belongs to a single text box, never its neighbour.
        let mut parents = Vec::new();
        for paragraph in paragraphs {
            while parents
                .last()
                .is_some_and(|(level, _)| *level >= paragraph.level)
            {
                parents.pop();
            }
            let parent = parents.last().map_or(branch, |&(_, id)| id);
            parents.push((
                paragraph.level,
                sheet.add_child(parent, None, paragraph.text),
            ));
        }
    }
    Ok(true)
}

pub(crate) fn import(bytes: &[u8]) -> Result<ImportReport, IoError> {
    if bytes.len() > crate::IMPORT_ARCHIVE_LIMIT {
        return Err(invalid("archive exceeds size limit"));
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    validate_document_archive(&mut archive)?;
    let mut read = |name: &str| zip_entry_with_limit(&mut archive, name, MAX_XML_BYTES);
    check_package(&read("[Content_Types].xml")?, &read("_rels/.rels")?)?;
    let parts = slide_paths(
        &read("ppt/presentation.xml")?,
        &read("ppt/_rels/presentation.xml.rels")?,
    )?;
    let mut sheet = Sheet::new("PowerPoint", "PowerPoint");
    let mut budget = Budget::default();
    let mut skipped = false;
    for path in parts {
        skipped |= !append_slide(&mut sheet, &read(&path)?, &mut budget)?;
    }
    let branches = sheet.children(sheet.root).to_vec();
    if branches.is_empty() {
        return Err(invalid("no visible slides with supported text"));
    }
    let frames = render::branch_frames(&sheet, &branches, false)?;
    for (branch, frame) in branches.into_iter().zip(frames) {
        // Slide names are bounded independently of the editable topic title.
        let mut title = sheet.topics[&branch].title.clone();
        if let Some((end, _)) = title
            .char_indices()
            .find(|(i, c)| i + c.len_utf8() > MAX_PRESENTATION_NAME_BYTES)
        {
            title.truncate(end);
        }
        sheet
            .add_presentation_slide(&title, PresentationSource::Branch(branch), frame)
            .map_err(IoError::Invalid)?;
    }
    let mut warnings = vec![ImportWarning::PowerPointOutline];
    if skipped {
        warnings.push(ImportWarning::PowerPointSkippedSlides);
    }
    Ok(ImportReport {
        format: Format::PowerPoint,
        workbook: Workbook::new(sheet),
        warnings,
    })
}
