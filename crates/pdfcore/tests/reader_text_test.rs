mod common;

use common::{write_doc, TestDir};
use lopdf::{dictionary, Dictionary, Document, Object, Stream};
use pdfcore::docutil::add_resource_entry;
use pdfcore::reader_text::list_reader_text_runs;
use std::path::Path;

fn winansi_bytes(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| match ch {
            'ü' => 0xFC,
            'ö' => 0xF6,
            'ç' => 0xE7,
            'Ü' => 0xDC,
            'Ö' => 0xD6,
            'Ç' => 0xC7,
            c if c.is_ascii() => c as u8,
            _ => b'?',
        })
        .collect()
}

fn build_ctm_and_rotated_doc() -> Document {
    let mut doc = Document::with_version("1.7");
    let mut page_ids = Vec::new();
    let specs: [(i64, Vec<u8>); 2] = [
        (0, b"q 0.5 0 0 0.5 100 100 cm BT /F1 24 Tf 40 1200 Td (CTM Scaled Line) Tj ET Q\n".to_vec()),
        (90, {
            let mut s = b"BT /F1 18 Tf 0 1 -1 0 100 72 Tm (".to_vec();
            s.extend_from_slice(&winansi_bytes("Rotated üöç ÜÖÇ"));
            s.extend_from_slice(b") Tj ET\n");
            s
        }),
    ];
    for (rotate, bytes) in specs {
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Rotate" => rotate,
        });
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
            "Encoding" => "WinAnsiEncoding",
        });
        add_resource_entry(&mut doc, page_id, b"Font", "F1", Object::Reference(font_id)).unwrap();
        let content_id = doc.add_object(Stream::new(Dictionary::new(), bytes));
        doc.get_object_mut(page_id).unwrap().as_dict_mut().unwrap().set("Contents", Object::Reference(content_id));
        page_ids.push(page_id);
    }
    let pages_id = doc.add_object(dictionary! {
        "Type" => "Pages",
        "Kids" => page_ids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
        "Count" => page_ids.len() as i64,
    });
    for page_id in &page_ids {
        doc.get_object_mut(*page_id).unwrap().as_dict_mut().unwrap().set("Parent", Object::Reference(pages_id));
    }
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages_id) });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc
}

#[test]
fn golden_turkish_udf_pdf_extracts_clean_reader_runs() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/golden/uyap-basic.udf.pdf");
    assert!(golden.exists(), "missing golden fixture at {}", golden.display());

    let runs = list_reader_text_runs(&golden, None).expect("reader text runs");
    assert!(!runs.is_empty(), "expected reader runs from uyap-basic golden PDF");
    for run in &runs {
        assert!(!run.text.contains('\0'), "run contains NUL byte: {:?}", run.text);
        assert!(!run.text.contains('\u{FFFD}'), "run contains replacement char: {:?}", run.text);
        assert!(run.x.is_finite() && run.y.is_finite() && run.width_pt > 0.0 && run.font_size_pt >= 1.0);
    }

    if pdfcore::render::is_available() {
        let geoms = pdfcore::render::page_geometries(&golden, None).expect("geoms");
        let joined: String = runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
        assert!(
            joined.contains("Temel") && joined.contains("biçiminde") && joined.contains("üretilmiş"),
            "joined={joined}"
        );
        for run in &runs {
            let geom = geoms.iter().find(|g| g.page == run.page).expect("page geom");
            assert!(run.x >= -2.0 && run.x <= geom.display_width_pt + 2.0, "x out of bounds: {run:?}");
            assert!(run.y >= -2.0 && run.y <= geom.display_height_pt + 2.0, "y out of bounds: {run:?}");
        }
    }
}

#[test]
fn synthetic_ctm_scaled_and_rotated_pages_produce_clean_display_coords() {
    let dir = TestDir::new();
    let path = dir.path("ctm-rotated.pdf");
    write_doc(&mut build_ctm_and_rotated_doc(), &path);

    let runs = list_reader_text_runs(&path, None).expect("reader text runs");
    assert!(!runs.is_empty(), "expected runs for synthetic CTM/rotated PDF");
    for run in &runs {
        assert!(!run.text.contains('\0') && !run.text.contains('\u{FFFD}'), "bad text: {:?}", run.text);
    }

    if pdfcore::render::is_available() {
        let geoms = pdfcore::render::page_geometries(&path, None).expect("geoms");
        let p1: Vec<_> = runs.iter().filter(|r| r.page == 1).collect();
        let p2: Vec<_> = runs.iter().filter(|r| r.page == 2).collect();
        let ctm_run = p1.iter().find(|r| r.text.contains("CTM Scaled Line")).expect("CTM Scaled Line on p1");
        assert!((ctm_run.x - 120.0).abs() < 15.0, "unexpected CTM x: {ctm_run:?}");
        assert!((ctm_run.y - 700.0).abs() < 20.0, "unexpected CTM y: {ctm_run:?}");
        assert!(p2.iter().any(|r| r.text.contains("Rotated üöç ÜÖÇ")), "p2={p2:?}");
        assert!((geoms[1].display_width_pt - 842.0).abs() < 1.0);
        assert!((geoms[1].display_height_pt - 595.0).abs() < 1.0);
        for run in p1.into_iter().chain(p2) {
            let geom = &geoms[(run.page - 1) as usize];
            assert!(
                run.x >= -2.0 && run.x + run.width_pt <= geom.display_width_pt + 4.0,
                "horizontal bounds mismatch on page {}: {run:?} vs {geom:?}",
                run.page
            );
            assert!(
                run.y >= -2.0 && run.y + run.font_size_pt <= geom.display_height_pt + 4.0,
                "vertical bounds mismatch on page {}: {run:?} vs {geom:?}",
                run.page
            );
        }
    }
}
