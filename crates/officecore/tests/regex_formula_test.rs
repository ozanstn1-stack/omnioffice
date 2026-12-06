//! XLSX and ODS round-trip tests for Excel 365 regex formula functions.

use officecore::formula::{from_odf, from_xlsx, to_odf, to_xlsx};
use officecore::model::{Cell, CellValue, Workbook};
use officecore::zip::ZipReader;
use officecore::{odf, xlsx};

#[test]
fn regex_functions_translate_between_xlsx_odf_and_editor() {
    for name in ["REGEXTEST", "REGEXEXTRACT", "REGEXREPLACE"] {
        let editor = format!("={name}(A1,\"[0-9]+\")");
        let xl = to_xlsx(&editor);
        assert_eq!(xl, format!("_xlfn.{name}(A1,\"[0-9]+\")"));
        assert_eq!(from_xlsx(&xl), editor);

        let od = to_odf(&editor);
        assert_eq!(od, format!("of:=COM.MICROSOFT.{name}([.A1];\"[0-9]+\")"));
        assert_eq!(from_odf(&od), editor);
    }
}

#[test]
fn regex_functions_round_trip_through_xlsx_and_ods_workbooks() {
    let mut wb = Workbook::new_blank("Regex");
    let sheet = &mut wb.sheets[0];
    sheet.set("A1", Cell { value: CellValue::Text("Order #42-ABC".into()), ..Default::default() });
    let cases = [
        ("=REGEXTEST(A1,\"#[0-9]+\")", CellValue::Bool(true)),
        ("=REGEXEXTRACT(A1,\"([0-9]+)-([a-z]+)\",2,1)", CellValue::Text("42".into())),
        ("=REGEXREPLACE(A1,\"[0-9]+\",\"99\",1)", CellValue::Text("Order #99-ABC".into())),
    ];
    for (i, (formula, cached)) in cases.iter().enumerate() {
        sheet.set(
            &format!("B{}", i + 1),
            Cell { value: cached.clone(), formula: Some((*formula).into()), ..Default::default() },
        );
    }

    let xlsx_bytes = xlsx::write_xlsx(&wb).unwrap();
    let sheet_xml = ZipReader::open(xlsx_bytes.clone()).unwrap().read_text("xl/worksheets/sheet1.xml").unwrap();
    assert!(sheet_xml.contains("<f>_xlfn.REGEXTEST("));
    assert!(sheet_xml.contains("<f>_xlfn.REGEXEXTRACT("));
    assert!(sheet_xml.contains("<f>_xlfn.REGEXREPLACE("));
    let xlsx_back = xlsx::read_workbook_bytes(&xlsx_bytes).unwrap().workbook;
    for (i, (formula, _)) in cases.iter().enumerate() {
        assert_eq!(xlsx_back.sheets[0].get(&format!("B{}", i + 1)).unwrap().formula.as_deref(), Some(*formula));
    }

    let ods_bytes = odf::write_ods(&wb).unwrap();
    let content_xml = ZipReader::open(ods_bytes.clone()).unwrap().read_text("content.xml").unwrap();
    assert!(content_xml.contains("COM.MICROSOFT.REGEXTEST"));
    assert!(content_xml.contains("COM.MICROSOFT.REGEXEXTRACT"));
    assert!(content_xml.contains("COM.MICROSOFT.REGEXREPLACE"));
    let ods_back = odf::read_ods(&ods_bytes).unwrap().workbook;
    for (i, (formula, _)) in cases.iter().enumerate() {
        assert_eq!(ods_back.sheets[0].get(&format!("B{}", i + 1)).unwrap().formula.as_deref(), Some(*formula));
    }
}
