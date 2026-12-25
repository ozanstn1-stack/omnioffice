use officecore::citations::{bibliography_blocks, format_bibliography_entry, format_in_text};
use officecore::docx::{read_docx, write_docx};
use officecore::math_xml::{latex_to_mathml, latex_to_omml, mathml_to_latex, omml_to_latex};
use officecore::model::{Block, CitationEntry, TextDocument};
use officecore::odf::{read_odt, write_odt};
use officecore::xml::parse_xml;
use officecore::zip::ZipReader;

#[test]
fn omml_and_mathml_direct_roundtrip() {
    let cases = [r"\frac{a+b}{c}", r"\sqrt{x^{2}+y^{2}}", r"\alpha+\beta=\pi"];
    for expr in cases {
        let omml = latex_to_omml(expr);
        assert!(omml.contains("<m:oMathPara>"), "missing oMathPara for {expr}: {omml}");
        let omml_node = parse_xml(&omml).expect("parse omml");
        let back_omml = omml_to_latex(&omml_node);
        assert!(!back_omml.is_empty());

        let mml = latex_to_mathml(expr);
        assert!(mml.contains("<math:math"), "missing math:math for {expr}: {mml}");
        let mml_node = parse_xml(&mml).expect("parse mathml");
        let back_mml = mathml_to_latex(&mml_node);
        assert!(!back_mml.is_empty());
    }
    let frac_omml = latex_to_omml(r"\frac{1}{2}");
    assert!(frac_omml.contains("<m:f>"));
    assert_eq!(omml_to_latex(&parse_xml(&frac_omml).expect("omml")), r"\frac{1}{2}");

    let sqrt_omml = latex_to_omml(r"\sqrt{x}");
    assert!(sqrt_omml.contains("<m:rad>"));
    assert_eq!(omml_to_latex(&parse_xml(&sqrt_omml).expect("omml")), r"\sqrt{x}");

    let frac_mml = latex_to_mathml(r"\frac{1}{2}");
    assert!(frac_mml.contains("<math:mfrac>"));
    assert_eq!(mathml_to_latex(&parse_xml(&frac_mml).expect("mml")), r"\frac{1}{2}");
}

#[test]
fn docx_equation_omml_roundtrip() {
    let doc = TextDocument {
        blocks: vec![
            Block::paragraph("Intro paragraph"),
            Block::Equation { latex: r"\frac{x^{2}+1}{\sqrt{y}}".into(), display: true, label: "1".into() },
        ],
        ..Default::default()
    };
    let bytes = write_docx(&doc).expect("write docx");
    let zip = ZipReader::open(bytes.clone()).expect("open docx");
    let xml = zip.read_text("word/document.xml").expect("document.xml");
    assert!(xml.contains("xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\""));
    assert!(xml.contains("<m:oMathPara>"));
    assert!(xml.contains("<m:f>"));
    assert!(xml.contains("<m:rad>"));

    let read = read_docx(&bytes).expect("read docx");
    let eq = read.document.blocks.iter().find_map(|b| match b {
        Block::Equation { latex, label, .. } => Some((latex.clone(), label.clone())),
        _ => None,
    });
    let (latex, label) = eq.expect("equation block round-tripped");
    assert!(latex.contains(r"\frac"));
    assert!(latex.contains(r"\sqrt"));
    assert_eq!(label, "1");
}

#[test]
fn odt_equation_mathml_roundtrip() {
    let doc = TextDocument {
        blocks: vec![
            Block::paragraph("ODT intro"),
            Block::Equation { latex: r"\frac{a}{b}+\sqrt{c}".into(), display: true, label: "2".into() },
        ],
        ..Default::default()
    };
    let bytes = write_odt(&doc).expect("write odt");
    let zip = ZipReader::open(bytes.clone()).expect("open odt");
    let xml = zip.read_text("content.xml").expect("content.xml");
    assert!(xml.contains("xmlns:math=\"http://www.w3.org/1998/Math/MathML\""));
    assert!(xml.contains("<math:math"));
    assert!(xml.contains("<math:mfrac>"));

    let read = read_odt(&bytes).expect("read odt");
    let eq = read.document.blocks.iter().find_map(|b| match b {
        Block::Equation { latex, label, .. } => Some((latex.clone(), label.clone())),
        _ => None,
    });
    let (latex, label) = eq.expect("odt equation round-tripped");
    assert!(latex.contains(r"\frac"));
    assert!(latex.contains(r"\sqrt"));
    assert_eq!(label, "2");
}

#[test]
fn citations_and_bibliography_formats() {
    let entry = CitationEntry {
        id: "c1".into(),
        key: "ada1843".into(),
        kind: "article".into(),
        authors: "Lovelace, Ada".into(),
        title: "Sketch of the Analytical Engine".into(),
        year: "1843".into(),
        venue: "Scientific Memoirs".into(),
        url: String::new(),
    };
    assert_eq!(format_in_text(&entry, 1, "apa"), "(Lovelace, 1843)");
    assert_eq!(format_in_text(&entry, 1, "ieee"), "[1]");
    assert_eq!(format_in_text(&entry, 1, "mla"), "(Lovelace)");
    assert!(format_bibliography_entry(&entry, 1, "apa").contains("(1843)."));
    assert!(format_bibliography_entry(&entry, 1, "ieee").starts_with("[1]"));
    assert!(format_bibliography_entry(&entry, 1, "mla").contains("\"Sketch of the Analytical Engine.\""));

    let blocks = bibliography_blocks(&[entry], "apa", "References");
    assert_eq!(blocks.len(), 2);
}
