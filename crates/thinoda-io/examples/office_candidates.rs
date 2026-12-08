//! Original Office fixtures for SDK validation and installed-Office acceptance.
use thinoda_core::{Color, Sheet, TopicShape, Vec2, Workbook};
use thinoda_io::{
    ExportOptions, Format, PresentationAspectRatio, export_file, generate_presentation,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .ok_or("provide a new output directory")?;
    let output = std::path::Path::new(&output);
    if output.exists() {
        return Err("candidate directory already exists".into());
    }
    std::fs::create_dir_all(output)?;
    let mut sheet = Sheet::new("Office validation", "Thinoda Office compatibility");
    let branch = sheet.add_child(sheet.root, None, "Roadmap & <\"delivery\">");
    sheet.add_child(branch, None, "First milestone: café · 日本語");
    let notes = sheet.add_child(sheet.root, None, "Rich notes");
    let rich_source = "**Bold *italic*** ~~strike~~ **`code`**  \nHard break\tTab\n\n3. First\n\n   Continued\n\n   - Nested\n\n4. Second\n\nParagraph `_x0041_` &amp; &#x1F600;\n\n7. Restart";
    sheet.set_markdown_notes(notes, Some(rich_source.into()))?;
    let plain = sheet.add_child(sheet.root, None, "Plain notes");
    let topic = sheet.topic_mut(plain).unwrap();
    topic.notes = Some("Literal **Markdown** & <tags>\nSecond line".into());
    topic.labels = vec!["Label <&>".into()];
    topic.markers = vec!["priority-2".into()];
    topic.hyperlink = Some("https://example.invalid/?a=1&b=2".into());
    let mut book = Workbook::new(sheet);
    export_file(
        &book,
        &output.join("rich-notes.docx"),
        Format::Word,
        &Default::default(),
    )?;
    let mut excel = book.clone();
    // Excel rejects tabs, while the independent Word fixture exercises them.
    excel
        .active_mut()
        .set_markdown_notes(notes, Some(rich_source.replace('\t', "  ")))?;
    export_file(
        &excel,
        &output.join("map.xlsx"),
        Format::Excel,
        &Default::default(),
    )?;
    let plain = Workbook::new(Sheet::new("Plain", "Legacy plain notes"));
    export_file(
        &plain,
        &output.join("plain.docx"),
        Format::Word,
        &Default::default(),
    )?;
    // Native presentation primitives: all topic shapes, annotation ownership,
    // both connector paths and real PNG/JPEG pictures (never slide pictures).
    let sheet = book.active_mut();
    let mut shape_topics = Vec::new();
    for (index, shape) in TopicShape::ALL.into_iter().enumerate() {
        let id = sheet.add_child(branch, None, format!("Editable {shape:?}"));
        let topic = sheet.topic_mut(id).unwrap();
        topic.style.shape = Some(shape);
        topic.style.italic = Some(true);
        topic.style.underline = Some(true);
        topic.style.strikethrough = Some(index % 2 == 0);
        topic.markers = vec!["priority-2".into()];
        topic.labels = vec!["Native label".into()];
        topic.todo = Some(index % 2 == 0);
        topic.marker_colors.insert(0, Color::rgb(10, 120, 60));
        shape_topics.push(id);
    }
    sheet.add_boundary(&shape_topics[..2])?;
    sheet.add_summary(&shape_topics[..2], "Editable summary")?;
    sheet.add_relationship(shape_topics[0], shape_topics[1])?;
    for (id, format, media) in [
        (shape_topics[2], image::ImageFormat::Png, "image/png"),
        (shape_topics[3], image::ImageFormat::Jpeg, "image/jpeg"),
    ] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            16,
            image::Rgb([30, 120, 210]),
        ))
        .write_to(&mut bytes, format)?;
        let resource = thinoda_core::resources::Resource::new(
            "Original fixture photo",
            media,
            bytes.into_inner(),
        )?;
        thinoda_core::images::set_image(sheet, id, Some((resource, Vec2::new(80.0, 40.0))))?;
    }
    let floating = sheet.add_floating("Zone root", Vec2::new(700.0, 500.0));
    sheet.add_child(floating, None, "Zone descendant");
    sheet.create_zone(
        "Native zone",
        vec![floating],
        thinoda_core::Rect::from_min_size(Vec2::new(600.0, 400.0), Vec2::new(500.0, 300.0)),
    )?;
    export_file(
        &plain,
        &output.join("plain.xlsx"),
        Format::Excel,
        &Default::default(),
    )?;
    let equation_topic = book.active_mut().add_child(branch, None, "数式 · café");
    let equation_note = thinoda_core::equations::replace_note(
        "**Editable vector equation**\n",
        Some("\\frac{a}{b}+x_{i}^{2}"),
    )?;
    book.active_mut()
        .set_markdown_notes(equation_topic, Some(equation_note))?;
    for (appearance, dark) in [("light", false), ("dark", true)] {
        let options = ExportOptions {
            dark,
            ..Default::default()
        };
        book.active_mut().presentation = generate_presentation(book.active(), &options)?;
        for (ratio_name, ratio) in [
            ("16x9", PresentationAspectRatio::Widescreen16x9),
            ("4x3", PresentationAspectRatio::Standard4x3),
        ] {
            let options = ExportOptions {
                presentation_aspect_ratio: ratio,
                ..options.clone()
            };
            export_file(
                &book,
                &output.join(format!("slides-{appearance}-{ratio_name}.pptx")),
                Format::PowerPoint,
                &options,
            )?;
        }
    }
    let mut board = Workbook::new(Sheet::new("Viewport board", ""));
    let sheet = board.active_mut();
    sheet.hide_central_topic()?;
    let frame = thinoda_core::Rect::from_min_size(Vec2::new(0.0, 0.0), Vec2::new(800.0, 600.0));
    let mut shape = thinoda_core::board::CanvasObject::shape(
        thinoda_core::board::ShapeKind::Diamond,
        thinoda_core::Rect::from_min_size(Vec2::new(250.0, 200.0), Vec2::new(160.0, 120.0)),
    );
    if let thinoda_core::board::CanvasObjectKind::Shape { label, .. } = &mut shape.kind {
        *label = "Viewport shape".into();
    }
    shape.style.fill = Some(Color::rgb(190, 220, 245));
    let shape_id = sheet.add_canvas_object(shape)?;
    let card = sheet.add_floating("Viewport sticky", Vec2::new(80.0, 80.0));
    sheet.topic_mut(card).unwrap().card = Some(thinoda_core::board::Card::new(
        thinoda_core::board::CardKind::Sticky,
        Vec2::new(140.0, 100.0),
    ));
    let text = sheet.add_floating("Viewport text", Vec2::new(500.0, 100.0));
    sheet.topic_mut(text).unwrap().card = Some(thinoda_core::board::Card::new(
        thinoda_core::board::CardKind::Text,
        Vec2::new(140.0, 80.0),
    ));
    let frame_id = sheet.create_board_frame("Viewport frame", frame)?;
    sheet
        .zones
        .iter_mut()
        .find(|zone| zone.id == frame_id)
        .unwrap()
        .clip = true;
    sheet.add_presentation_slide(
        "Viewport board",
        thinoda_core::PresentationSource::Viewport,
        frame,
    )?;
    export_file(
        &board,
        &output.join("viewport-board.pptx"),
        Format::PowerPoint,
        &Default::default(),
    )?;
    let sheet = board.active_mut();
    sheet.canvas.object_mut(shape_id).unwrap().rotation = 45.0;
    sheet
        .topic_mut(card)
        .unwrap()
        .card
        .as_mut()
        .unwrap()
        .rotation = 30.0;
    let mut image_card = thinoda_core::board::Card::new(
        thinoda_core::board::CardKind::Image,
        Vec2::new(160.0, 100.0),
    );
    image_card.rotation = 315.0;
    let image = sheet.add_card("Rotated photo", Vec2::new(500.0, 350.0), image_card)?;
    sheet.add_child(card, None, "Rotated card child");
    sheet.add_relationship(card, image)?;
    let mut connector = thinoda_core::CanvasConnector::new(
        thinoda_core::Endpoint::Topic(card),
        thinoda_core::Endpoint::Topic(image),
    );
    connector.label = "Rotated connector".into();
    sheet.add_canvas_object(thinoda_core::CanvasObject::connector(connector))?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        32,
        16,
        image::Rgb([30, 120, 210]),
    ))
    .write_to(&mut bytes, image::ImageFormat::Jpeg)?;
    let resource = thinoda_core::resources::Resource::new(
        "Rotated fixture photo",
        "image/jpeg",
        bytes.into_inner(),
    )?;
    thinoda_core::images::set_image(sheet, image, Some((resource, Vec2::new(80.0, 40.0))))?;
    sheet.presentation.slides.clear();
    sheet.add_presentation_slide(
        "Editable rotated board",
        thinoda_core::PresentationSource::Branch(card),
        frame,
    )?;
    sheet.presentation.slides[0].scope = thinoda_core::PresentationScope::Context;
    sheet.presentation.slides[0].auto_frame = false;
    export_file(
        &board,
        &output.join("rotated-editable-board.pptx"),
        Format::PowerPoint,
        &Default::default(),
    )?;
    let mut stencil_board = Workbook::new(Sheet::new("Stencil board", ""));
    let sheet = stencil_board.active_mut();
    sheet.hide_central_topic()?;
    let mut stencil = thinoda_core::CanvasObject::shape(
        thinoda_core::ShapeKind::Rectangle,
        thinoda_core::Rect::from_min_size(Vec2::new(20.0, 20.0), Vec2::new(120.0, 80.0)),
    );
    stencil.stencil = Some(thinoda_core::stencil_object::StencilRef::new(
        "thinoda.drawio",
        "electrical-buffer-v2",
    ));
    stencil.style.stroke = Some(Color::BLACK);
    stencil.style.stroke_width = 6.0;
    stencil.style.shadow = true;
    let object = sheet.add_canvas_object(stencil)?;
    let root = sheet.add_floating("Topic", Vec2::new(0.0, 100.0));
    let frame = thinoda_core::Rect::from_min_size(Vec2::ZERO, Vec2::new(300.0, 240.0));
    let zone = sheet.create_zone("Zone", vec![root], frame)?;
    sheet.set_zone_members(zone, vec![root], vec![object])?;
    sheet.add_presentation_slide(
        "Stencil",
        thinoda_core::PresentationSource::Zone(zone),
        frame,
    )?;
    export_file(
        &stencil_board,
        &output.join("stencil-editable.pptx"),
        Format::PowerPoint,
        &Default::default(),
    )?;
    let mut mixed = thinoda_io::import_bytes(
        Format::Thinoda,
        include_bytes!("../tests/fixtures/mixed-objects.thinoda"),
    )?;
    let illustrated = ExportOptions {
        include_sheet_visuals: true,
        ..Default::default()
    };
    for (name, format) in [
        ("mixed-objects.docx", Format::Word),
        ("mixed-objects.pptx", Format::PowerPoint),
    ] {
        export_file(&mixed, &output.join(name), format, &illustrated)?;
    }
    let sheet = mixed.active_mut();
    sheet.presentation.slides.clear();
    let root = sheet.add_floating("Clipped topic", Vec2::new(100.0, 100.0));
    let zone = sheet.create_zone(
        "Clip",
        vec![root],
        thinoda_core::Rect::from_min_size(Vec2::new(50.0, 50.0), Vec2::new(100.0, 100.0)),
    )?;
    sheet
        .zones
        .iter_mut()
        .find(|item| item.id == zone)
        .unwrap()
        .clip = true;
    export_file(
        &mixed,
        &output.join("mixed-objects-clipped.pptx"),
        Format::PowerPoint,
        &illustrated,
    )?;
    println!(
        "Generated Office validation fixtures in {}",
        output.display()
    );
    Ok(())
}
