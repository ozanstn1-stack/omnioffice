//! Integration tests for Office -> PDF native `/Outlines` bookmark hierarchies
//! and clickable external (`/URI`) + internal (`/Dest`) link annotations.

use lopdf::{Document, Object, ObjectId};
use officecore::layout::{deck_to_pdf, document_to_pdf, workbook_to_pdf};
use officecore::model::{
    Block, Bookmark, ChartData, ChartPlacement, Deck, ParaProps, Run, Sheet, Slide, SlideObject, TextDocument,
    TextFrame, TextParagraph, TocEntry, Workbook,
};

fn decode_pdf_string(obj: &Object) -> String {
    let Ok(bytes) = obj.as_str() else {
        return String::new();
    };
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (chunks, _) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks.iter().map(|&c| u16::from_be_bytes(c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[derive(Debug)]
struct CollectedOutline {
    title: String,
    depth: usize,
    dest_page: Option<ObjectId>,
}

fn walk_outline_siblings(doc: &Document, first: ObjectId, depth: usize, out: &mut Vec<CollectedOutline>) {
    let mut cur = Some(first);
    let mut guard = 0;
    while let Some(id) = cur {
        guard += 1;
        assert!(guard < 256, "cycle in PDF outline sibling list");
        let dict = doc.get_dictionary(id).expect("outline item dict");
        let title = dict.get(b"Title").map(decode_pdf_string).unwrap_or_default();
        let dest_page = dict
            .get(b"Dest")
            .ok()
            .and_then(|d| d.as_array().ok())
            .and_then(|arr| arr.first())
            .and_then(|o| o.as_reference().ok());
        out.push(CollectedOutline { title, depth, dest_page });
        if let Ok(child) = dict.get(b"First").and_then(Object::as_reference) {
            walk_outline_siblings(doc, child, depth + 1, out);
        }
        cur = dict.get(b"Next").and_then(Object::as_reference).ok();
    }
}

fn collect_outlines(doc: &Document) -> Vec<CollectedOutline> {
    let catalog = doc.catalog().expect("catalog");
    let root_id = catalog.get(b"Outlines").and_then(Object::as_reference).expect("Catalog /Outlines");
    let root = doc.get_dictionary(root_id).expect("Outlines root");
    let mut out = Vec::new();
    if let Ok(first) = root.get(b"First").and_then(Object::as_reference) {
        walk_outline_siblings(doc, first, 0, &mut out);
    }
    out
}

fn resolve_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a lopdf::Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

#[test]
fn writer_pdf_emits_hierarchical_outlines_and_clickable_internal_and_external_links() {
    let mut doc = TextDocument::new_blank("Outline and Link Report");
    doc.blocks = vec![
        Block::Toc { entries: vec![TocEntry { text: "Chapter One".into(), level: 1, page: 0, anchor: 1 }] },
        Block::Paragraph {
            props: ParaProps { style: "Heading 1".into(), ..Default::default() },
            runs: vec![Run { text: "Chapter One".into(), ..Default::default() }],
        },
        Block::Paragraph {
            props: ParaProps::default(),
            runs: vec![
                Run { text: "Jump to appendix".into(), link: Some("#appendix_bm".into()), ..Default::default() },
                Run { text: " | ".into(), ..Default::default() },
                Run {
                    text: "External Docs".into(),
                    link: Some("https://example.org/docs".into()),
                    ..Default::default()
                },
            ],
        },
        Block::Paragraph {
            props: ParaProps { style: "Heading 2".into(), ..Default::default() },
            runs: vec![Run { text: "Section 1.1 Details".into(), ..Default::default() }],
        },
        Block::PageBreak,
        Block::Paragraph {
            props: ParaProps { style: "Heading 1".into(), ..Default::default() },
            runs: vec![Run { text: "Appendix Target".into(), ..Default::default() }],
        },
    ];
    doc.bookmarks = vec![Bookmark { id: "bm1".into(), name: "appendix_bm".into(), block: 5, offset: 0 }];

    let bytes = document_to_pdf(&doc);
    let pdf = Document::load_mem(&bytes).expect("valid PDF");
    let pages = pdf.get_pages();
    assert_eq!(pages.len(), 2, "expected 2 Writer pages");
    let page1_id = pages[&1];
    let page2_id = pages[&2];

    let catalog = pdf.catalog().expect("catalog");
    assert_eq!(catalog.get(b"PageMode").and_then(Object::as_name).ok(), Some(b"UseOutlines".as_slice()));

    let outlines = collect_outlines(&pdf);
    assert_eq!(outlines.len(), 3, "expected H1, H2, H1 outline items: {outlines:?}");
    assert_eq!(outlines[0].title, "Chapter One");
    assert_eq!(outlines[0].depth, 0);
    assert_eq!(outlines[0].dest_page, Some(page1_id));
    assert_eq!(outlines[1].title, "Section 1.1 Details");
    assert_eq!(outlines[1].depth, 1);
    assert_eq!(outlines[1].dest_page, Some(page1_id));
    assert_eq!(outlines[2].title, "Appendix Target");
    assert_eq!(outlines[2].depth, 0);
    assert_eq!(outlines[2].dest_page, Some(page2_id));

    let page1_dict = pdf.get_dictionary(page1_id).expect("page 1 dict");
    let annots = page1_dict.get(b"Annots").and_then(Object::as_array).expect("page 1 /Annots");
    let mut saw_external = false;
    let mut internal_dests: Vec<ObjectId> = Vec::new();
    for annot in annots {
        let dict = resolve_dict(&pdf, annot).expect("link annot dict");
        assert_eq!(dict.get(b"Subtype").and_then(Object::as_name).ok(), Some(b"Link".as_slice()));
        if let Ok(action_obj) = dict.get(b"A") {
            let action = resolve_dict(&pdf, action_obj).expect("action dict");
            if action.get(b"S").and_then(Object::as_name).ok() == Some(b"URI".as_slice()) {
                let uri = action.get(b"URI").map(decode_pdf_string).unwrap_or_default();
                if uri == "https://example.org/docs" {
                    saw_external = true;
                }
            }
        }
        if let Ok(dest) = dict.get(b"Dest").and_then(Object::as_array) {
            if let Some(target_page) = dest.first().and_then(|o| o.as_reference().ok()) {
                internal_dests.push(target_page);
            }
        }
    }
    assert!(saw_external, "missing external /URI link annotation");
    assert!(internal_dests.contains(&page1_id), "expected TOC link targeting page 1: {internal_dests:?}");
    assert!(internal_dests.contains(&page2_id), "expected #appendix_bm link targeting page 2: {internal_dests:?}");
}

#[test]
fn impress_and_calc_pdfs_emit_slide_and_sheet_outlines() {
    let mut slide1_title = SlideObject::new("text", 48.0, 40.0, 600.0, 60.0);
    slide1_title.placeholder = Some("title".into());
    slide1_title.text = Some(TextFrame {
        paragraphs: vec![TextParagraph {
            text: "Quarterly Review".into(),
            runs: vec![Run {
                text: "Quarterly Review".into(),
                link: Some("https://omnioffice.example/slides".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut slide2_title = SlideObject::new("text", 48.0, 40.0, 600.0, 60.0);
    slide2_title.placeholder = Some("title".into());
    slide2_title.text = Some(TextFrame {
        paragraphs: vec![TextParagraph { text: "Roadmap 2027".into(), ..Default::default() }],
        ..Default::default()
    });
    let mut deck = Deck::new_blank("Deck");
    deck.slides = vec![
        Slide { id: "s1".into(), objects: vec![slide1_title], ..Default::default() },
        Slide { id: "s2".into(), objects: vec![slide2_title], ..Default::default() },
    ];

    let deck_pdf = Document::load_mem(&deck_to_pdf(&deck)).expect("valid Impress PDF");
    assert_eq!(
        deck_pdf.catalog().unwrap().get(b"PageMode").and_then(Object::as_name).ok(),
        Some(b"UseOutlines".as_slice())
    );
    let deck_pages = deck_pdf.get_pages();
    let deck_outlines = collect_outlines(&deck_pdf);
    assert_eq!(deck_outlines.len(), 2);
    assert_eq!(deck_outlines[0].title, "Quarterly Review");
    assert_eq!(deck_outlines[0].dest_page, Some(deck_pages[&1]));
    assert_eq!(deck_outlines[1].title, "Roadmap 2027");
    assert_eq!(deck_outlines[1].dest_page, Some(deck_pages[&2]));

    let mut wb = Workbook::new_blank("Summary");
    wb.sheets[0].name = "Summary".into();
    wb.sheets[0].set(
        "A1",
        officecore::model::Cell { value: officecore::model::CellValue::Text("Metric".into()), ..Default::default() },
    );
    wb.sheets[0].charts.push(ChartPlacement {
        id: "chart1".into(),
        chart: ChartData {
            kind: "column".into(),
            title: "Sales Overview".into(),
            categories_cache: vec!["Q1".into()],
            series_values_cache: vec![vec![42.0]],
            ..Default::default()
        },
        anchor: "A3".into(),
        width_px: 300.0,
        height_px: 180.0,
    });
    let mut sheet2 = Sheet::new("Details");
    sheet2.set(
        "A1",
        officecore::model::Cell { value: officecore::model::CellValue::Text("Row 1".into()), ..Default::default() },
    );
    wb.sheets.push(sheet2);

    let calc_pdf = Document::load_mem(&workbook_to_pdf(&wb, 10)).expect("valid Calc PDF");
    assert_eq!(
        calc_pdf.catalog().unwrap().get(b"PageMode").and_then(Object::as_name).ok(),
        Some(b"UseOutlines".as_slice())
    );
    let calc_outlines = collect_outlines(&calc_pdf);
    assert!(calc_outlines.iter().any(|o| o.title == "Summary" && o.depth == 0), "{calc_outlines:?}");
    assert!(calc_outlines.iter().any(|o| o.title == "Summary — Charts" && o.depth == 1), "{calc_outlines:?}");
    assert!(calc_outlines.iter().any(|o| o.title == "Details" && o.depth == 0), "{calc_outlines:?}");
}
