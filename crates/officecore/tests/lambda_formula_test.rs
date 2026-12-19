use officecore::formula::{from_odf, from_xlsx, to_odf, to_xlsx};
use officecore::model::{Cell, CellValue, Workbook};
use officecore::{odf, xlsx};

#[test]
fn lambda_family_round_trips_through_xlsx_and_ods_with_xlpm_prefixes() {
    let cases = [
        ("=LAMBDA(x,y,x+y)(3,4)", "_xlfn.LAMBDA(_xlpm.x,_xlpm.y,_xlpm.x+_xlpm.y)(3,4)"),
        ("=MAP(A1:A3,LAMBDA(x,x*2))", "_xlfn.MAP(A1:A3,_xlfn.LAMBDA(_xlpm.x,_xlpm.x*2))"),
        (
            "=LET(f,LAMBDA(n,IF(ISOMITTED(n),1,n)),f(5))",
            "_xlfn.LET(_xlpm.f,_xlfn.LAMBDA(_xlpm.n,IF(_xlfn.ISOMITTED(_xlpm.n),1,_xlpm.n)),_xlpm.f(5))",
        ),
        ("=REDUCE(0,A1:A4,LAMBDA(a,b,a+b))", "_xlfn.REDUCE(0,A1:A4,_xlfn.LAMBDA(_xlpm.a,_xlpm.b,_xlpm.a+_xlpm.b))"),
        ("=SCAN(0,A1:A4,LAMBDA(a,b,a+b))", "_xlfn.SCAN(0,A1:A4,_xlfn.LAMBDA(_xlpm.a,_xlpm.b,_xlpm.a+_xlpm.b))"),
        ("=BYROW(A1:B2,LAMBDA(r,SUM(r)))", "_xlfn.BYROW(A1:B2,_xlfn.LAMBDA(_xlpm.r,SUM(_xlpm.r)))"),
        ("=BYCOL(A1:B2,LAMBDA(c,SUM(c)))", "_xlfn.BYCOL(A1:B2,_xlfn.LAMBDA(_xlpm.c,SUM(_xlpm.c)))"),
        ("=MAKEARRAY(2,3,LAMBDA(r,c,r*c))", "_xlfn.MAKEARRAY(2,3,_xlfn.LAMBDA(_xlpm.r,_xlpm.c,_xlpm.r*_xlpm.c))"),
    ];

    for (plain, expected_xlsx) in cases {
        let encoded = to_xlsx(plain);
        assert_eq!(encoded, expected_xlsx, "{plain}");
        assert_eq!(from_xlsx(&encoded), plain, "xlsx round-trip {plain}");

        let encoded_odf = to_odf(plain);
        assert!(encoded_odf.contains("COM.MICROSOFT."), "{plain} -> {encoded_odf}");
        assert_eq!(from_odf(&encoded_odf), plain, "odf round-trip {plain}");
    }

    let mut wb = Workbook::new_blank("LambdaTest");
    wb.sheets[0].set(
        "A1",
        Cell {
            value: CellValue::Number(10.0),
            formula: Some("=MAP(B1:B2,LAMBDA(v,v+1))".into()),
            ..Default::default()
        },
    );
    let xlsx_bytes = xlsx::write_xlsx(&wb).expect("write xlsx");
    let read_xlsx = xlsx::read_workbook_bytes(&xlsx_bytes).expect("read xlsx");
    assert_eq!(
        read_xlsx.workbook.sheets[0].get("A1").and_then(|c| c.formula.as_deref()),
        Some("=MAP(B1:B2,LAMBDA(v,v+1))")
    );
    let ods_bytes = odf::write_ods(&wb).expect("write ods");
    let read_ods = odf::read_ods(&ods_bytes).expect("read ods");
    assert_eq!(
        read_ods.workbook.sheets[0].get("A1").and_then(|c| c.formula.as_deref()),
        Some("=MAP(B1:B2,LAMBDA(v,v+1))")
    );
}
