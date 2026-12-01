//! Bounded MathML Core interchange for the restricted markup-math grammar.
//!
//! MathML is never persisted as a second authoring source: imports become
//! canonical LaTeX source, while exports carry both Presentation MathML and a
//! TeX annotation.

use crate::equations::{self, Expr};
use quick_xml::{Reader, events::Event as XmlEvent};

pub const MAX_BYTES: usize = 16 * 1024;
pub const MAX_ELEMENTS: usize = 2_048;
pub const MAX_DEPTH: usize = 32;
pub const MAX_ATTRIBUTES: usize = 8;
const ERROR: &str = "Unsupported or invalid MathML";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportResult {
    /// LaTeX source in the bounded authoring grammar.
    pub source: String,
    /// The annotation and presentation tree differed; presentation won.
    pub annotation_conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Node {
    name: String,
    text: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

/// Convert supported presentation MathML into the common restricted TeX model.
/// DTDs, custom entities, unknown elements/attributes, and oversized trees fail
/// closed so callers can retain the original input as literal text.
pub fn import_presentation(source: &str) -> Result<ImportResult, &'static str> {
    if source.len() > MAX_BYTES {
        return Err(ERROR);
    }
    let root = read_tree(source)?;
    if root.name != "math" {
        return Err(ERROR);
    }
    validate_attributes(&root)?;
    let presentation = root
        .children
        .iter()
        .find(|child| child.name != "annotation")
        .ok_or(ERROR)?;
    let expression = expression(presentation)?;
    let canonical = to_latex(&expression);
    let annotation = find_tex_annotation(&root)?;
    let (source, annotation_conflict) = if let Some(annotation) = annotation {
        match equations::parse_markup(annotation) {
            Ok(annotated) if annotated == expression => (annotation.to_owned(), false),
            Ok(_) => (canonical, true),
            Err(_) => (canonical, true),
        }
    } else {
        (canonical, false)
    };
    Ok(ImportResult {
        source,
        annotation_conflict,
    })
}

/// Export the restricted expression as MathML with an exact TeX annotation.
pub fn export_presentation(source: &str) -> Result<String, &'static str> {
    let expression = equations::parse_markup(source)?;
    let mut output = String::from("<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><semantics>");
    write_expression(&expression, &mut output);
    output.push_str("<annotation encoding=\"application/x-tex\">");
    escape_text(source, &mut output);
    output.push_str("</annotation></semantics></math>");
    if output.len() > MAX_BYTES {
        return Err(equations::LIMIT_ERROR);
    }
    Ok(output)
}

fn read_tree(source: &str) -> Result<Node, &'static str> {
    let mut reader = Reader::from_str(source);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    let mut elements = 0usize;
    loop {
        match reader.read_event().map_err(|_| ERROR)? {
            XmlEvent::Start(start) => {
                elements += 1;
                if elements > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                    return Err(ERROR);
                }
                stack.push(read_node_start(&start)?);
            }
            XmlEvent::Empty(start) => {
                elements += 1;
                if elements > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                    return Err(ERROR);
                }
                attach(read_node_start(&start)?, &mut stack, &mut root)?;
            }
            XmlEvent::End(_) => {
                let node = stack.pop().ok_or(ERROR)?;
                attach(node, &mut stack, &mut root)?;
            }
            XmlEvent::Text(text) => {
                if let Some(parent) = stack.last_mut() {
                    let unescaped =
                        quick_xml::escape::unescape(text.as_ref()).map_err(|_| ERROR)?;
                    parent.text.push_str(&unescaped);
                    if parent.text.len() > MAX_BYTES {
                        return Err(ERROR);
                    }
                } else if !text.as_ref().trim().is_empty() {
                    return Err(ERROR);
                }
            }
            XmlEvent::GeneralRef(reference) => {
                let character = match reference.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    value if value.starts_with('#') => reference
                        .resolve_char_ref()
                        .map_err(|_| ERROR)?
                        .ok_or(ERROR)?,
                    _ => return Err(ERROR),
                };
                let parent = stack.last_mut().ok_or(ERROR)?;
                parent.text.push(character);
                if parent.text.len() > MAX_BYTES {
                    return Err(ERROR);
                }
            }
            XmlEvent::CData(_) | XmlEvent::DocType(_) => {
                return Err(ERROR);
            }
            XmlEvent::Comment(_) | XmlEvent::Decl(_) | XmlEvent::PI(_) => {}
            XmlEvent::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(ERROR);
    }
    root.ok_or(ERROR)
}

fn read_node_start(start: &quick_xml::events::BytesStart<'_>) -> Result<Node, &'static str> {
    let name = start.name().as_ref().to_owned();
    let mut attributes = Vec::new();
    for attribute in start.attributes().with_checks(true) {
        let attribute = attribute.map_err(|_| ERROR)?;
        let key = attribute.key.as_ref().to_owned();
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|_| ERROR)?
            .into_owned();
        attributes.push((key, value));
        if attributes.len() > MAX_ATTRIBUTES {
            return Err(ERROR);
        }
    }
    Ok(Node {
        name,
        text: String::new(),
        attributes,
        children: Vec::new(),
    })
}

fn attach(node: Node, stack: &mut [Node], root: &mut Option<Node>) -> Result<(), &'static str> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.replace(node).is_some() {
        return Err(ERROR);
    }
    Ok(())
}

fn validate_attributes(node: &Node) -> Result<(), &'static str> {
    for (name, value) in &node.attributes {
        match (node.name.as_str(), name.as_str()) {
            ("math", "xmlns") if value == "http://www.w3.org/1998/Math/MathML" => {}
            ("math", "display") if matches!(value.as_str(), "inline" | "block") => {}
            ("annotation", "encoding") if value == "application/x-tex" => {}
            _ => return Err(ERROR),
        }
    }
    for child in &node.children {
        validate_attributes(child)?;
    }
    Ok(())
}

fn find_tex_annotation(node: &Node) -> Result<Option<&str>, &'static str> {
    if node.name == "annotation" {
        if node
            .attributes
            .iter()
            .any(|(name, value)| name == "encoding" && value == "application/x-tex")
        {
            return Ok(Some(node.text.as_str()));
        }
        return Err(ERROR);
    }
    let mut found = None;
    for child in &node.children {
        if let Some(annotation) = find_tex_annotation(child)?
            && found.replace(annotation).is_some()
        {
            return Err(ERROR);
        }
    }
    Ok(found)
}

fn expression(node: &Node) -> Result<Expr, &'static str> {
    let children: Result<Vec<_>, _> = node
        .children
        .iter()
        .filter(|child| child.name != "annotation")
        .map(expression)
        .collect();
    let children = children?;
    match node.name.as_str() {
        "semantics" if children.len() == 1 => children.into_iter().next().ok_or(ERROR),
        "math" | "mrow" => {
            let mut glyphs = text_expression(&node.text)?;
            glyphs.extend(children);
            if glyphs.is_empty() {
                return Err(ERROR);
            }
            Ok(Expr::Row(glyphs))
        }
        "mi" | "mn" | "mo" | "mtext" => {
            if !children.is_empty() {
                return Err(ERROR);
            }
            let items = text_expression(node.text.trim())?;
            match items.len() {
                0 => Err(ERROR),
                1 => Ok(items.into_iter().next().ok_or(ERROR)?),
                _ => Ok(Expr::Row(items)),
            }
        }
        "mfrac" if children.len() == 2 => Ok(Expr::Fraction(
            Box::new(children[0].clone()),
            Box::new(children[1].clone()),
        )),
        "msqrt" if children.len() == 1 => Ok(Expr::Radical(Box::new(children[0].clone()))),
        "msub" if children.len() == 2 => Ok(Expr::Scripts {
            base: Box::new(children[0].clone()),
            upper: None,
            lower: Some(Box::new(children[1].clone())),
        }),
        "msup" if children.len() == 2 => Ok(Expr::Scripts {
            base: Box::new(children[0].clone()),
            upper: Some(Box::new(children[1].clone())),
            lower: None,
        }),
        "msubsup" if children.len() == 3 => Ok(Expr::Scripts {
            base: Box::new(children[0].clone()),
            lower: Some(Box::new(children[1].clone())),
            upper: Some(Box::new(children[2].clone())),
        }),
        _ => Err(ERROR),
    }
}

fn text_expression(text: &str) -> Result<Vec<Expr>, &'static str> {
    let mut result = Vec::new();
    for character in text.trim().chars() {
        if character.is_ascii_alphanumeric() || "+-=()[],./:|".contains(character) {
            result.push(Expr::Glyph(character));
        } else if !character.is_whitespace() {
            return Err(ERROR);
        }
    }
    Ok(result)
}

fn to_latex(expression: &Expr) -> String {
    match expression {
        Expr::Glyph(character) => character.to_string(),
        Expr::Row(items) => items.iter().map(to_latex).collect(),
        Expr::Fraction(top, bottom) => {
            format!("\\frac{{{}}}{{{}}}", to_latex(top), to_latex(bottom))
        }
        Expr::Radical(radicand) => format!("\\sqrt{{{}}}", to_latex(radicand)),
        Expr::Scripts { base, upper, lower } => {
            let mut source = to_latex(base);
            if let Some(lower) = lower {
                source.push_str(&format!("_{{{}}}", to_latex(lower)));
            }
            if let Some(upper) = upper {
                source.push_str(&format!("^{{{}}}", to_latex(upper)));
            }
            source
        }
    }
}

fn write_expression(expression: &Expr, output: &mut String) {
    match expression {
        Expr::Glyph(character) => {
            let tag = if character.is_ascii_digit() {
                "mn"
            } else if character.is_ascii_alphabetic() {
                "mi"
            } else {
                "mo"
            };
            output.push('<');
            output.push_str(tag);
            output.push('>');
            escape_text(&character.to_string(), output);
            output.push_str("</");
            output.push_str(tag);
            output.push('>');
        }
        Expr::Row(items) => {
            output.push_str("<mrow>");
            for item in items {
                write_expression(item, output);
            }
            output.push_str("</mrow>");
        }
        Expr::Fraction(top, bottom) => {
            output.push_str("<mfrac>");
            write_expression(top, output);
            write_expression(bottom, output);
            output.push_str("</mfrac>");
        }
        Expr::Radical(radicand) => {
            output.push_str("<msqrt>");
            write_expression(radicand, output);
            output.push_str("</msqrt>");
        }
        Expr::Scripts { base, upper, lower } => match (lower, upper) {
            (Some(lower), Some(upper)) => {
                output.push_str("<msubsup>");
                write_expression(base, output);
                write_expression(lower, output);
                write_expression(upper, output);
                output.push_str("</msubsup>");
            }
            (Some(lower), None) => {
                output.push_str("<msub>");
                write_expression(base, output);
                write_expression(lower, output);
                output.push_str("</msub>");
            }
            (None, Some(upper)) => {
                output.push_str("<msup>");
                write_expression(base, output);
                write_expression(upper, output);
                output.push_str("</msup>");
            }
            (None, None) => write_expression(base, output),
        },
    }
}

fn escape_text(source: &str, output: &mut String) {
    for character in source.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_mathml_exports_and_imports_with_exact_tex_annotation() {
        let tex = "\\frac{a}{b}+x_{i}^{2}";
        let mathml = export_presentation(tex).unwrap();
        let imported = import_presentation(&mathml).unwrap();
        assert_eq!(imported.source, tex);
        assert!(!imported.annotation_conflict);
    }

    #[test]
    fn conflicting_annotation_uses_presentation_tree() {
        let xml = "<math><semantics><mfrac><mi>a</mi><mi>b</mi></mfrac><annotation encoding=\"application/x-tex\">x</annotation></semantics></math>";
        let imported = import_presentation(xml).unwrap();
        assert_eq!(imported.source, "\\frac{a}{b}");
        assert!(imported.annotation_conflict);
    }

    #[test]
    fn numeric_references_are_decoded_but_unknown_entities_are_rejected() {
        let xml = "<math><semantics><mi>x2</mi><annotation encoding=\"application/x-tex\">x&#50;</annotation></semantics></math>";
        let imported = import_presentation(xml).unwrap();
        assert_eq!(imported.source, "x2");
        assert!(!imported.annotation_conflict);
        assert!(import_presentation("<math><mi>&unknown;</mi></math>").is_err());
    }

    #[test]
    fn unsafe_or_oversized_xml_is_rejected() {
        for xml in [
            "<!DOCTYPE math [<!ENTITY x \"a\">]><math><mi>&x;</mi></math>",
            "<math><mi href=\"javascript:alert(1)\">x</mi></math>",
            "<html><mi>x</mi></html>",
        ] {
            assert!(import_presentation(xml).is_err());
        }
        assert!(import_presentation(&format!("<math>{}</math>", " ".repeat(MAX_BYTES))).is_err());
    }
}
