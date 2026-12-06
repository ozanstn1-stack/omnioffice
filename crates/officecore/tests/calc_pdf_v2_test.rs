//! Integration tests for Calc PDF Export v2: fills drawn before text, merged
//! rectangles, explicit borders, number/currency/percentage formatting, clickable
//! links, print_area, and print_titles_rows pagination.

use lopdf::{Document, Object, ObjectId};
use officecore::layout::workbook_to_pdf;
use officecore::model::{BorderStyle, Cell, CellBorders, CellStyle, CellValue, MergeRange, Sheet, Workbook};

fn resolve_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a lopdf::Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

fn page_text(doc: &Document, page_number: u32) -> String {
    doc.extract_text(&[page_number]).unwrap_or_default()
}

#[test]
fn calc_pdf_renders_colored_cell_fills_with_text_merges_borders_and_number_formats() {
    let mut wb = Workbook::new_blank("Summary");
    {
        let sheet = &mut wb.sheets[0];
        sheet.set(
            "A1",
            Cell {
                value: CellValue::Text("Filled Header".into()),
                style: CellStyle {
                    bold: true,
                    color: Some("#0F766E".into()),
                    fill: Some("#DC2626".into()),
                    borders: CellBorders {
                        bottom: Some(BorderStyle { style: "thick".into(), color: "#7C3AED".into() }),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        sheet.merges.push(MergeRange { start: "B1".into(), end: "C2".into() });
        sheet.set(
            "B1",
            Cell {
                value: CellValue::Text("Merged Span".into()),
                style: CellStyle { fill: Some("#2563EB".into()), align: "center".into(), ..Default::default() },
                ..Default::default()
            },
        );
        sheet.set(
            "A2",
            Cell {
                value: CellValue::Number(1234.5),
                style: CellStyle { number_format: "₺#,##0.00".into(), align: "right".into(), ..Default::default() },
                ..Default::default()
            },
        );
        sheet.set(
            "A3",
            Cell {
                value: CellValue::Number(0.25),
                style: CellStyle { number_format: "0%".into(), ..Default::default() },
                ..Default::default()
            },
        );
        sheet.set(
            "A4",
            Cell {
                value: CellValue::Text("Open Details".into()),
                link: Some("#Details!A1".into()),
                ..Default::default()
            },
        );
        sheet.set(
            "A5",
            Cell {
                value: CellValue::Text("External Ref".into()),
                link: Some("https://example.org/calc-docs".into()),
                ..Default::default()
            },
        );
    }

    let mut details = Sheet::new("Details");
    details.set("A1", Cell { value: CellValue::Text("Second Sheet".into()), ..Default::default() });
    wb.sheets.push(details);

    let pdf_bytes = workbook_to_pdf(&wb, 10);
    let doc = Document::load_mem(&pdf_bytes).expect("valid Calc PDF");
    let pages = doc.get_pages();
    assert_eq!(pages.len(), 2, "expected one page per sheet");

    let ops = String::from_utf8_lossy(&doc.get_page_content(pages[&1])).into_owned();

    // Cell fill (#DC2626 -> 0.8627 0.1490 0.1490 rg) must precede cell text color (#0F766E -> 0.0588 0.4627 0.4314 rg).
    let fill_pos = ops.find("0.8627 0.1490 0.1490 rg\n").expect("red cell fill must be emitted");
    let text_pos = ops.find("0.0588 0.4627 0.4314 rg\n").expect("teal text color must be emitted");
    assert!(fill_pos < text_pos, "cell fill must be painted before cell text (fill={fill_pos}, text={text_pos})");

    // Explicit thick border (#7C3AED -> 0.4863 0.2275 0.9294 RG, 1.50 w).
    assert!(ops.contains("0.4863 0.2275 0.9294 RG\n1.50 w\n"), "missing explicit thick border ops");

    // Merged cell B1:C2 blue fill (#2563EB -> 0.1451 0.3882 0.9216 rg) should have spanned width & height.
    let merge_pos = ops.find("0.1451 0.3882 0.9216 rg\n").expect("merged cell blue fill");
    let rect_line = ops[merge_pos..].lines().nth(1).unwrap_or("");
    let nums: Vec<f64> = rect_line.split_whitespace().take(4).filter_map(|s| s.parse().ok()).collect();
    assert_eq!(nums.len(), 4, "unexpected rect line: {rect_line}");
    assert!(nums[2] >= 90.0 && nums[3] >= 40.0, "expected spanned width & height in merge rect: {nums:?}");

    let p1_text = page_text(&doc, 1);
    assert!(p1_text.contains("Filled Header"), "{p1_text}");
    assert!(p1_text.contains("Merged Span"), "{p1_text}");
    assert!(p1_text.contains("1,234.50"), "{p1_text}");
    assert!(p1_text.contains("25%"), "{p1_text}");

    let p1_dict = doc.get_dictionary(pages[&1]).expect("page 1 dict");
    let annots = p1_dict.get(b"Annots").and_then(Object::as_array).expect("page 1 /Annots");
    let mut saw_uri = false;
    let mut internal_targets: Vec<ObjectId> = Vec::new();
    for annot in annots {
        let dict = resolve_dict(&doc, annot).expect("link dict");
        if let Some(action) = dict.get(b"A").ok().and_then(|o| resolve_dict(&doc, o)) {
            if let Ok(Object::String(bytes, _)) = action.get(b"URI") {
                if String::from_utf8_lossy(bytes) == "https://example.org/calc-docs" {
                    saw_uri = true;
                }
            }
        }
        if let Ok(dest) = dict.get(b"Dest").and_then(Object::as_array) {
            if let Some(target) = dest.first().and_then(|o| o.as_reference().ok()) {
                internal_targets.push(target);
            }
        }
    }
    assert!(saw_uri, "missing external Calc hyperlink");
    assert!(internal_targets.contains(&pages[&2]), "expected #Details!A1 link to target page 2");
}

#[test]
fn calc_pdf_respects_print_titles_rows_and_print_area() {
    let mut wb = Workbook::new_blank("Report");
    {
        let sheet = &mut wb.sheets[0];
        sheet.print.print_area = Some("A1:B45".into());
        sheet.print.print_titles_rows = Some("1:2".into());
        sheet.set("A1", Cell { value: CellValue::Text("HeaderColA".into()), ..Default::default() });
        sheet.set("B1", Cell { value: CellValue::Text("HeaderColB".into()), ..Default::default() });
        sheet.set("A2", Cell { value: CellValue::Text("SubHeaderA".into()), ..Default::default() });
        sheet.set("B2", Cell { value: CellValue::Text("SubHeaderB".into()), ..Default::default() });
        sheet.set("D1", Cell { value: CellValue::Text("ExcludedOutsideCol".into()), ..Default::default() });
        sheet.set("D10", Cell { value: CellValue::Text("HiddenByPrintArea".into()), ..Default::default() });
        for row in 3..=45u32 {
            sheet.set(&format!("A{row}"), Cell { value: CellValue::Text(format!("Item {row}")), ..Default::default() });
            sheet.set(&format!("B{row}"), Cell { value: CellValue::Number(f64::from(row)), ..Default::default() });
        }
    }

    let pdf_bytes = workbook_to_pdf(&wb, 10);
    let doc = Document::load_mem(&pdf_bytes).expect("valid Calc PDF");
    let pages = doc.get_pages();
    assert!(pages.len() >= 2, "expected multiple pages for 45 rows, got {}", pages.len());

    let p1 = page_text(&doc, 1);
    let p2 = page_text(&doc, 2);
    assert!(p1.contains("HeaderColA"), "{p1}");
    assert!(!p1.contains("ExcludedOutsideCol"), "column D should be excluded by print_area: {p1}");
    assert!(!p1.contains("HiddenByPrintArea"), "column D row 10 should be excluded by print_area: {p1}");
    assert!(p2.contains("HeaderColA"), "row 1 print title must repeat on page 2: {p2}");
    assert!(p2.contains("SubHeaderA"), "row 2 print title must repeat on page 2: {p2}");
}
