use std::io::{Cursor, Read};

use thinoda_core::{
    CanvasObject, CanvasObjectKind, Card, CardKind, Color, InkStroke, InkTool, Rect, ShapeKind,
    Vec2, Workbook, attachments, images, resources::Resource, stencil_object::StencilRef,
};
use thinoda_io::{
    ExportLoss, ExportOptions, Format, export_bytes, export_losses, import_bytes,
    print::{PrintSettings, render_print},
};

fn mixed() -> Workbook {
    import_bytes(
        Format::Thinoda,
        include_bytes!("fixtures/mixed-objects.thinoda"),
    )
    .unwrap()
}

fn entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut data = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    data
}

fn text(bytes: &[u8], name: &str) -> String {
    String::from_utf8(entry(bytes, name)).unwrap()
}

fn illustrated() -> ExportOptions {
    ExportOptions {
        include_sheet_visuals: true,
        ..Default::default()
    }
}

#[test]
fn supplied_mixed_sheet_prints_and_exports_with_retained_unused_smart_definition() {
    let book = mixed();
    let before = book.clone();
    let svg =
        String::from_utf8(export_bytes(&book, Format::Svg, &Default::default()).unwrap()).unwrap();
    assert_eq!(svg.matches("class=\"smart-object\"").count(), 2);
    for label in ["Central Topic", "Discover", "Deliver", "Jan", "200"] {
        assert!(svg.contains(label), "missing {label}");
    }
    assert!(!svg.contains("Smart Object data or definition is unavailable"));
    for format in [
        Format::Png,
        Format::Jpeg,
        Format::WebP,
        Format::Gif,
        Format::Pdf,
    ] {
        let bytes = export_bytes(&book, format, &Default::default()).unwrap();
        assert!(!bytes.is_empty(), "{format:?}");
    }
    for dark in [false, true] {
        let print = render_print(
            &book,
            0,
            PrintSettings {
                dark,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            print
                .image
                .pixels()
                .filter(|pixel| {
                    pixel[0].abs_diff(pixel[1]) > 50 || pixel[1].abs_diff(pixel[2]) > 50
                })
                .count()
                > 10_000
        );
        assert!(print.png().unwrap().starts_with(b"\x89PNG"));
        assert!(print.pdf().unwrap().starts_with(b"%PDF"));
    }
    assert_eq!(book, before);
}

#[test]
fn powerpoint_overview_precedes_saved_slides_and_keeps_mixed_objects_native() {
    let book = mixed();
    let before = book.clone();
    assert!(export_bytes(&book, Format::PowerPoint, &Default::default()).is_ok());
    let pptx = export_bytes(&book, Format::PowerPoint, &illustrated()).unwrap();
    let presentation = text(&pptx, "ppt/presentation.xml");
    assert_eq!(presentation.matches("<p:sldId ").count(), 5);
    let overview = text(&pptx, "ppt/slides/slide1.xml");
    for label in [
        "Central Topic",
        "Discover",
        "Deliver",
        "Jan",
        "200",
        "Smart Object arc",
    ] {
        assert!(overview.contains(label), "missing {label}");
    }
    assert!(overview.contains("<a:custGeom>"));
    assert!(!overview.contains("<p:pic>"));
    assert_eq!(book, before);
}

#[test]
fn overview_frame_includes_measured_stencil_strokes_and_matches_the_complete_svg() {
    let mut book = mixed();
    let mut stencil = CanvasObject::shape(
        ShapeKind::Rectangle,
        Rect::from_min_size(Vec2::new(-900.0, -700.0), Vec2::new(160.0, 100.0)),
    );
    stencil.stencil = Some(StencilRef::new("thinoda.general", "message"));
    stencil.style.stroke_width = 160.0;
    stencil.rotation = 35.0;
    book.active_mut().add_canvas_object(stencil).unwrap();
    let options = illustrated();
    let svg = String::from_utf8(export_bytes(&book, Format::Svg, &options).unwrap()).unwrap();
    let mut reader = quick_xml::Reader::from_str(&svg);
    let quick_xml::events::Event::Start(root) = reader.read_event().unwrap() else {
        panic!("missing SVG root")
    };
    let view_box = root
        .attributes()
        .map(Result::unwrap)
        .find(|attribute| attribute.key.as_ref() == "viewBox")
        .unwrap();
    let expected: Vec<f32> = view_box
        .value
        .split_whitespace()
        .map(|value| value.parse().unwrap())
        .collect();
    let frame = thinoda_io::presentation::resolve_full_sheet_slide(book.active(), &options)
        .unwrap()
        .frame;
    for (actual, expected) in [frame.min.x, frame.min.y, frame.size.x, frame.size.y]
        .into_iter()
        .zip(expected)
    {
        assert!((actual - expected).abs() < 0.02, "{actual} != {expected}");
    }
}

#[test]
fn word_and_textbundle_option_embeds_complete_svg_and_a_decodable_png_fallback() {
    let mut book = mixed();
    let id = book
        .active()
        .topics
        .values()
        .find(|topic| {
            topic
                .notes
                .as_ref()
                .is_some_and(thinoda_core::equations::has_equation)
        })
        .unwrap()
        .id;
    let note = thinoda_core::equations::replace_note(
        "**Editable prose** before the equation.\n",
        Some("\\frac{a}{b}+x^{2}"),
    )
    .unwrap();
    book.active_mut()
        .set_markdown_notes(id, Some(note))
        .unwrap();
    let before = book.clone();
    for format in [Format::Word, Format::TextBundle] {
        assert!(export_bytes(&book, format, &Default::default()).is_err());
        let bytes = export_bytes(&book, format, &illustrated()).unwrap();
        let (svg_path, png_path) = if format == Format::Word {
            let document = text(&bytes, "word/document.xml");
            assert!(document.contains("asvg:svgBlip"));
            assert!(document.contains("rIdSheetPng"));
            assert!(document.contains("Main Topic 1"));
            assert!(document.contains("Editable prose"));
            assert!(document.contains("<w:b/>"));
            assert!(!document.contains("thinoda-math-v1"));
            let relationships = text(&bytes, "word/_rels/document.xml.rels");
            assert!(relationships.contains("media/sheet.svg"));
            assert!(relationships.contains("media/sheet.png"));
            ("word/media/sheet.svg", "word/media/sheet.png")
        } else {
            let markdown = text(&bytes, "mindmap.textbundle/text.md");
            assert!(markdown.starts_with("[![Full sheet](assets/sheet.png)](assets/sheet.svg)"));
            assert!(markdown.contains("## Main Topic 1"));
            assert!(markdown.contains("**Editable prose**"));
            assert!(markdown.contains("\\frac{a}{b}"));
            (
                "mindmap.textbundle/assets/sheet.svg",
                "mindmap.textbundle/assets/sheet.png",
            )
        };
        let svg = text(&bytes, svg_path);
        assert_eq!(svg.matches("class=\"smart-object\"").count(), 2);
        assert!(svg.contains("Discover"));
        assert!(svg.contains("Jan"));
        assert!(svg.contains("class=\"notes-equations\""));
        let png = image::load_from_memory(&entry(&bytes, png_path)).unwrap();
        assert!(png.width() <= 2048 && png.height() <= 2048);
        let losses = export_losses(&book, format, &illustrated());
        assert!(losses.contains(&ExportLoss::SheetVisualNotEditable(1)));
        assert!(
            !losses
                .iter()
                .any(|loss| matches!(loss, ExportLoss::ShapesDropped(_)))
        );
    }
    assert_eq!(book, before);
}

#[test]
fn all_builtin_shapes_cards_ink_stencils_images_and_attachment_labels_have_visual_output() {
    let mut book = mixed();
    let sheet = book.active_mut();
    sheet.presentation.slides.clear();
    for (index, kind) in ShapeKind::ALL.into_iter().enumerate() {
        let mut object = CanvasObject::shape(
            kind,
            Rect::from_min_size(
                Vec2::new(
                    1200.0 + (index % 6) as f32 * 180.0,
                    (index / 6) as f32 * 130.0,
                ),
                Vec2::new(140.0, 100.0),
            ),
        );
        if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
            *label = format!("S{index:02}");
        }
        object.style.fill = Some(Color::rgb(40, 130, 210));
        sheet.add_canvas_object(object).unwrap();
    }
    let mut stencil = CanvasObject::shape(
        ShapeKind::Rectangle,
        Rect::from_min_size(Vec2::new(900.0, 200.0), Vec2::new(160.0, 100.0)),
    );
    stencil.stencil = Some(StencilRef::new("thinoda.general", "message"));
    sheet.add_canvas_object(stencil).unwrap();
    let mut card = Card::new(CardKind::Sticky, Vec2::new(160.0, 100.0));
    card.rotation = 15.0;
    sheet
        .add_card("Rotated sticky", Vec2::new(900.0, 400.0), card)
        .unwrap();
    sheet
        .add_canvas_object(CanvasObject::ink(InkStroke::new(
            InkTool::Pen,
            Color::rgb(230, 20, 90),
            5.0,
            vec![Vec2::new(900.0, 550.0), Vec2::new(1050.0, 580.0)],
        )))
        .unwrap();
    let root = sheet.root;
    attachments::insert(
        sheet,
        root,
        "evidence.bin",
        b"OPAQUE-ATTACHMENT-SECRET".to_vec(),
    )
    .unwrap();
    let photo = sheet.add_floating("Photo", Vec2::new(900.0, 700.0));
    let mut png = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(20, 10, image::Rgb([240, 20, 30]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    images::set_image(
        sheet,
        photo,
        Some((
            Resource::new("photo.png", "image/png", png.into_inner()).unwrap(),
            Vec2::new(100.0, 50.0),
        )),
    )
    .unwrap();
    let before = book.clone();
    let svg =
        String::from_utf8(export_bytes(&book, Format::Svg, &Default::default()).unwrap()).unwrap();
    let pptx = export_bytes(&book, Format::PowerPoint, &illustrated()).unwrap();
    let slide = text(&pptx, "ppt/slides/slide1.xml");
    for index in 0..ShapeKind::ALL.len() {
        let label = format!("S{index:02}");
        assert!(svg.contains(&label), "SVG missing {label}");
        assert!(slide.contains(&label), "PowerPoint missing {label}");
    }
    for source in [&svg, &slide] {
        assert!(source.contains("Rotated sticky"));
        assert!(source.contains("evidence.bin"));
        assert!(!source.contains("OPAQUE-ATTACHMENT-SECRET"));
    }
    assert!(slide.contains("<p:pic>")); // Only the photo remains a picture.
    assert!(render_print(&book, 0, PrintSettings::default()).is_ok());
    assert!(
        export_losses(&book, Format::Svg, &Default::default())
            .contains(&ExportLoss::AttachmentsAsLabels(1))
    );
    assert_eq!(book, before);
}

#[test]
fn clipped_overview_uses_svg_with_png_fallback_instead_of_unclipped_native_shapes() {
    let mut book = mixed();
    let sheet = book.active_mut();
    sheet.presentation.slides.clear();
    let root = sheet.add_floating("Clipped topic", Vec2::new(100.0, 100.0));
    let zone = sheet
        .create_zone(
            "Clip",
            vec![root],
            Rect::from_min_size(Vec2::new(50.0, 50.0), Vec2::new(100.0, 100.0)),
        )
        .unwrap();
    sheet
        .zones
        .iter_mut()
        .find(|item| item.id == zone)
        .unwrap()
        .clip = true;
    let pptx = export_bytes(&book, Format::PowerPoint, &illustrated()).unwrap();
    let slide = text(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("asvg:svgBlip"));
    assert!(slide.contains("Full sheet SVG"));
    let svg = text(&pptx, "ppt/media/slide1-overview.svg");
    assert!(svg.contains("<clipPath"));
    assert!(image::load_from_memory(&entry(&pptx, "ppt/media/slide1-overview.png")).is_ok());
    let losses = export_losses(&book, Format::PowerPoint, &illustrated());
    assert!(losses.contains(&ExportLoss::SheetVisualNotEditable(1)));
    assert!(
        !losses
            .iter()
            .any(|loss| matches!(loss, ExportLoss::ZoneClipDropped(_)))
    );
}

#[test]
fn illustrated_option_does_not_change_outline_or_data_exports() {
    let book = Workbook::default();
    for format in [
        Format::Markdown,
        Format::PlainText,
        Format::Csv,
        Format::Excel,
        Format::Opml,
    ] {
        assert_eq!(
            export_bytes(&book, format, &Default::default()).unwrap(),
            export_bytes(&book, format, &illustrated()).unwrap(),
            "{format:?}",
        );
    }
}

#[test]
fn illustrated_documents_snapshot_the_board_before_hidden_root_outline_projection() {
    let mut book = Workbook::new(thinoda_core::Sheet::new("Board", ""));
    let sheet = book.active_mut();
    sheet.hide_central_topic().unwrap();
    let mut object = CanvasObject::shape(
        ShapeKind::Rectangle,
        Rect::from_min_size(Vec2::new(700.0, 100.0), Vec2::new(200.0, 100.0)),
    );
    if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
        *label = "Board-only visual".into();
    }
    sheet.add_canvas_object(object).unwrap();
    let before = book.clone();
    for (format, path) in [
        (Format::Word, "word/media/sheet.svg"),
        (Format::TextBundle, "mindmap.textbundle/assets/sheet.svg"),
    ] {
        let output = export_bytes(&book, format, &illustrated()).unwrap();
        assert!(text(&output, path).contains("Board-only visual"));
    }
    assert_eq!(book, before);
}

#[test]
fn powerpoint_raster_preview_includes_the_optional_overview_and_offsets_saved_slides() {
    use thinoda_io::presentation::render_presentation_pptx_slide_png;

    let mut book = mixed();
    assert_eq!(
        render_presentation_pptx_slide_png(book.active(), 0, &Default::default()).unwrap(),
        render_presentation_pptx_slide_png(book.active(), 1, &illustrated()).unwrap(),
    );
    book.active_mut().presentation.slides.clear();
    assert!(render_presentation_pptx_slide_png(book.active(), 0, &Default::default()).is_err());
    let overview = render_presentation_pptx_slide_png(book.active(), 0, &illustrated()).unwrap();
    assert!(image::load_from_memory(&overview).is_ok());
    assert!(render_presentation_pptx_slide_png(book.active(), 1, &illustrated()).is_err());
}
