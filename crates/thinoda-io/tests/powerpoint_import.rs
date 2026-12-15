//! Original PresentationML fixtures, independent of Thinoda's writer.
use std::{
    io::{Cursor, Write},
    path::Path,
};
use thinoda_core::PresentationSource;
use thinoda_io::{
    Format, IoError, detect_format, export_bytes, import_bytes, import_bytes_with_report,
};

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const PPT: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const DRAW: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

fn package(target: &str, second: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |path: &str, text: &str| {
        zip.start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    };
    add(
        "[Content_Types].xml",
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>"#,
    );
    add(
        "_rels/.rels",
        &format!(
            r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="d" Type="{RELS}/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#
        ),
    );
    add(
        "ppt/presentation.xml",
        &format!(
            r#"<presentation xmlns="{PPT}" xmlns:rel="{RELS}"><sldIdLst>
        <sldId id="319" rel:id="later"/><sldId id="256" rel:id="first"/>
        </sldIdLst></presentation>"#
        ),
    );
    add(
        "ppt/_rels/presentation.xml.rels",
        &format!(
            r#"<Relationships xmlns="{PACKAGE}">
        <Relationship Id="first" Type="{RELS}/slide" Target="slides/slide1.xml"/>
        <Relationship Id="later" Type="{RELS}/slide" Target="{target}"/>
        </Relationships>"#
        ),
    );
    add(
        "ppt/slides/slide1.xml",
        &slide(
            "",
            "<sp><txBody><a:p><a:r><a:t>Closing</a:t></a:r></a:p></txBody></sp>",
        ),
    );
    add("ppt/slides/slide4.xml", second);
    add(
        "ppt/slides/orphan.xml",
        &slide(
            "",
            "<sp><txBody><a:p><a:r><a:t>Orphan</a:t></a:r></a:p></txBody></sp>",
        ),
    );
    zip.finish().unwrap().into_inner()
}

fn slide(attributes: &str, tree: &str) -> String {
    format!(
        r#"<sld xmlns="{PPT}" xmlns:a="{DRAW}" {attributes}><cSld><spTree>{tree}</spTree></cSld></sld>"#
    )
}

#[test]
fn deck_order_titles_levels_and_live_slides_survive_the_working_copy() {
    let page = slide(
        "",
        r#"
        <sp><txBody>
          <a:p><a:r><a:t>One </a:t></a:r><a:r><a:t>&amp; two</a:t></a:r></a:p>
          <a:p><a:pPr lvl="1"/><a:r><a:t>三</a:t></a:r><a:br/><a:r><a:t>Four</a:t></a:r></a:p>
        </txBody></sp>
        <sp><nvSpPr><nvPr><ph type="ctrTitle"/></nvPr></nvSpPr>
          <txBody><a:p><a:r><a:t>Opening</a:t></a:r></a:p></txBody></sp>
        <grpSp><sp><txBody><a:p><a:pPr lvl="1"/><a:r><a:t>Another box</a:t></a:r></a:p></txBody></sp></grpSp>
        <sp><nvSpPr><cNvPr hidden="1"/></nvSpPr><txBody><a:p><a:r><a:t>Hidden</a:t></a:r></a:p></txBody></sp>
        <extLst><a:p><a:r><a:t>Not slide text</a:t></a:r></a:p></extLst>"#,
    );
    let bytes = package("/ppt/slides/slide4.xml", &page);
    assert_eq!(
        detect_format(Path::new("talk"), &bytes),
        Some(Format::PowerPoint)
    );
    assert!(matches!(
        import_bytes(Format::PowerPoint, &bytes),
        Err(IoError::ImportNeedsConfirmation(_))
    ));
    let report = import_bytes_with_report(Format::PowerPoint, &bytes).unwrap();
    assert!(!report.warnings.is_empty());
    let mut book = report.workbook;
    let sheet = book.active_mut();
    let [first, second] = sheet.children(sheet.root) else {
        panic!("expected two slides")
    };
    let first = *first;
    assert_eq!(sheet.topics[&first].title, "Opening");
    assert_eq!(sheet.topics[second].title, "Closing");
    let [body, other] = sheet.children(first) else {
        panic!("expected two text boxes")
    };
    assert_eq!(sheet.topics[body].title, "One & two");
    assert_eq!(sheet.topics[&sheet.children(*body)[0]].title, "三\nFour");
    assert_eq!(sheet.topics[other].title, "Another box");
    assert_eq!(sheet.topic_count(), 6);
    assert_eq!(
        sheet.presentation.slides[0].source,
        PresentationSource::Branch(first)
    );
    sheet.set_title(first, "Edited title").unwrap();
    let native = export_bytes(&book, Format::Thinoda, &Default::default()).unwrap();
    let reopened = import_bytes(Format::Thinoda, &native).unwrap();
    assert_eq!(book, reopened);
    let deck = export_bytes(&reopened, Format::PowerPoint, &Default::default()).unwrap();
    let again = import_bytes_with_report(Format::PowerPoint, &deck).unwrap();
    let sheet = again.workbook.active();
    assert_eq!(sheet.presentation.slides.len(), 2);
    assert_eq!(
        sheet.topics[&sheet.children(sheet.root)[0]].title,
        "Edited title"
    );
}

#[test]
fn missing_repeated_or_external_targets_and_malformed_parts_are_not_partial_successes() {
    for target in [
        "slides/missing.xml",
        "slides/slide1.xml",
        "../slides/slide4.xml",
        "https://example.invalid/slide.xml",
        "slides/slide4.xml\" TargetMode=\"External",
    ] {
        let bytes = package(target, &slide("", ""));
        assert!(
            import_bytes_with_report(Format::PowerPoint, &bytes).is_err(),
            "{target}"
        );
    }
    for xml in [
        "<sld/>",
        "<broken",
        "<!DOCTYPE sld><sld/>",
        "<sld xmlns=\"urn:not-ppt\"/>",
    ] {
        assert!(
            import_bytes_with_report(Format::PowerPoint, &package("slides/slide4.xml", xml))
                .is_err()
        );
    }
}

#[test]
fn hidden_slides_are_not_published_as_visible_topics() {
    let hidden = slide(
        r#"show="0""#,
        "<sp><txBody><a:p><a:r><a:t>Secret</a:t></a:r></a:p></txBody></sp>",
    );
    let report =
        import_bytes_with_report(Format::PowerPoint, &package("slides/slide4.xml", &hidden))
            .unwrap();
    let sheet = report.workbook.active();
    assert_eq!(sheet.presentation.slides.len(), 1);
    assert_eq!(sheet.presentation.slides[0].title, "Closing");
    assert_eq!(sheet.topic_count(), 2);
}

#[test]
fn sparse_bullet_levels_stay_siblings_and_table_text_stays_separate() {
    let title = "三".repeat(100);
    let page = slide(
        "",
        &format!(
            r#"
        <sp><txBody>
          <a:p><a:r><a:t>{title}</a:t></a:r></a:p>
          <a:p><a:pPr lvl="3"/><a:r><a:t>A</a:t></a:r></a:p>
          <a:p><a:pPr lvl="3"/><a:r><a:t>B</a:t></a:r></a:p>
        </txBody></sp>
        <graphicFrame><a:graphic><a:graphicData><a:tbl><a:tr><a:tc>
          <a:txBody><a:p><a:r><a:t>Cell</a:t></a:r></a:p></a:txBody>
        </a:tc></a:tr></a:tbl></a:graphicData></a:graphic></graphicFrame>"#
        ),
    );
    let bytes = package("slides/slide4.xml", &page);
    let report = import_bytes_with_report(Format::PowerPoint, &bytes).unwrap();
    let sheet = report.workbook.active();
    let first = sheet.children(sheet.root)[0];
    assert_eq!(sheet.topics[&first].title, title);
    assert_eq!(sheet.presentation.slides[0].title, "三".repeat(85));
    let children: Vec<_> = sheet
        .children(first)
        .iter()
        .map(|id| sheet.topics[id].title.as_str())
        .collect();
    assert_eq!(children, ["A", "B", "Cell"]);
    let oversized = page.replace(&title, &"a".repeat(16_385));
    assert!(
        import_bytes_with_report(
            Format::PowerPoint,
            &package("slides/slide4.xml", &oversized)
        )
        .is_err()
    );
}
