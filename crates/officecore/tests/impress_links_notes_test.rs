//! Integration tests for Impress hyperlinks (PPTX, ODP, PDF) and Speaker Notes handout PDF.

use lopdf::{Document, Object, ObjectId};
use officecore::layout::{deck_to_pdf, deck_to_pdf_with_notes};
use officecore::model::{Deck, Run, Slide, SlideObject, TextFrame, TextParagraph};
use officecore::odf::{read_odp, write_odp};
use officecore::pptx::{read_pptx, write_pptx};

fn sample_deck_with_links_and_notes() -> Deck {
    let mut deck = Deck::new_blank("LinksDeck");
    let mut box1 = SlideObject::new("text", 40.0, 40.0, 500.0, 120.0);
    box1.text = Some(TextFrame {
        paragraphs: vec![TextParagraph {
            text: "Docs Next".into(),
            runs: vec![
                Run { text: "Docs".into(), link: Some("https://example.org/slides".into()), ..Default::default() },
                Run { text: " ".into(), ..Default::default() },
                Run { text: "Next".into(), link: Some("#slide-2".into()), ..Default::default() },
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    deck.slides[0].objects.push(box1);
    deck.slides[0].notes = "Remember to pause and highlight the Q4 results for the audience.".into();

    let mut slide2 = Slide::default();
    let mut box2 = SlideObject::new("text", 40.0, 40.0, 300.0, 80.0);
    box2.text = Some(TextFrame {
        paragraphs: vec![TextParagraph {
            text: "Destination".into(),
            runs: vec![Run { text: "Destination".into(), ..Default::default() }],
            ..Default::default()
        }],
        ..Default::default()
    });
    slide2.objects.push(box2);
    deck.slides.push(slide2);
    deck
}

fn resolve_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a lopdf::Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

fn collect_links(doc: &Document, page_id: ObjectId) -> (Vec<String>, Vec<ObjectId>) {
    let mut uris = Vec::new();
    let mut dests = Vec::new();
    let Some(annots) =
        doc.get_dictionary(page_id).ok().and_then(|d| d.get(b"Annots").ok()).and_then(|o| o.as_array().ok())
    else {
        return (uris, dests);
    };
    for annot in annots {
        if let Some(dict) = resolve_dict(doc, annot) {
            if let Some(action) = dict.get(b"A").ok().and_then(|o| resolve_dict(doc, o)) {
                if let Ok(Object::String(bytes, _)) = action.get(b"URI") {
                    uris.push(String::from_utf8_lossy(bytes).into_owned());
                }
            }
            if let Ok(dest) = dict.get(b"Dest").and_then(Object::as_array) {
                if let Some(target) = dest.first().and_then(|o| o.as_reference().ok()) {
                    dests.push(target);
                }
            }
        }
    }
    (uris, dests)
}

#[test]
fn pptx_round_trips_external_and_internal_slide_hyperlinks() {
    let deck = sample_deck_with_links_and_notes();
    let bytes = write_pptx(&deck).expect("write pptx");
    let read = read_pptx(&bytes).expect("read pptx");
    let runs = &read.deck.slides[0].objects[0].text.as_ref().expect("text frame").paragraphs[0].runs;
    assert!(runs.iter().any(|r| r.link.as_deref() == Some("https://example.org/slides")), "runs: {runs:?}");
    assert!(runs.iter().any(|r| r.link.as_deref() == Some("#slide-2")), "runs: {runs:?}");
}

#[test]
fn odp_round_trips_slide_hyperlinks() {
    let deck = sample_deck_with_links_and_notes();
    let bytes = write_odp(&deck).expect("write odp");
    let read = read_odp(&bytes).expect("read odp");
    let runs = &read.deck.slides[0].objects[0].text.as_ref().expect("text frame").paragraphs[0].runs;
    assert!(runs.iter().any(|r| r.link.as_deref() == Some("https://example.org/slides")), "runs: {runs:?}");
    assert!(runs.iter().any(|r| r.link.as_deref() == Some("#slide-2")), "runs: {runs:?}");
}

#[test]
fn deck_pdf_emits_clickable_external_and_slide_jump_links() {
    let deck = sample_deck_with_links_and_notes();
    let pdf = deck_to_pdf(&deck);
    let doc = Document::load_mem(&pdf).expect("valid deck PDF");
    let pages = doc.get_pages();
    assert_eq!(pages.len(), 2);
    let (uris, dests) = collect_links(&doc, pages[&1]);
    assert!(uris.iter().any(|u| u == "https://example.org/slides"), "uris: {uris:?}");
    assert!(dests.contains(&pages[&2]), "expected #slide-2 link to target page 2, got {dests:?}");
}

#[test]
fn deck_pdf_with_notes_renders_handout_pages_with_speaker_notes() {
    let deck = sample_deck_with_links_and_notes();
    let pdf = deck_to_pdf_with_notes(&deck, true);
    let doc = Document::load_mem(&pdf).expect("valid handout PDF");
    let pages = doc.get_pages();
    assert_eq!(pages.len(), 2);
    let p1 = doc.extract_text(&[1]).unwrap_or_default();
    let p2 = doc.extract_text(&[2]).unwrap_or_default();
    assert!(p1.contains("Speaker Notes"), "missing speaker notes header: {p1}");
    assert!(p1.contains("Q4 results"), "missing speaker notes body: {p1}");
    assert!(p2.contains("(No speaker notes)"), "missing empty notes placeholder: {p2}");
    // Links survive coordinate scaling onto handout page too.
    let (uris, dests) = collect_links(&doc, pages[&1]);
    assert!(uris.iter().any(|u| u == "https://example.org/slides"), "handout uris: {uris:?}");
    assert!(dests.contains(&pages[&2]), "handout dests: {dests:?}");
}
