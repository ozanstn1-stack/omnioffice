//! Integration tests for Writer 10.0: PDF Redline output, Revision Summary, and LaTeX Equation blocks.

use lopdf::Document;
use officecore::latex_math::latex_to_unicode;
use officecore::layout::document_to_pdf;
use officecore::model::{Block, ParaProps, RevisionMark, Run, TextDocument};
use officecore::pdfcanvas::FontSet;

fn decode_pages(bytes: &[u8]) -> String {
    let doc = Document::load_mem(bytes).expect("valid PDF");
    doc.get_pages()
        .values()
        .map(|&id| String::from_utf8_lossy(&doc.get_page_content(id)).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn redline_pdf_renders_margin_bars_and_revision_summary() {
    let mut doc = TextDocument::new_blank("Redline Spec");
    doc.show_revisions = true;
    doc.blocks = vec![Block::Paragraph {
        props: ParaProps::default(),
        runs: vec![
            Run { text: "Base ".into(), ..Default::default() },
            Run {
                text: "added".into(),
                revision: Some(RevisionMark {
                    id: "r1".into(),
                    kind: "insert".into(),
                    author: "Ada".into(),
                    date: "2026-12-22".into(),
                    original: None,
                }),
                ..Default::default()
            },
            Run {
                text: "removed".into(),
                revision: Some(RevisionMark {
                    id: "r2".into(),
                    kind: "delete".into(),
                    author: "Bob".into(),
                    date: "2026-12-22".into(),
                    original: None,
                }),
                ..Default::default()
            },
        ],
    }];

    let pdf = document_to_pdf(&doc);
    assert!(pdf.starts_with(b"%PDF-"));
    let ops = decode_pages(&pdf);
    let fonts = FontSet::new();
    let rev_hex = format!("<{}>", fonts.pick(true).encode("Revision"));
    let sum_hex = format!("<{}>", fonts.pick(true).encode("Summary"));
    assert!(ops.contains("0.7255 0.1098 0.1098 RG"), "expected redline left-margin bar stroke color");
    assert!(ops.contains(&rev_hex) && ops.contains(&sum_hex), "expected Revision Summary heading in redline PDF");
}

#[test]
fn latex_to_unicode_converts_common_math() {
    assert_eq!(latex_to_unicode(r"E = mc^2"), "E = mc²");
    assert_eq!(latex_to_unicode(r"\frac{a+b}{c}"), "(a+b)/(c)");
    assert_eq!(latex_to_unicode(r"\sqrt{x_1} + \alpha \leq \pi"), "√(x₁) + α ≤ π");
}

#[test]
fn equation_block_renders_pdf_markdown_and_json_roundtrip() {
    let mut doc = TextDocument::new_blank("Math Doc");
    doc.blocks = vec![Block::Equation { latex: r"\frac{1}{2} mv^2".into(), display: true, label: "1".into() }];

    let pdf = document_to_pdf(&doc);
    let ops = decode_pages(&pdf);
    let fonts = FontSet::new();
    let rendered = latex_to_unicode(r"\frac{1}{2} mv^2");
    let eq_hex = format!("<{}>", fonts.pick(false).encode(&rendered));
    assert!(ops.contains(&eq_hex), "expected rendered equation text in PDF");
    assert!(ops.contains("/Formula"), "expected Tagged-PDF Formula mark");

    let md = officecore::textio::document_to_markdown(&doc);
    assert!(md.contains("$$\n\\frac{1}{2} mv^2\n$$ (1)"));

    let json = serde_json::to_string(&doc).expect("serialize doc");
    let back: TextDocument = serde_json::from_str(&json).expect("deserialize doc");
    assert_eq!(back.blocks, doc.blocks);
}
