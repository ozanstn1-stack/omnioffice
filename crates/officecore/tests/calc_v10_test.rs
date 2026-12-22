//! Integration tests for Calc 10.0 (`_xlfn.` round-trip for new array functions and PDF chart trendlines).

use lopdf::Document;
use officecore::layout::workbook_to_pdf;
use officecore::model::{Cell, CellValue, ChartData, ChartPlacement, ChartSeries, Workbook};
use officecore::pdfcanvas::FontSet;

fn text_cell(s: &str) -> Cell {
    Cell { value: CellValue::Text(s.to_string()), ..Default::default() }
}

fn num_cell(v: f64) -> Cell {
    Cell { value: CellValue::Number(v), ..Default::default() }
}

fn formula_cell(f: &str, cached: CellValue) -> Cell {
    Cell { value: cached, formula: Some(f.to_string()), ..Default::default() }
}

fn page_ops(bytes: &[u8]) -> Vec<String> {
    let doc = Document::load_mem(bytes).expect("export must produce a valid PDF");
    doc.get_pages().values().map(|&id| String::from_utf8_lossy(&doc.get_page_content(id)).into_owned()).collect()
}

#[test]
fn xlsx_and_ods_roundtrip_v10_xlfn_formulas() {
    let mut wb = Workbook::new_blank("Data");
    let sheet = &mut wb.sheets[0];
    sheet.set("A1", text_cell("Region"));
    sheet.set("B1", text_cell("Q"));
    sheet.set("C1", text_cell("Val"));
    sheet.set("A2", text_cell("North"));
    sheet.set("B2", text_cell("Q1"));
    sheet.set("C2", num_cell(10.0));
    sheet.set("A3", text_cell("South"));
    sheet.set("B3", text_cell("Q2"));
    sheet.set("C3", num_cell(30.0));
    sheet.set("E1", formula_cell("=PERCENTOF(C2:C2,C2:C3)", CellValue::Number(0.25)));
    sheet.set("E2", formula_cell("=TRIMRANGE(A1:C3)", CellValue::Text("Region".into())));
    sheet.set("E3", formula_cell("=GROUPBY(A1:A3,C1:C3,SUM)", CellValue::Text("North".into())));
    sheet.set("E4", formula_cell("=PIVOTBY(A1:A3,B1:B3,C1:C3,SUM)", CellValue::Text("North".into())));

    let xlsx_bytes = officecore::xlsx::write_xlsx(&wb).expect("write xlsx");
    let raw_zip = officecore::zip::ZipReader::open(xlsx_bytes.clone()).expect("open zip");
    let sheet_xml = raw_zip.read_text("xl/worksheets/sheet1.xml").expect("sheet1.xml");
    assert!(sheet_xml.contains("_xlfn.PERCENTOF("), "expected _xlfn.PERCENTOF in sheet1.xml");
    assert!(sheet_xml.contains("_xlfn.TRIMRANGE("), "expected _xlfn.TRIMRANGE in sheet1.xml");
    assert!(sheet_xml.contains("_xlfn.GROUPBY("), "expected _xlfn.GROUPBY in sheet1.xml");
    assert!(sheet_xml.contains("_xlfn.PIVOTBY("), "expected _xlfn.PIVOTBY in sheet1.xml");

    let reopened = officecore::xlsx::read_workbook_bytes(&xlsx_bytes).expect("read xlsx");
    let s = &reopened.workbook.sheets[0];
    assert_eq!(s.cells["E1"].formula.as_deref(), Some("=PERCENTOF(C2:C2,C2:C3)"));
    assert_eq!(s.cells["E2"].formula.as_deref(), Some("=TRIMRANGE(A1:C3)"));
    assert_eq!(s.cells["E3"].formula.as_deref(), Some("=GROUPBY(A1:A3,C1:C3,SUM)"));
    assert_eq!(s.cells["E4"].formula.as_deref(), Some("=PIVOTBY(A1:A3,B1:B3,C1:C3,SUM)"));

    let ods_bytes = officecore::odf::write_ods(&wb).expect("write ods");
    let ods_back = officecore::odf::read_ods(&ods_bytes).expect("read ods");
    assert_eq!(ods_back.workbook.sheets[0].cells["E1"].formula.as_deref(), Some("=PERCENTOF(C2:C2,C2:C3)"));
}

#[test]
fn pdf_chart_renders_trendline_and_r2() {
    let fonts = FontSet::new();
    let expected_r2_hex = format!("<{}>", fonts.pick(true).encode("R^2 = 1.000"));

    let mut wb = Workbook::new_blank("Sales");
    let sheet = &mut wb.sheets[0];
    sheet.set("A1", text_cell("1"));
    sheet.set("A2", text_cell("2"));
    sheet.set("A3", text_cell("3"));
    sheet.set("B1", num_cell(10.0));
    sheet.set("B2", num_cell(20.0));
    sheet.set("B3", num_cell(30.0));

    let linear = ChartData {
        kind: "line".into(),
        title: "Growth".into(),
        categories: "A1:A3".into(),
        series: vec![ChartSeries { name: "Rev".into(), range: "B1:B3".into(), color: None }],
        trendline: Some("linear".into()),
        show_r2: true,
        ..Default::default()
    };
    sheet.charts.push(ChartPlacement {
        id: "c-linear".into(),
        chart: linear,
        anchor: "D1".into(),
        width_px: 480.0,
        height_px: 300.0,
    });
    let pdf = workbook_to_pdf(&wb, 10);
    let pages = page_ops(&pdf);
    assert!(pages.len() >= 2, "expected table page plus chart page");
    let chart_ops = &pages[1];
    assert!(chart_ops.contains("[6 4] 0 d"), "expected dashed trendline stroke");
    assert!(chart_ops.contains(&expected_r2_hex), "expected encoded R^2 = 1.000 annotation");

    let mut scatter_wb = Workbook::new_blank("ScatterSales");
    let s2 = &mut scatter_wb.sheets[0];
    s2.set("A1", num_cell(1.0));
    s2.set("A2", num_cell(2.0));
    s2.set("A3", num_cell(3.0));
    s2.set("B1", num_cell(10.0));
    s2.set("B2", num_cell(20.0));
    s2.set("B3", num_cell(40.0));
    s2.charts.push(ChartPlacement {
        id: "c-scatter".into(),
        chart: ChartData {
            kind: "scatter".into(),
            title: "ExpGrowth".into(),
            categories: "A1:A3".into(),
            series: vec![ChartSeries { name: "Rev".into(), range: "B1:B3".into(), color: None }],
            trendline: Some("exponential".into()),
            show_r2: true,
            ..Default::default()
        },
        anchor: "D1".into(),
        width_px: 480.0,
        height_px: 300.0,
    });
    let scatter_pdf = workbook_to_pdf(&scatter_wb, 10);
    let scatter_pages = page_ops(&scatter_pdf);
    assert!(scatter_pages.len() >= 2);
    assert!(scatter_pages[1].contains("[6 4] 0 d"), "expected dashed exponential scatter trendline");
}
