use officecore::compat::{format_capabilities, SupportLevel};
use officecore::model::{Block, PageSetup, SectionProps, TextDocument};
use officecore::odf::{read_odt, write_odt};

fn block_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph { runs, .. } => Some(runs.iter().map(|r| r.text.as_str()).collect::<String>()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn odt_multi_section_round_trips_page_setup_columns_and_headers() {
    let mut doc = TextDocument::new_blank("Multi-section");
    doc.page = PageSetup {
        width_pt: 595.3,
        height_pt: 841.9,
        orientation: "portrait".into(),
        margin_top_pt: 56.0,
        margin_bottom_pt: 56.0,
        margin_left_pt: 48.0,
        margin_right_pt: 48.0,
        columns: 1,
        ..PageSetup::default()
    };
    doc.header = vec![Block::paragraph("Default Header")];
    doc.footer = vec![Block::paragraph("Default Footer")];

    let sec2 = SectionProps {
        page: PageSetup {
            width_pt: 841.9,
            height_pt: 595.3,
            orientation: "landscape".into(),
            margin_top_pt: 36.0,
            margin_bottom_pt: 40.0,
            margin_left_pt: 42.0,
            margin_right_pt: 44.0,
            columns: 2,
            column_spacing_pt: 18.0,
            ..PageSetup::default()
        },
        header: vec![Block::paragraph("Landscape Header")],
        footer: vec![Block::paragraph("Landscape Footer")],
        columns: 2,
        ..SectionProps::default()
    };

    doc.blocks = vec![
        Block::paragraph("Section one paragraph"),
        Block::SectionBreak { section: sec2 },
        Block::paragraph("Section two paragraph"),
    ];

    let bytes = write_odt(&doc).expect("write_odt should succeed");
    let parsed = read_odt(&bytes).expect("read_odt should succeed").document;

    assert_eq!(parsed.page.orientation, "portrait");
    assert!((parsed.page.width_pt - 595.3).abs() < 0.5);
    assert!((parsed.page.height_pt - 841.9).abs() < 0.5);
    assert!((parsed.page.margin_top_pt - 56.0).abs() < 0.5);
    assert_eq!(block_text(&parsed.header), "Default Header");
    assert_eq!(block_text(&parsed.footer), "Default Footer");

    assert_eq!(parsed.blocks.len(), 3, "expected [Para, SectionBreak, Para], got {:?}", parsed.blocks.len());
    assert_eq!(block_text(&parsed.blocks[..1]), "Section one paragraph");
    match &parsed.blocks[1] {
        Block::SectionBreak { section } => {
            assert_eq!(section.page.orientation, "landscape");
            assert!((section.page.width_pt - 841.9).abs() < 0.5);
            assert!((section.page.height_pt - 595.3).abs() < 0.5);
            assert!((section.page.margin_top_pt - 36.0).abs() < 0.5);
            assert!((section.page.margin_bottom_pt - 40.0).abs() < 0.5);
            assert!((section.page.margin_left_pt - 42.0).abs() < 0.5);
            assert!((section.page.margin_right_pt - 44.0).abs() < 0.5);
            assert_eq!(section.columns, 2);
            assert_eq!(section.page.columns, 2);
            assert!((section.page.column_spacing_pt - 18.0).abs() < 0.5);
            assert_eq!(block_text(&section.header), "Landscape Header");
            assert_eq!(block_text(&section.footer), "Landscape Footer");
        }
        other => panic!("expected SectionBreak at index 1, got {other:?}"),
    }
    assert_eq!(block_text(&parsed.blocks[2..]), "Section two paragraph");
}

#[test]
fn odt_capabilities_report_sections_as_full() {
    let caps = format_capabilities("odt");
    let sections = caps.features.iter().find(|f| f.feature == "sections").expect("sections capability present");
    assert_eq!(sections.level, SupportLevel::Full);
}
