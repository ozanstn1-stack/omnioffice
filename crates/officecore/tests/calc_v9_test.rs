use officecore::model::{Cell, CellValue, CondRule, Sheet, Sparkline, Workbook};
use officecore::{layout, xlsx};

#[test]
fn xlsx_sparklines_round_trip_line_column_winloss() {
    let mut wb = Workbook::default();
    wb.sheets.clear();
    let mut sheet = Sheet::new("KPI");
    for (col, val) in [(0, 10.0), (1, -5.0), (2, 20.0), (3, 15.0)] {
        let addr = officecore::address::format(0, col);
        sheet.set(&addr, Cell { value: CellValue::Number(val), ..Default::default() });
    }
    sheet.sparklines.push(Sparkline {
        location: "E1".into(),
        range: "A1:D1".into(),
        kind: "line".into(),
        color: Some("#2563EB".into()),
        negative_color: Some("#DC2626".into()),
        show_markers: true,
    });
    sheet.sparklines.push(Sparkline {
        location: "E2".into(),
        range: "A1:D1".into(),
        kind: "column".into(),
        color: Some("#059669".into()),
        negative_color: Some("#DC2626".into()),
        show_markers: false,
    });
    sheet.sparklines.push(Sparkline {
        location: "E3".into(),
        range: "A1:D1".into(),
        kind: "winLoss".into(),
        color: None,
        negative_color: None,
        show_markers: false,
    });
    wb.sheets.push(sheet);

    let bytes = xlsx::write_xlsx_package(&wb).expect("write xlsx").bytes;
    let parsed = xlsx::read_workbook_bytes(&bytes).expect("read xlsx").workbook;
    let out = &parsed.sheets[0].sparklines;
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].location, "E1");
    assert_eq!(out[0].kind, "line");
    assert!(out[0].show_markers);
    assert_eq!(out[1].kind, "column");
    assert_eq!(out[2].kind, "winLoss");
}

#[test]
fn calc_pdf_v31_renders_icon_sets_sparklines_and_turkish_long_dates() {
    let mut wb = Workbook::default();
    let mut sheet = Sheet::new("Rapor");
    sheet.set("A1", Cell { value: CellValue::Number(10.0), ..Default::default() });
    sheet.set("A2", Cell { value: CellValue::Number(50.0), ..Default::default() });
    sheet.set("A3", Cell { value: CellValue::Number(95.0), ..Default::default() });
    let mut date_cell = Cell { value: CellValue::Number(46023.0), ..Default::default() }; // 2026-01-01
    date_cell.style.number_format = "dd mmmm yyyy".into();
    sheet.set("B1", date_cell);
    sheet.conditional.push(CondRule {
        kind: "iconSet".into(),
        range: "A1:A3".into(),
        icon_set: Some("3TrafficLights1".into()),
        ..Default::default()
    });
    sheet.sparklines.push(Sparkline {
        location: "C1".into(),
        range: "A1:A3".into(),
        kind: "column".into(),
        color: Some("#2563EB".into()),
        negative_color: Some("#DC2626".into()),
        show_markers: false,
    });
    wb.sheets.push(sheet);

    let pdf = layout::workbook_to_pdf(&wb, 10);
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 800);
}
