use super::{Entry, Manifest, hydrate};
use crate::{ExportOptions, Format, IoError, formats::archive, import_bytes};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
};
use thinoda_core::{
    CanvasObject, Rect, ShapeKind, Sheet, Vec2, Workbook,
    resources::{
        MAX_RESOURCE_BYTES, MAX_RESOURCES, MAX_SHEET_RESOURCE_BYTES, MAX_WORKBOOK_RESOURCE_BYTES,
        Resource,
    },
    scene_layout::{
        ContainerLayout, ContainerLayoutPolicy, HeaderPolicy, HeaderSide, StackAxis,
        StackResizePolicy,
    },
};
use zip::ZipArchive;

fn empty_book(sheets: usize) -> Workbook {
    let mut book = Workbook::new(Sheet::new("First", "Root"));
    for index in 1..sheets {
        book.sheets
            .push(Sheet::new(format!("Sheet {index}"), "Root"));
    }
    book
}

#[test]
fn markup_syntax_requires_native_format_58_and_round_trips() {
    let mut book = empty_book(1);
    let root = book.sheets[0].root;
    book.sheets[0].topics.get_mut(&root).unwrap().title_syntax = Some(
        thinoda_core::markup::MarkupSyntax::gfm(thinoda_core::markup::MarkupProfile::Inline),
    );

    assert_eq!(crate::required_native_version(&book), 58);
    let encoded = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&encoded).unwrap(), book);
    // Text targets keep the exact source after loss consent (P6).
    book.sheets[0].topics.get_mut(&root).unwrap().title = "**Bold** & $x+y$".into();
    for format in [
        Format::Markdown,
        Format::Opml,
        Format::PlainText,
        Format::Csv,
        Format::FreeMind,
    ] {
        assert_eq!(
            crate::export_losses(&book, format, &ExportOptions::default())
                .into_iter()
                .filter(|loss| matches!(loss, crate::ExportLoss::MarkupExportedAsSource(_)))
                .collect::<Vec<_>>(),
            vec![crate::ExportLoss::MarkupExportedAsSource(1)],
            "{format:?}"
        );
        crate::export_bytes(&book, format, &ExportOptions::default())
            .unwrap_or_else(|error| panic!("{format:?}: {error}"));
    }
    let markdown = String::from_utf8(
        crate::export_bytes(&book, Format::Markdown, &ExportOptions::default()).unwrap(),
    )
    .unwrap();
    assert!(
        markdown.contains("Bold") && markdown.contains("x+y"),
        "{markdown}"
    );
    // draw.io lowers markup to HTML runs and TeX math under the D21 policy.
    let drawio = String::from_utf8(
        crate::export_bytes(&book, Format::DrawIo, &ExportOptions::default()).unwrap(),
    )
    .unwrap();
    assert!(
        drawio.contains("math=\"1\"") && drawio.contains("\\(x+y\\)"),
        "{drawio}"
    );
    assert!(
        drawio.contains("font-weight:bold;&quot;&gt;Bold&lt;"),
        "{drawio}"
    );
    book.sheets[0].topics.get_mut(&root).unwrap().title = "Root".into();

    let content = serde_json::to_vec(&book).unwrap();
    let old_manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 57,
        "resources": [],
    }))
    .unwrap();
    let old = archive(&[
        ("manifest.json", old_manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    assert!(matches!(
        crate::formats::native_import(&old),
        Err(IoError::NewerVersion(message)) if message.contains("native format version 58")
    ));
}

#[test]
fn relationship_and_boundary_markup_round_trips_and_renders_projection() {
    let mut book = empty_book(1);
    let sheet = &mut book.sheets[0];
    let a = sheet.insert_child(sheet.root, "A").unwrap();
    let b = sheet.insert_child(sheet.root, "B").unwrap();
    let rel = sheet.add_relationship(a, b).unwrap();
    let boundary = sheet.add_boundary(&[a, b]).unwrap();
    sheet
        .set_relationship_title(rel, "**Rel** <x> & y")
        .unwrap();
    sheet
        .set_boundary_title(boundary, Some("_Zone_ one".into()))
        .unwrap();
    let inline =
        thinoda_core::markup::MarkupSyntax::gfm(thinoda_core::markup::MarkupProfile::Inline);
    sheet
        .set_relationship_title_syntax(rel, Some(inline.clone()))
        .unwrap();
    sheet
        .set_boundary_title_syntax(boundary, Some(inline))
        .unwrap();

    assert_eq!(crate::required_native_version(&book), 58);
    let encoded = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&encoded).unwrap(), book);
    assert_eq!(
        crate::export_losses(&book, Format::XMind, &ExportOptions::default())
            .into_iter()
            .filter(|loss| matches!(loss, crate::ExportLoss::MarkupExportedAsSource(_)))
            .collect::<Vec<_>>(),
        vec![crate::ExportLoss::MarkupExportedAsSource(2)]
    );
    let xmind = crate::export_bytes(&book, Format::XMind, &ExportOptions::default()).unwrap();
    assert_eq!(import_bytes(Format::XMind, &xmind).unwrap(), book);

    let svg = String::from_utf8(
        crate::export_bytes(&book, Format::Svg, &ExportOptions::default()).unwrap(),
    )
    .unwrap();
    assert!(svg.contains("Rel &lt;x&gt; &amp; y"), "{svg}");
    assert!(svg.contains("Zone one"), "{svg}");
    assert!(!svg.contains("**Rel") && !svg.contains("_Zone_"), "{svg}");
}

#[test]
fn table_cell_markup_uses_object_labels_without_changing_column_tracks() {
    let mut book = Workbook::new(Sheet::new("Board", ""));
    let sheet = &mut book.sheets[0];
    let table = sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let before = sheet.canvas.scene.tables[&table].clone();
    let cell = before.cells[0].id;
    let object = sheet.canvas.object_mut(cell).unwrap();
    object.set_label("**Cell** <1>").unwrap();
    object.label_syntax = Some(thinoda_core::markup::MarkupSyntax::gfm(
        thinoda_core::markup::MarkupProfile::Label,
    ));
    sheet.validate().unwrap();
    assert_eq!(sheet.canvas.scene.tables[&table], before);
    assert_eq!(crate::required_native_version(&book), 58);
    let encoded = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&encoded).unwrap(), book);
    let svg = String::from_utf8(
        crate::export_bytes(&book, Format::Svg, &ExportOptions::default()).unwrap(),
    )
    .unwrap();
    assert!(svg.contains("Cell") && svg.contains("&lt;1&gt;"), "{svg}");
    assert!(!svg.contains("**Cell"), "{svg}");
}

#[test]
fn markdown_v2_notes_require_native_format_58_and_survive_xmind() {
    let mut book = empty_book(1);
    let root = book.sheets[0].root;
    book.sheets[0].topics.get_mut(&root).unwrap().notes = Some(
        thinoda_core::notes::NoteContent::markdown_v2("Area $\\pi r^2$".into()),
    );
    assert_eq!(crate::required_native_version(&book), 58);
    let encoded = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&encoded).unwrap(), book);
    // Notes are not drawn in visual exports, so v2 notes never block them.
    assert!(crate::export_bytes(&book, Format::Svg, &ExportOptions::default()).is_ok());
    assert_eq!(
        crate::export_losses(&book, Format::XMind, &ExportOptions::default()),
        vec![crate::ExportLoss::MarkupExportedAsSource(1)]
    );
    let xmind = crate::export_bytes(&book, Format::XMind, &ExportOptions::default()).unwrap();
    assert_eq!(import_bytes(Format::XMind, &xmind).unwrap(), book);
    let content = serde_json::to_vec(&book).unwrap();
    let old_manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 57,
        "resources": [],
    }))
    .unwrap();
    let old = archive(&[
        ("manifest.json", old_manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    assert!(matches!(
        crate::formats::native_import(&old),
        Err(IoError::NewerVersion(message)) if message.contains("native format version 58")
    ));
}

fn entry(sheet: usize, name: &str, bytes: &[u8]) -> Entry {
    let media_type = "application/octet-stream";
    let resource = Resource::new(name, media_type, bytes.to_vec()).unwrap();
    Entry {
        sheet,
        id: resource.id(),
        name: name.into(),
        media_type: media_type.into(),
        size: bytes.len(),
    }
}

fn fixture_archive(
    book: &Workbook,
    entries: &[Entry],
    blobs: &BTreeMap<String, Vec<u8>>,
    include_unlisted: bool,
) -> (Vec<u8>, Vec<u8>) {
    let manifest = serde_json::to_vec(&Manifest {
        format: "thinoda".into(),
        version: 3,
        resources: entries.to_vec(),
    })
    .unwrap();
    let content = serde_json::to_vec(book).unwrap();
    let listed: BTreeSet<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
    let resource_files: Vec<_> = blobs
        .iter()
        .filter(|(id, _)| include_unlisted || listed.contains(id.as_str()))
        .map(|(id, bytes)| (format!("resources/{id}"), bytes.as_slice()))
        .collect();
    let mut files = vec![
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ];
    files.extend(
        resource_files
            .iter()
            .map(|(name, bytes)| (name.as_str(), *bytes)),
    );
    (archive(&files).unwrap(), manifest)
}

fn hydrate_fixture(book: &mut Workbook, bytes: &[u8], manifest: &[u8]) -> Result<(), IoError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    hydrate(&mut archive, manifest, book)
}

fn assert_rejected_unchanged(
    book: &mut Workbook,
    entries: &[Entry],
    blobs: &BTreeMap<String, Vec<u8>>,
    include_unlisted: bool,
    expected: &str,
) {
    let before = book.clone();
    let (bytes, manifest) = fixture_archive(book, entries, blobs, include_unlisted);
    let error = hydrate_fixture(book, &bytes, &manifest).unwrap_err();
    assert!(
        error.to_string().contains(expected),
        "expected {expected:?}, got {error}"
    );
    assert_eq!(*book, before, "failed hydration changed the workbook");
}

#[test]
fn hydrates_multiple_resources_and_shared_bytes_with_per_sheet_metadata() {
    let mut book = empty_book(2);
    let first = entry(0, "first.bin", b"first resource");
    let second = entry(0, "second.bin", b"second resource");
    let shared = entry(1, "shared-copy.bin", b"first resource");
    let third = entry(1, "third.bin", b"third resource");
    let entries = [first.clone(), second.clone(), shared.clone(), third.clone()];
    let blobs = BTreeMap::from([
        (first.id.clone(), b"first resource".to_vec()),
        (second.id.clone(), b"second resource".to_vec()),
        (third.id.clone(), b"third resource".to_vec()),
    ]);
    let (bytes, manifest) = fixture_archive(&book, &entries, &blobs, false);

    hydrate_fixture(&mut book, &bytes, &manifest).unwrap();
    assert_eq!(book.sheets[0].resources.entries.len(), 2);
    assert_eq!(book.sheets[1].resources.entries.len(), 2);
    assert_eq!(
        book.sheets[0].resources.entries[&first.id].name,
        "first.bin"
    );
    assert_eq!(
        book.sheets[1].resources.entries[&shared.id].name,
        "shared-copy.bin"
    );
    assert_eq!(
        book.sheets[0].resources.entries[&second.id].bytes(),
        b"second resource"
    );
    assert_eq!(
        book.sheets[1].resources.entries[&third.id].bytes(),
        b"third resource"
    );
    book.validate().unwrap();
    assert_eq!(import_bytes(Format::Thinoda, &bytes).unwrap(), book);
}

#[test]
fn stencil_definition_hashes_select_native_v27_and_reject_v26_archives() {
    let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
    let definition = package.definition("folder").unwrap();
    let mut sheet = Sheet::new("Stencil", "Root");
    sheet
        .add_canvas_object(thinoda_core::stencil_object::new_object(
            package,
            definition,
            thinoda_core::Vec2::ZERO,
        ))
        .unwrap();
    sheet.canvas.objects[0]
        .stencil
        .as_mut()
        .unwrap()
        .package_resource = None;
    sheet.resources = Default::default();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 27);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 26,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("pinned stencil definitions"));
}

#[test]
fn stencil_without_definition_hash_remains_native_v26_compatible() {
    let package = thinoda_core::stencil_object::find_package("thinoda.general").unwrap();
    let definition = package.definition("folder").unwrap();
    let mut object =
        thinoda_core::stencil_object::new_object(package, definition, thinoda_core::Vec2::ZERO);
    object.stencil.as_mut().unwrap().definition_hash = None;
    let mut sheet = Sheet::new("Stencil", "Root");
    sheet.add_canvas_object(object).unwrap();
    sheet.canvas.objects[0]
        .stencil
        .as_mut()
        .unwrap()
        .package_resource = None;
    sheet.resources = Default::default();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 26);
    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);
}

#[test]
fn stencil_definition_closures_select_native_v28_and_restore_packages_offline() {
    let mut package = thinoda_core::stencil_object::find_package("thinoda.general")
        .unwrap()
        .clone();
    package.id = "vendor.offline".into();
    let definition = package.definition("folder").unwrap();
    let object =
        thinoda_core::stencil_object::new_object(&package, definition, thinoda_core::Vec2::ZERO);
    let mut sheet = Sheet::new("Offline stencil", "Root");
    sheet.add_canvas_object(object).unwrap();
    let book = Workbook::new(sheet);
    assert!(book.has_stencil_definition_closures());
    assert_eq!(crate::required_native_version(&book), 28);

    let bytes = crate::formats::native_export(&book).unwrap();
    let restored = crate::formats::native_import(&bytes).unwrap();
    assert_eq!(restored, book);
    assert!(
        thinoda_core::stencil_object::render(&restored.sheets[0].canvas.objects[0]).is_some(),
        "the embedded package should render without an installed library"
    );

    let mut forged = book;
    forged.sheets[0].canvas.objects[0]
        .stencil
        .as_mut()
        .unwrap()
        .definition_hash = None;
    forged.sheets[0].resources = Default::default();
    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 27,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&forged).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("definition closures"));
}

#[test]
fn scene_layout_policies_select_native_v30_and_reject_v29_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Free,
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 30);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 29,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("scene layout policies"));
}

#[test]
fn fill_last_stack_resize_selects_native_v31_and_rejects_v30_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Stack {
                    axis: StackAxis::Vertical,
                    spacing: 5.0,
                    padding: 10.0,
                    cross_axis: thinoda_core::scene_layout::StackCrossAxisPolicy::Preserve,
                    resize: StackResizePolicy::FillLast,
                },
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 31);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 30,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("fill-last stack resizing"));
}

#[test]
fn grow_parent_stack_resize_selects_native_v32_and_rejects_v31_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Stack {
                    axis: StackAxis::Vertical,
                    spacing: 5.0,
                    padding: 10.0,
                    cross_axis: thinoda_core::scene_layout::StackCrossAxisPolicy::Preserve,
                    resize: StackResizePolicy::GrowParent,
                },
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 32);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 31,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("grow-parent stack resizing"));
}

#[test]
fn fit_parent_stack_resize_selects_native_v33_and_rejects_v32_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Stack {
                    axis: StackAxis::Vertical,
                    spacing: 5.0,
                    padding: 10.0,
                    cross_axis: thinoda_core::scene_layout::StackCrossAxisPolicy::Preserve,
                    resize: StackResizePolicy::FitParent,
                },
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 33);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 32,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("fit-parent stack resizing"));
}

#[test]
fn distribute_stack_resize_selects_native_v34_and_rejects_v33_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Stack {
                    axis: StackAxis::Vertical,
                    spacing: 5.0,
                    padding: 10.0,
                    cross_axis: thinoda_core::scene_layout::StackCrossAxisPolicy::Preserve,
                    resize: StackResizePolicy::Distribute,
                },
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 34);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 33,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("distributed stack spacing"));
}

#[test]
fn cross_axis_fill_selects_native_v35_and_rejects_v34_archives() {
    let mut sheet = Sheet::new("Container", "Root");
    let container = sheet
        .add_canvas_object(CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(200.0, 120.0)),
        ))
        .unwrap();
    sheet.set_canvas_container(container, true).unwrap();
    sheet
        .set_canvas_container_layout_policy(
            container,
            Some(ContainerLayoutPolicy {
                header: HeaderPolicy {
                    side: HeaderSide::Top,
                    extent: 24.0,
                },
                layout: ContainerLayout::Stack {
                    axis: StackAxis::Vertical,
                    spacing: 5.0,
                    padding: 10.0,
                    cross_axis: thinoda_core::scene_layout::StackCrossAxisPolicy::Fill,
                    resize: StackResizePolicy::Preserve,
                },
            }),
        )
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 35);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 34,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let legacy = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&legacy).unwrap_err();
    assert!(error.to_string().contains("cross-axis stack fill"));
}

#[test]
fn rich_labels_select_native_v49_and_reject_older_or_legacy_archives() {
    use thinoda_core::board::{CanvasObject, CanvasObjectKind, ShapeKind};
    let mut sheet = Sheet::new("Rich labels", "Root");
    let mut object = CanvasObject::shape(
        ShapeKind::Rectangle,
        thinoda_core::Rect::from_min_size(Vec2::ZERO, Vec2::new(40.0, 30.0)),
    );
    let CanvasObjectKind::Shape { label, .. } = &mut object.kind else {
        unreachable!()
    };
    *label = "A🙂B".into();
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range(label, 1..2, |style| style.bold = Some(true))
        .unwrap();
    object.label_rich_text = Some(std::sync::Arc::new(rich));
    sheet.add_canvas_object(object).unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 49);
    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 48,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        assert!(
            crate::formats::native_import(bytes)
                .unwrap_err()
                .to_string()
                .contains("rich labels require native format version 49")
        );
    }
}

#[test]
fn rich_connector_labels_select_native_v50_and_reject_older_or_legacy_archives() {
    use thinoda_core::Endpoint;
    use thinoda_core::board::{CanvasConnector, CanvasObject};
    let mut sheet = Sheet::new("Rich connector", "Root");
    let connector = CanvasConnector::new(
        Endpoint::Point(Vec2::ZERO),
        Endpoint::Point(Vec2::new(100.0, 0.0)),
    );
    let mut object = CanvasObject::connector(connector);
    object.set_label("A🙂B").unwrap();
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range(object.label(), 1..2, |style| style.bold = Some(true))
        .unwrap();
    object.label_rich_text = Some(std::sync::Arc::new(rich));
    sheet.add_canvas_object(object).unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 50);
    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);
    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 49,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        assert!(
            crate::formats::native_import(bytes)
                .unwrap_err()
                .to_string()
                .contains("rich connector labels require native format version 50")
        );
    }
}

#[test]
fn rich_extra_connector_labels_select_native_v51_and_reject_older_or_legacy_archives() {
    use thinoda_core::Endpoint;
    use thinoda_core::board::{CanvasConnector, CanvasObject, ConnectorLabel};
    let mut sheet = Sheet::new("Rich extra connector", "Root");
    let mut connector = CanvasConnector::new(
        Endpoint::Point(Vec2::ZERO),
        Endpoint::Point(Vec2::new(100.0, 0.0)),
    );
    let mut rich = thinoda_core::InlineText::default();
    rich.update_range("A🙂B", 1..2, |style| style.bold = Some(true))
        .unwrap();
    connector.extra_labels.push(ConnectorLabel {
        text: "A🙂B".into(),
        rich_text: Some(std::sync::Arc::new(rich)),
        ..Default::default()
    });
    sheet
        .add_canvas_object(CanvasObject::connector(connector))
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 51);
    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);
    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 50,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        assert!(
            crate::formats::native_import(bytes)
                .unwrap_err()
                .to_string()
                .contains("rich extra connector labels require native format version 51")
        );
    }
}

#[test]
fn card_baseline_overrides_select_native_v52_and_reject_older_or_legacy_archives() {
    let mut sheet = Sheet::new("Board", "Root");
    let id = sheet
        .add_card(
            "A🙂B",
            Vec2::ZERO,
            thinoda_core::Card::new(thinoda_core::CardKind::Sticky, Vec2::new(160.0, 100.0)),
        )
        .unwrap();
    sheet
        .topic_mut(id)
        .unwrap()
        .inline_text
        .update_range("A🙂B", 1..2, |style| {
            style.baseline = Some(thinoda_core::InlineBaseline::Superscript);
        })
        .unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 52);
    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);
    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda", "version": 51, "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        assert!(
            crate::formats::native_import(bytes)
                .unwrap_err()
                .to_string()
                .contains("card baseline overrides require native format version 52")
        );
    }
}

#[test]
fn label_styles_select_native_v48_and_reject_older_or_legacy_archives() {
    let mut sheet = Sheet::new("Label styles", "Root");
    let mut object = thinoda_core::board::CanvasObject::shape(
        thinoda_core::board::ShapeKind::Rectangle,
        thinoda_core::Rect::from_min_size(Vec2::ZERO, Vec2::new(40.0, 30.0)),
    );
    object.label_style = Some(std::sync::Arc::new(thinoda_core::label_style::LabelStyle {
        font_family: Some("Georgia".into()),
        ..Default::default()
    }));
    sheet.add_canvas_object(object).unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 48);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 47,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        let error = crate::formats::native_import(bytes).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("label styles require native format version 48")
        );
    }
}

#[test]
fn shape_styles_select_native_v47_and_reject_older_or_legacy_archives() {
    let mut sheet = Sheet::new("Shape styles", "Root");
    let mut object = thinoda_core::board::CanvasObject::shape(
        thinoda_core::board::ShapeKind::Triangle,
        thinoda_core::Rect::from_min_size(Vec2::ZERO, Vec2::new(40.0, 30.0)),
    );
    object.style.flip_v = true;
    object.style.glass = true;
    sheet.add_canvas_object(object).unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 47);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 46,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    for bytes in [older.as_slice(), content.as_slice()] {
        let error = crate::formats::native_import(bytes).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("shape styles require native format version 47")
        );
    }
}

#[test]
fn tables_select_native_v46_and_reject_older_or_legacy_archives() {
    let mut sheet = Sheet::new("Tables", "Root");
    sheet.insert_canvas_table(Vec2::ZERO, 2, 2, None).unwrap();
    let book = Workbook::new(sheet);
    assert_eq!(crate::required_native_version(&book), 46);

    let bytes = crate::formats::native_export(&book).unwrap();
    assert_eq!(crate::formats::native_import(&bytes).unwrap(), book);

    let manifest = serde_json::to_vec(&serde_json::json!({
        "format": "thinoda",
        "version": 45,
        "resources": [],
    }))
    .unwrap();
    let content = serde_json::to_vec(&book).unwrap();
    let older = archive(&[
        ("manifest.json", manifest.as_slice()),
        ("content.json", content.as_slice()),
    ])
    .unwrap();
    let error = crate::formats::native_import(&older).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("tables require native format version 46")
    );
    let error = crate::formats::native_import(&content).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("tables require native format version 46")
    );
}

#[test]
fn rejects_tampering_invalid_metadata_and_missing_or_unlisted_blobs_atomically() {
    let mut book = empty_book(1);
    let first = entry(0, "first.bin", b"first resource");
    let second = entry(0, "second.bin", b"second resource");
    let entries = [first.clone(), second.clone()];
    let blobs = BTreeMap::from([
        (first.id.clone(), b"first resource".to_vec()),
        (second.id.clone(), b"second resource".to_vec()),
    ]);

    let mut tampered = blobs.clone();
    tampered.get_mut(&second.id).unwrap()[0] ^= 1;
    assert_rejected_unchanged(&mut book, &entries, &tampered, false, "digest mismatch");

    let mut bad_size = entries.clone();
    bad_size[1].size += 1;
    assert_rejected_unchanged(
        &mut book,
        &bad_size,
        &blobs,
        false,
        "embedded resource size mismatch",
    );

    let mut bad_id = entries.clone();
    bad_id[1].id = "A".repeat(64);
    assert_rejected_unchanged(
        &mut book,
        &bad_id,
        &blobs,
        false,
        "invalid embedded resource ID",
    );

    let mut bad_sheet = entries.clone();
    bad_sheet[1].sheet = 1;
    assert_rejected_unchanged(
        &mut book,
        &bad_sheet,
        &blobs,
        false,
        "embedded resource sheet does not exist",
    );

    for (name, media_type, expected) in [
        (
            "../escape",
            "application/octet-stream",
            "invalid embedded resource display name",
        ),
        (
            "second.bin",
            "invalid",
            "invalid embedded resource media type",
        ),
    ] {
        let mut bad = entries.clone();
        bad[1].name = name.into();
        bad[1].media_type = media_type.into();
        assert_rejected_unchanged(&mut book, &bad, &blobs, false, expected);
    }

    let mut missing = blobs.clone();
    missing.remove(&second.id);
    assert_rejected_unchanged(&mut book, &entries, &missing, false, "not found");

    let mut unlisted = blobs.clone();
    unlisted.insert("unlisted".into(), b"orphan".to_vec());
    assert_rejected_unchanged(
        &mut book,
        &entries,
        &unlisted,
        true,
        "unlisted native resource archive entries",
    );
}

#[test]
fn rejects_duplicate_manifest_entries_and_invalid_empty_store_version_atomically() {
    let mut book = empty_book(2);
    let first = entry(0, "first.bin", b"first resource");
    let second = entry(0, "second.bin", b"second resource");
    let blobs = BTreeMap::from([
        (first.id.clone(), b"first resource".to_vec()),
        (second.id.clone(), b"second resource".to_vec()),
    ]);
    assert_rejected_unchanged(
        &mut book,
        &[first.clone(), second, first.clone()],
        &blobs,
        false,
        "duplicate embedded resource manifest entry",
    );

    book.sheets[1].resources.version = 2;
    assert_rejected_unchanged(
        &mut book,
        &[first],
        &blobs,
        false,
        "unsupported embedded resource version",
    );
}

#[test]
fn rejects_resource_size_and_manifest_count_limits_atomically() {
    let mut book = empty_book(1);
    let first = entry(0, "first.bin", b"first resource");
    let blobs = BTreeMap::from([(first.id.clone(), b"first resource".to_vec())]);
    for size in [0, MAX_RESOURCE_BYTES + 1] {
        let mut bad = first.clone();
        bad.size = size;
        assert_rejected_unchanged(
            &mut book,
            &[bad],
            &blobs,
            false,
            "embedded resource must contain 1 byte to 8 MiB",
        );
    }
    assert_rejected_unchanged(
        &mut book,
        &vec![first; MAX_RESOURCES + 1],
        &blobs,
        false,
        "workbook embedded resources exceed 128 entries",
    );
}

#[test]
fn accepts_the_exact_resource_count_limit() {
    let mut book = empty_book(1);
    let mut entries = Vec::new();
    let mut blobs = BTreeMap::new();
    for index in 0..MAX_RESOURCES {
        let bytes = (index as u32).to_le_bytes().to_vec();
        let resource = entry(0, &format!("resource-{index}"), &bytes);
        blobs.insert(resource.id.clone(), bytes);
        entries.push(resource);
    }
    let (bytes, manifest) = fixture_archive(&book, &entries, &blobs, false);
    hydrate_fixture(&mut book, &bytes, &manifest).unwrap();
    assert_eq!(book.sheets[0].resources.entries.len(), MAX_RESOURCES);
    book.validate().unwrap();
    assert_eq!(import_bytes(Format::Thinoda, &bytes).unwrap(), book);
}

#[test]
fn accepts_exact_sheet_and_workbook_limits_and_rejects_excess_atomically() {
    assert_eq!(MAX_SHEET_RESOURCE_BYTES, 4 * MAX_RESOURCE_BYTES);
    assert_eq!(MAX_WORKBOOK_RESOURCE_BYTES, 2 * MAX_SHEET_RESOURCE_BYTES);
    let book = empty_book(3);
    let mut entries = Vec::new();
    let mut blobs = BTreeMap::new();
    for index in 0..8 {
        let bytes = vec![index as u8 + 1; MAX_RESOURCE_BYTES];
        let resource = entry(index / 4, &format!("blob-{index}.bin"), &bytes);
        blobs.insert(resource.id.clone(), bytes);
        entries.push(resource);
    }

    let (bytes, manifest) = fixture_archive(&book, &entries, &blobs, false);
    let mut at_limit = book.clone();
    hydrate_fixture(&mut at_limit, &bytes, &manifest).unwrap();
    assert_eq!(
        at_limit.sheets[0].resources.byte_len(),
        MAX_SHEET_RESOURCE_BYTES
    );
    assert_eq!(
        at_limit.sheets[1].resources.byte_len(),
        MAX_SHEET_RESOURCE_BYTES
    );
    at_limit.validate().unwrap();
    drop(at_limit);

    let tail_bytes = b"x".to_vec();
    let sheet_tail = entry(0, "sheet-tail.bin", &tail_bytes);
    blobs.insert(sheet_tail.id.clone(), tail_bytes.clone());
    let mut sheet_entries = entries[..4].to_vec();
    sheet_entries.push(sheet_tail);
    let mut unchanged = book.clone();
    assert_rejected_unchanged(
        &mut unchanged,
        &sheet_entries,
        &blobs,
        false,
        "sheet embedded resources exceed 128 entries or 32 MiB",
    );

    let workbook_tail = entry(2, "workbook-tail.bin", &tail_bytes);
    let mut workbook_entries = entries;
    workbook_entries.push(workbook_tail);
    assert_rejected_unchanged(
        &mut unchanged,
        &workbook_entries,
        &blobs,
        false,
        "workbook embedded resources exceed 64 MiB",
    );
}
