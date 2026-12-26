//! Unit and integration tests for `office.rs` and its split submodules.

use crate::office::*;
use crate::office_storage::{collect_blob_refs, rehydrate_blobs, sanitize_blob_hash, sanitize_key};

#[test]
fn sanitize_rejects_traversal() {
    assert!(sanitize_key("../secret").is_err());
    assert!(sanitize_key("notes").is_ok());
    assert!(sanitize_key("").is_err());
    assert!(sanitize_key("a/b").is_err());
}

#[test]
fn blob_reference_validation() {
    assert!(sanitize_blob_hash("../x").is_err());
    assert!(sanitize_blob_hash("").is_err());
    assert!(sanitize_blob_hash("zz").is_err());
    assert_eq!(sanitize_blob_hash("A1B2").unwrap(), "a1b2");
}

#[test]
fn invoice_qr_serializes_camel_case() {
    // The Invoices screen reads `qr.taxIdValid`; a snake_case key arrived as
    // undefined and left the tax-id badge red for every valid document.
    let qr = InvoiceQr {
        payload: pdfcore::gibqr::GibQr::default(),
        raw: String::new(),
        page: 1,
        tax_id_valid: true,
        warnings: Vec::new(),
    };
    let json = serde_json::to_value(&qr).expect("serialize");
    assert!(json.get("taxIdValid").is_some(), "the UI reads camelCase: {json}");
    assert!(json.get("tax_id_valid").is_none(), "snake_case must not leak: {json}");
}

#[test]
fn blob_refs_are_collected_for_gc() {
    let model = serde_json::json!({
        "blocks": [
            { "image": { "blobRef": "AABB" } },
            { "image": { "blobRef": "ccdd" } },
            { "note": "no blob here" }
        ]
    });
    let mut refs = std::collections::HashSet::new();
    collect_blob_refs(&model, &mut refs);
    // Lower-cased, and only real references are kept.
    assert!(refs.contains("aabb"));
    assert!(refs.contains("ccdd"));
    assert_eq!(refs.len(), 2);
}

#[test]
fn rehydrate_restores_images_and_fails_loudly_on_a_missing_blob() {
    let dir = std::env::temp_dir().join(format!("omnioffice-blob-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(dir.join("abcd"), "IMAGEDATA").unwrap();

    let mut model = serde_json::json!({ "blocks": [ { "blobRef": "abcd", "name": "a.png" } ] });
    rehydrate_blobs(&mut model, &dir).unwrap();
    assert_eq!(model["blocks"][0]["dataBase64"], "IMAGEDATA");
    assert!(model["blocks"][0].get("blobRef").is_none());

    let mut missing = serde_json::json!({ "blobRef": "deadbeef" });
    assert!(rehydrate_blobs(&mut missing, &dir).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extension_detection() {
    assert_eq!(kind_for_extension("docx"), Some("writer"));
    assert_eq!(kind_for_extension("doc"), None);
    assert_eq!(kind_for_extension("udf"), Some("writer"));
    assert_eq!(kind_for_extension("xlsx"), Some("calc"));
    assert_eq!(kind_for_extension("pptx"), Some("impress"));
    assert_eq!(kind_for_extension("pdf"), None);
}

#[test]
fn conversion_targets_include_new_formats() {
    let pdf_targets = office_conversion_targets("pdf".into());
    assert!(pdf_targets.contains(&"jpg".into()));
    assert!(pdf_targets.contains(&"png".into()));
    assert!(pdf_targets.contains(&"txt".into()));
    assert!(pdf_targets.contains(&"docx".into()));
    assert!(pdf_targets.contains(&"xlsx".into()));
    assert!(pdf_targets.contains(&"ods".into()));
    assert!(pdf_targets.contains(&"csv".into()));
    assert!(pdf_targets.contains(&"oswk".into()));

    let doc_targets = office_conversion_targets("doc".into());
    assert!(doc_targets.contains(&"pdf".into()));
    assert!(doc_targets.contains(&"docx".into()));

    // UYAP `.udf` is experimental: never listed as a source or a target
    // until real UYAP files verify the round trip (RELEASE_READINESS.md).
    assert!(office_conversion_targets("udf".into()).is_empty());
    assert!(!office_conversion_targets("docx".into()).contains(&"udf".into()));
    assert!(!office_conversion_targets("odt".into()).contains(&"udf".into()));
}

#[test]
fn udf_opens_saves_and_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("karar.udf");
    let mut document = officecore::model::TextDocument::new_blank("Karar");
    document.blocks = vec![
        officecore::model::Block::Paragraph {
            props: officecore::model::ParaProps { align: "center".into(), ..Default::default() },
            runs: vec![officecore::model::Run {
                text: "Türkçe karar metni".into(), bold: true, ..Default::default()
            }],
        },
        officecore::model::Block::Paragraph {
            props: Default::default(),
            runs: vec![officecore::model::Run { text: "Gerekçe".into(), ..Default::default() }],
        },
    ];
    let model = serde_json::to_value(&document).unwrap();
    save_model("writer", model, &path).unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"), "the UDF is a ZIP");

    let opened = open_path(&path).unwrap();
    assert_eq!(opened.kind, "writer");
    assert_eq!(opened.title, "Karar");
    assert!(opened.warnings.is_empty(), "warnings: {:?}", opened.warnings);
    let reopened: officecore::model::TextDocument = serde_json::from_value(opened.model).unwrap();
    assert!(reopened.plain_text().contains("Türkçe karar metni"));

    // Both conversions the format promises must work.
    let docx = dir.path().join("karar.docx");
    convert(&path, &docx, &Default::default()).unwrap();
    let back = officecore::docx::read_docx_file(&docx).unwrap();
    assert!(back.document.plain_text().contains("Türkçe karar metni"));

    let pdf = dir.path().join("karar.pdf");
    convert(&path, &pdf, &Default::default()).unwrap();
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
}

#[test]
fn invoice_opens_and_builds_a_vat_summary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fatura.xml");
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:ID>GIB2026000000009</cbc:ID>
  <cbc:UUID>ettn-9</cbc:UUID>
  <cbc:IssueDate>2026-05-06</cbc:IssueDate>
  <cbc:DocumentCurrencyCode>TRY</cbc:DocumentCurrencyCode>
  <cac:AccountingSupplierParty><cac:Party><cac:PartyName><cbc:Name>Satıcı A.Ş.</cbc:Name></cac:PartyName></cac:Party></cac:AccountingSupplierParty>
  <cac:TaxTotal><cbc:TaxAmount>200.00</cbc:TaxAmount>
    <cac:TaxSubtotal><cbc:TaxableAmount>1000.00</cbc:TaxableAmount><cbc:TaxAmount>200.00</cbc:TaxAmount><cbc:Percent>20.00</cbc:Percent></cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount>1000.00</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount>1000.00</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount>1200.00</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount>1200.00</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:InvoicedQuantity>10</cbc:InvoicedQuantity>
    <cbc:LineExtensionAmount>1000.00</cbc:LineExtensionAmount>
    <cac:TaxTotal><cbc:TaxAmount>200.00</cbc:TaxAmount><cac:TaxSubtotal><cbc:TaxableAmount>1000.00</cbc:TaxableAmount><cbc:TaxAmount>200.00</cbc:TaxAmount><cbc:Percent>20.00</cbc:Percent></cac:TaxSubtotal></cac:TaxTotal>
    <cac:Item><cbc:Name>Hizmet</cbc:Name></cac:Item>
    <cac:Price><cbc:PriceAmount>100.00</cbc:PriceAmount></cac:Price>
  </cac:InvoiceLine>
</Invoice>"#;
    std::fs::write(&path, xml).unwrap();

    // The reader returns the fields and a Writer model that exports to PDF.
    let read = officecore::ubl::read_ubl_file(&path).unwrap();
    assert_eq!(read.invoice.number, "GIB2026000000009");
    assert!(read.issues.is_empty(), "issues: {:?}", read.issues);
    let document = officecore::ubl::invoice_to_document(&read.invoice);
    assert!(officecore::layout::document_to_pdf(&document).starts_with(b"%PDF"));

    // The VAT summary aggregates the invoice into a Calc workbook.
    let workbook = officecore::ubl::vat_summary_workbook(&[read.invoice]);
    assert_eq!(workbook.sheets[0].name, "KDV Özeti");
    let package = officecore::xlsx::write_xlsx_package(&workbook).unwrap();
    assert!(package.bytes.starts_with(b"PK"));
}

/// A two-page PDF: heading, paragraph and bullets, then a heading and a
/// paragraph, with a page number in each footer.
fn write_sample_pdf(path: &Path) {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut doc = Document::new();
    let regular = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    }));
    let bold = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold", "Encoding" => "WinAnsiEncoding",
    }));
    let resources = doc.add_object(Object::Dictionary(dictionary! {
        "Font" => dictionary! { "F1" => regular, "F2" => bold },
    }));
    let pages: [&[(&str, f64, f64, &str)]; 2] = [
        &[
            ("F2", 24.0, 760.0, "Quarterly Notes"),
            ("F1", 11.0, 716.0, "The first quarter went well and the team shipped every feature that was planned"),
            ("F1", 11.0, 702.0, "for the release, including the new importer."),
            ("F1", 11.0, 678.0, "- Faster start up"),
            ("F1", 11.0, 664.0, "- Smaller installers"),
            ("F1", 10.0, 40.0, "1"),
        ],
        &[
            ("F2", 24.0, 760.0, "Next Steps"),
            ("F1", 11.0, 716.0, "Planning for the second quarter starts next week with a review of the backlog."),
            ("F1", 10.0, 40.0, "2"),
        ],
    ];
    let mut kids = Vec::new();
    for rows in pages {
        let mut content = String::new();
        for (font, size, y, text) in rows {
            let x = if *y < 100.0 { 296.0 } else { 72.0 };
            content.push_str(&format!("BT\n/{font} {size} Tf\n{x} {y} Td\n({text}) Tj\nET\n"));
        }
        let content_id = doc.add_object(Object::Stream(Stream::new(dictionary! {}, content.into_bytes())));
        kids.push(doc.add_object(Object::Dictionary(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources,
            "Contents" => content_id,
        })));
    }
    let pages_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => kids.iter().map(|id| Object::Reference(*id)).collect::<Vec<Object>>(),
        "Count" => kids.len() as i64,
    }));
    for id in &kids {
        doc.get_object_mut(*id).unwrap().as_dict_mut().unwrap().set("Parent", Object::Reference(pages_id));
    }
    let catalog = doc.add_object(Object::Dictionary(dictionary! { "Type" => "Catalog", "Pages" => pages_id }));
    doc.trailer.set("Root", Object::Reference(catalog));
    doc.save(path).expect("save pdf");
}

#[test]
fn pdf_to_docx_keeps_headings_lists_and_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output) = (dir.path().join("notes.pdf"), dir.path().join("notes.docx"));
    write_sample_pdf(&input);
    convert(&input, &output, &ConvertOptions::default()).expect("convert");

    let read = docx::read_docx_file(&output).expect("read docx");
    let paragraphs: Vec<(&ParaProps, String)> = read
        .document
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph { props, runs } => Some((props, runs.iter().map(|run| run.text.as_str()).collect())),
            _ => None,
        })
        .collect();
    let texts: Vec<&str> = paragraphs.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(
            texts,
            [
                "Quarterly Notes",
                "The first quarter went well and the team shipped every feature that was planned for the release, including the new importer.",
                "Faster start up",
                "Smaller installers",
                "Next Steps",
                "Planning for the second quarter starts next week with a review of the backlog.",
            ]
        );
    assert_eq!(paragraphs[0].0.style, "Heading1");
    assert_eq!(paragraphs[1].0.style, "Normal");
    assert!(paragraphs[2].0.list.as_ref().is_some_and(|list| list.kind == "bullet"));
    assert!(paragraphs[3].0.list.is_some());
    assert!(paragraphs[4].0.page_break_before);
    assert!(!paragraphs[0].0.page_break_before);
    assert!(!paragraphs[5].0.page_break_before);
}

/// A one-page PDF with a two-column, three-row table and a short line
/// above it; every cell is its own text-positioning run.
fn write_table_pdf(path: &Path) {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut doc = Document::new();
    let regular = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    }));
    let resources = doc.add_object(Object::Dictionary(dictionary! { "Font" => dictionary! { "F1" => regular } }));
    let rows = [(640.0, "Station", "Flow rate"), (626.0, "North bridge", "12"), (612.0, "Old mill", "9")];
    let mut content = String::from("BT\n/F1 11 Tf\n72 700 Td\n(Measurements) Tj\nET\n");
    for (y, left, right) in rows {
        content.push_str(&format!(
            "BT\n/F1 11 Tf\n72 {y} Td\n({left}) Tj\nET\nBT\n/F1 11 Tf\n320 {y} Td\n({right}) Tj\nET\n"
        ));
    }
    let content_id = doc.add_object(Object::Stream(Stream::new(dictionary! {}, content.into_bytes())));
    let page_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Page",
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => resources,
        "Contents" => content_id,
    }));
    let pages_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => vec![Object::Reference(page_id)],
        "Count" => 1,
    }));
    doc.get_object_mut(page_id).unwrap().as_dict_mut().unwrap().set("Parent", Object::Reference(pages_id));
    let catalog = doc.add_object(Object::Dictionary(dictionary! { "Type" => "Catalog", "Pages" => pages_id }));
    doc.trailer.set("Root", Object::Reference(catalog));
    doc.save(path).expect("save pdf");
}

#[test]
fn pdf_to_docx_recovers_simple_tables() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output) = (dir.path().join("table.pdf"), dir.path().join("table.docx"));
    write_table_pdf(&input);
    convert(&input, &output, &ConvertOptions::default()).expect("convert");

    let read = docx::read_docx_file(&output).expect("read docx");
    let table = read
        .document
        .blocks
        .iter()
        .find_map(|block| match block {
            Block::Table { table } => Some(table),
            _ => None,
        })
        .expect("the recovered document must contain a table");
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.rows[0].cells.len(), 2);
    assert_eq!(table.rows[0].cells[0].blocks[0].plain_text().trim(), "Station");
    assert_eq!(table.rows[0].cells[1].blocks[0].plain_text().trim(), "Flow rate");
    assert!(table.rows[1].cells[0].blocks[0].plain_text().contains("North bridge"));
    assert!(table.rows[2].cells[1].blocks[0].plain_text().contains("9"));
    assert!(table.borders);
    assert!(table.column_widths_pt.iter().all(|width| *width > 0.0));
    assert!(read.document.blocks.iter().any(|block| matches!(block, Block::Paragraph { .. })));
}

#[test]
fn protected_pdf_needs_its_password_to_convert() {
    use pdfcore::docutil::OverwritePolicy;
    use pdfcore::security::{protect_pdf, ProtectOptions};

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("notes.pdf");
    let protected = dir.path().join("notes-locked.pdf");
    let output = dir.path().join("notes.docx");
    write_sample_pdf(&input);
    let options = ProtectOptions {
        user_password: "s3cret".into(),
        owner_password: "s3cret".into(),
        allow_printing: true,
        allow_copying: true,
        allow_editing: true,
        allow_commenting: true,
    };
    protect_pdf(&input, &protected, &options, OverwritePolicy::Replace, None).expect("protect");

    // No password: the real PasswordRequired error, not an empty document.
    let error = convert(&protected, &output, &ConvertOptions::default()).expect_err("password required");
    assert_eq!((error.code.as_str(), output.exists()), ("password_required", false));

    // A wrong password is reported as such.
    let wrong = ConvertOptions { password: Some("guess".into()), ..Default::default() };
    let error = convert(&protected, &output, &wrong).expect_err("wrong password");
    assert_eq!(error.code, "wrong_password");

    // The right password converts.
    let right = ConvertOptions { password: Some("s3cret".into()), ..Default::default() };
    convert(&protected, &output, &right).expect("convert with password");
    let read = docx::read_docx_file(&output).expect("read docx");
    assert!(read.document.plain_text().contains("Quarterly Notes"));
}

#[test]
fn timestamp_is_iso_like() {
    let value = timestamp();
    assert_eq!(value.len(), 20);
    assert!(value.ends_with('Z'));
}

#[test]
fn writer_pdf_watermark_is_applied_as_a_new_revision() {
    let mut document = TextDocument::new_blank("Watermark");
    document.blocks = vec![Block::paragraph("Body")];
    let plain = layout::document_to_pdf(&document);

    // No watermark: the bytes pass through untouched.
    let (same, warning) = watermark_pdf(plain.clone(), None);
    assert_eq!(plain, same);
    assert!(warning.is_none());

    document.watermark = Some(Watermark::default());
    let (marked, warning) = watermark_pdf(plain.clone(), document.watermark.as_ref());
    assert!(warning.is_none(), "warning: {warning:?}");
    assert_ne!(plain, marked, "the watermark must change the produced PDF");
    assert!(marked.starts_with(b"%PDF"));
}

#[test]
fn odp_save_surfaces_package_warnings() {
    let mut deck = Deck::new_blank("Deck");
    let mut chart = SlideObject::new("chart", 10.0, 10.0, 300.0, 200.0);
    // Radar charts cannot be written to ODP, so the package must warn.
    chart.chart = Some(ChartData {
        kind: "radar".into(),
        series: vec![ChartSeries { name: "S".into(), range: "A1:A3".into(), color: None }],
        ..Default::default()
    });
    deck.slides[0].objects.push(chart);
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("deck.odp");
    let saved = save_model("impress", serde_json::to_value(&deck).unwrap(), &path).expect("save odp");
    assert!(!saved.warnings.is_empty(), "the ODP package warnings must be surfaced");
    assert!(path.exists());
}

#[test]
fn convert_docx_to_epub_and_back_roundtrips_text() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("book.docx");
    let epub_path = dir.path().join("book.epub");
    let back = dir.path().join("book-back.docx");
    let mut doc = TextDocument::new_blank("Kitap");
    doc.blocks = vec![Block::heading("Giriş", 1), Block::paragraph("Örnek paragraf")];
    officecore::docx::write_docx_file(&src, &doc).unwrap();
    convert(&src, &epub_path, &ConvertOptions::default()).expect("docx -> epub");
    convert(&epub_path, &back, &ConvertOptions::default()).expect("epub -> docx");
    let read = officecore::docx::read_docx_file(&back).unwrap();
    let text = read.document.plain_text();
    assert!(text.contains("Giriş"), "{text}");
    assert!(text.contains("Örnek paragraf"), "{text}");
}
