//! Integration tests for Calc PDF Export v3: repeating left columns, Excel serial
//! date/time formatting, custom `&L`/`&C`/`&R`/`&P`/`&N`/`&A`/`&F` header/footer
//! expansion, and conditional formatting (highlight rules, colorScale, dataBar).

use lopdf::Document;
use officecore::layout::workbook_to_pdf;
use officecore::model::{Cell, CellStyle, CellValue, CondRule, CondThreshold, Workbook};

fn page_text(doc: &Document, page_number: u32) -> String {
    doc.extract_text(&[page_number]).unwrap_or_default()
}

#[test]
fn calc_pdf_v3_repeats_print_titles_cols_across_strips() {
    let mut wb = Workbook::new_blank("Wide");
    let sheet = &mut wb.sheets[0];
    sheet.print.print_titles_cols = Some("A:A".into());
    for col in 0..10u32 {
        sheet.col_widths.insert(col, 140.0);
        let addr = officecore::address::format(0, col);
        let text = if col == 0 { "StickyKeyCol".to_string() } else { format!("MetricCol{col}") };
        sheet.set(&addr, Cell { value: CellValue::Text(text), ..Default::default() });
    }

    let pdf = workbook_to_pdf(&wb, 10);
    let doc = Document::load_mem(&pdf).expect("valid wide Calc PDF");
    let pages = doc.get_pages();
    assert!(pages.len() >= 2, "expected horizontal strips across >=2 pages, got {}", pages.len());

    let p1 = page_text(&doc, 1);
    let p2 = page_text(&doc, 2);
    assert!(p1.contains("StickyKeyCol"), "column A must appear on page 1: {p1}");
    assert!(p2.contains("StickyKeyCol"), "print_titles_cols A:A must repeat on page 2: {p2}");
    assert!(p2.contains("MetricCol"), "page 2 should contain overflow columns: {p2}");
}

#[test]
fn calc_pdf_v3_formats_serial_dates_and_custom_header_footer() {
    let mut wb = Workbook::new_blank("QuarterlyBook");
    let sheet = &mut wb.sheets[0];
    sheet.name = "SummarySheet".into();
    sheet.print.header = "&LReport&C&A&RPage &P/&N".into();
    sheet.print.footer = "&C&F".into();
    sheet.set(
        "A1",
        Cell {
            value: CellValue::Number(45658.0),
            style: CellStyle { number_format: "dd.mm.yyyy".into(), ..Default::default() },
            ..Default::default()
        },
    );
    sheet.set(
        "A2",
        Cell {
            value: CellValue::Number(45658.0),
            style: CellStyle { number_format: "yyyy-mm-dd".into(), ..Default::default() },
            ..Default::default()
        },
    );

    let pdf = workbook_to_pdf(&wb, 10);
    let doc = Document::load_mem(&pdf).expect("valid Calc PDF with dates and header/footer");
    let p1 = page_text(&doc, 1);
    assert!(p1.contains("01.01.2025"), "expected dd.mm.yyyy for serial 45658: {p1}");
    assert!(p1.contains("2025-01-01"), "expected yyyy-mm-dd for serial 45658: {p1}");
    assert!(p1.contains("Report"), "expected &L header zone: {p1}");
    assert!(p1.contains("SummarySheet"), "expected &A sheet name: {p1}");
    assert!(p1.contains("Page 1/1"), "expected expanded &P/&N pagination: {p1}");
    assert!(p1.contains("QuarterlyBook"), "expected &F footer title: {p1}");
}

#[test]
fn calc_pdf_v3_renders_conditional_formatting_color_scale_and_data_bar() {
    let mut wb = Workbook::new_blank("CondFormats");
    let sheet = &mut wb.sheets[0];
    sheet.set("A1", Cell { value: CellValue::Number(10.0), ..Default::default() });
    sheet.set("A2", Cell { value: CellValue::Number(90.0), ..Default::default() });
    sheet.set("B1", Cell { value: CellValue::Number(0.0), ..Default::default() });
    sheet.set("B2", Cell { value: CellValue::Number(50.0), ..Default::default() });
    sheet.set("B3", Cell { value: CellValue::Number(100.0), ..Default::default() });
    sheet.set("C1", Cell { value: CellValue::Number(50.0), ..Default::default() });
    sheet.set("C2", Cell { value: CellValue::Number(100.0), ..Default::default() });

    sheet.conditional.push(CondRule {
        range: "A1:A2".into(),
        kind: "greaterThan".into(),
        values: vec!["50".into()],
        fill: Some("#EF4444".into()),
        bold: true,
        ..Default::default()
    });
    sheet.conditional.push(CondRule {
        range: "B1:B3".into(),
        kind: "colorScale".into(),
        thresholds: vec![
            CondThreshold { color: Some("#FF0000".into()), ..Default::default() },
            CondThreshold { color: Some("#FFFF00".into()), ..Default::default() },
            CondThreshold { color: Some("#00FF00".into()), ..Default::default() },
        ],
        ..Default::default()
    });
    sheet.conditional.push(CondRule {
        range: "C1:C2".into(),
        kind: "dataBar".into(),
        fill: Some("#2563EB".into()),
        ..Default::default()
    });

    let pdf = workbook_to_pdf(&wb, 10);
    let doc = Document::load_mem(&pdf).expect("valid Calc PDF with conditional formatting");
    let pages = doc.get_pages();
    let ops = String::from_utf8_lossy(&doc.get_page_content(pages[&1])).into_owned();

    // greaterThan fill (#EF4444 -> 0.9373 0.2667 0.2667 rg)
    assert!(ops.contains("0.9373 0.2667 0.2667 rg\n"), "missing greaterThan conditional fill");
    // 3-stop colorScale endpoints (red & green) and midpoint (yellow)
    assert!(ops.contains("1.0000 0.0000 0.0000 rg\n"), "missing colorScale low stop");
    assert!(ops.contains("1.0000 1.0000 0.0000 rg\n"), "missing colorScale mid stop");
    assert!(ops.contains("0.0000 1.0000 0.0000 rg\n"), "missing colorScale high stop");
    // dataBar fill (#2563EB -> 0.1451 0.3882 0.9216 rg) emitted before cell text BT
    let bar_pos = ops.find("0.1451 0.3882 0.9216 rg\n").expect("missing dataBar fill");
    let text_pos = ops[bar_pos..].find("BT\n").expect("expected text after dataBar");
    assert!(text_pos > 0, "dataBar must be painted before cell text");
}
