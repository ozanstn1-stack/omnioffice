use base64::Engine;
use officecore::model::{Block, Comment, CommentReply, Deck, ImageData, ParaProps, Run, Slide, TextDocument};
use officecore::{docx, layout};

fn tiny_png_base64() -> String {
    // 1x1 solid blue PNG
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00,
        0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18,
        0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    base64::engine::general_purpose::STANDARD.encode(png)
}

#[test]
fn writer_pdf_square_wrap_flows_text_beside_floated_image() {
    let mut doc = TextDocument::default();
    let img = ImageData {
        data_base64: tiny_png_base64(),
        mime: "image/png".into(),
        name: "fig".into(),
        alt: "Figure".into(),
        crop: None,
    };
    doc.blocks.push(Block::Image {
        image: img,
        width_pt: 120.0,
        height_pt: 120.0,
        align: "left".into(),
        wrap: "square".into(),
        caption: String::new(),
    });
    doc.blocks.push(Block::Paragraph {
        props: ParaProps::default(),
        runs: vec![Run {
            text: "Bu metin sola yaslı kare sarmalı görselin sağ tarafında daraltılmış satır genişliği ile akar."
                .into(),
            ..Default::default()
        }],
    });
    let pdf = layout::document_to_pdf(&doc);
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 800);
}

#[test]
fn docx_native_threaded_comments_round_trip_with_extended_part() {
    let mut doc = TextDocument::default();
    doc.comments.push(Comment {
        id: "c1".into(),
        author: "Alice".into(),
        text: "Please clarify payment schedule.".into(),
        created: "2026-12-20T10:00:00Z".into(),
        resolved: true,
        modified: "2026-12-20T10:05:00Z".into(),
        replies: vec![
            CommentReply { author: "Bob".into(), text: "Net 30 days.".into(), created: "2026-12-20T10:02:00Z".into() },
            CommentReply {
                author: "Alice".into(),
                text: "Confirmed, thanks!".into(),
                created: "2026-12-20T10:04:00Z".into(),
            },
        ],
    });
    doc.blocks.push(Block::Paragraph {
        props: ParaProps::default(),
        runs: vec![Run { text: "Payment clause".into(), comment: Some("c1".into()), ..Default::default() }],
    });

    let bytes = docx::write_docx(&doc).expect("write docx");
    let zip = officecore::zip::ZipReader::open(bytes.clone()).expect("open docx zip");
    assert!(zip.contains("word/commentsExtended.xml"), "commentsExtended.xml must exist");

    let parsed = docx::read_docx(&bytes).expect("read docx").document;
    assert_eq!(parsed.comments.len(), 1);
    assert!(parsed.comments[0].resolved);
    assert_eq!(parsed.comments[0].replies.len(), 2);
    assert_eq!(parsed.comments[0].replies[0].author, "Bob");
    assert_eq!(parsed.comments[0].replies[1].text, "Confirmed, thanks!");
}

#[test]
fn impress_handout_pdf_produces_expected_page_counts_for_2_4_6_up() {
    let mut deck = Deck::default();
    deck.slides.clear();
    for i in 1..=7 {
        deck.slides.push(Slide { notes: format!("Note for slide {i}"), ..Default::default() });
    }
    let pdf2 = layout::deck_to_handout_pdf(&deck, 2);
    let pdf4 = layout::deck_to_handout_pdf(&deck, 4);
    let pdf6 = layout::deck_to_handout_pdf(&deck, 6);
    for (pdf, expected_pages) in [(pdf2, 4), (pdf4, 2), (pdf6, 2)] {
        assert!(pdf.starts_with(b"%PDF-"));
        let doc = lopdf::Document::load_mem(&pdf).expect("parse handout pdf");
        assert_eq!(doc.get_pages().len(), expected_pages);
    }
}
