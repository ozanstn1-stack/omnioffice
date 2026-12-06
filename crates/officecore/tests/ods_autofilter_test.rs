//! Integration tests for Calc ODS AutoFilter (<table:database-ranges>,
//! table:visibility="filter") and horizontal + vertical cell merges.

use officecore::model::{Cell, CellValue, FilterState, MergeRange, Workbook};
use officecore::odf;
use officecore::zip::{ZipReader, ZipWriter};

fn text_cell(text: &str) -> Cell {
    Cell { value: CellValue::Text(text.into()), ..Default::default() }
}

#[test]
fn ods_autofilter_and_vertical_merges_round_trip_cleanly() {
    let mut wb = Workbook::new_blank("Filtered");
    {
        let sheet = &mut wb.sheets[0];
        sheet.merges.push(MergeRange { start: "A1".into(), end: "B3".into() });
        sheet.set("A1", text_cell("Merged Banner"));
        sheet.set("C1", text_cell("Status"));
        sheet.set("C2", text_cell("Open"));
        sheet.set("C3", text_cell("Closed"));
        sheet.set("C4", text_cell("Open"));
        sheet.row_heights.insert(2, 0.0);
        sheet.filter = Some(FilterState { range: "A1:C4".into(), column: 2, values: vec!["Open".into()] });
    }

    let bytes = odf::write_ods(&wb).expect("write_ods");
    let content_xml =
        ZipReader::open(bytes.clone()).expect("open ods zip").read_text("content.xml").expect("content.xml");
    assert!(content_xml.contains("<table:database-ranges>"), "{content_xml}");
    assert!(content_xml.contains("<table:database-range "), "{content_xml}");
    assert!(content_xml.contains("table:filter-condition"), "{content_xml}");
    assert!(content_xml.contains("table:visibility=\"filter\""), "{content_xml}");
    assert!(content_xml.contains("table:number-columns-spanned=\"2\""), "{content_xml}");
    assert!(content_xml.contains("table:number-rows-spanned=\"3\""), "{content_xml}");
    assert!(content_xml.contains("<table:covered-table-cell/>"), "{content_xml}");

    let round = odf::read_ods(&bytes).expect("read_ods");
    let sheet = &round.workbook.sheets[0];
    assert_eq!(sheet.merges, vec![MergeRange { start: "A1".into(), end: "B3".into() }]);
    assert_eq!(sheet.get("A1").map(|c| &c.value), Some(&CellValue::Text("Merged Banner".into())));
    assert_eq!(sheet.get("C2").map(|c| &c.value), Some(&CellValue::Text("Open".into())));
    assert_eq!(sheet.get("C3").map(|c| &c.value), Some(&CellValue::Text("Closed".into())));
    assert_eq!(sheet.get("C4").map(|c| &c.value), Some(&CellValue::Text("Open".into())));
    assert_eq!(sheet.row_heights.get(&2).copied(), Some(0.0));
    assert_eq!(sheet.filter, Some(FilterState { range: "A1:C4".into(), column: 2, values: vec!["Open".into()] }));
}

#[test]
fn ods_reads_libreoffice_style_database_range_with_dollar_refs() {
    let content = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
        "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" ",
        "xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" ",
        "xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" office:version=\"1.2\">",
        "<office:body><office:spreadsheet>",
        "<table:table table:name=\"Sheet1\">",
        "<table:table-column table:number-columns-repeated=\"3\"/>",
        "<table:table-row><table:table-cell office:value-type=\"string\"><text:p>ID</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>State</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>Owner</text:p></table:table-cell></table:table-row>",
        "<table:table-row><table:table-cell office:value-type=\"string\"><text:p>1</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>Keep</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>Ada</text:p></table:table-cell></table:table-row>",
        "<table:table-row table:visibility=\"filter\"><table:table-cell office:value-type=\"string\"><text:p>2</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>Drop</text:p></table:table-cell>",
        "<table:table-cell office:value-type=\"string\"><text:p>Lin</text:p></table:table-cell></table:table-row>",
        "</table:table>",
        "<table:database-ranges>",
        "<table:database-range table:name=\"__Anonymous_Sheet_DB__0\" table:target-range-address=\"$Sheet1.$A$1:$C$5\" table:display-filter-buttons=\"true\">",
        "<table:filter><table:filter-and>",
        "<table:filter-condition table:field-number=\"1\" table:value=\"Keep\" table:operator=\"=\"/>",
        "</table:filter-and></table:filter>",
        "</table:database-range>",
        "</table:database-ranges>",
        "</office:spreadsheet></office:body></office:document-content>",
    );
    let mut zip = ZipWriter::new();
    zip.add_text("mimetype", "application/vnd.oasis.opendocument.spreadsheet");
    zip.add_text("content.xml", content);
    let bytes = zip.finish();

    let read = odf::read_ods(&bytes).expect("read LibreOffice ODS");
    let sheet = &read.workbook.sheets[0];
    assert_eq!(sheet.row_heights.get(&2).copied(), Some(0.0), "filtered row must have zero height");
    assert_eq!(sheet.filter, Some(FilterState { range: "A1:C5".into(), column: 1, values: vec!["Keep".into()] }));
    assert_eq!(sheet.get("B2").map(|c| &c.value), Some(&CellValue::Text("Keep".into())));
    assert_eq!(sheet.get("B3").map(|c| &c.value), Some(&CellValue::Text("Drop".into())));
}
