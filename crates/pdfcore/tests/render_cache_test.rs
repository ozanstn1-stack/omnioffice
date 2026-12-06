mod common;

use common::{build_text_doc, write_doc, TestDir};
use pdfcore::render::{document_has_text, extract_page_text, page_geometries, render_page, RenderOptions};

#[test]
fn unified_document_cache_invalidates_when_file_is_overwritten() {
    if !pdfcore::render::is_available() {
        eprintln!("skipping: pdfium not available");
        return;
    }

    let dir = TestDir::new();
    let path = dir.path("cached.pdf");
    write_doc(&mut build_text_doc(1, "Alpha", "First version"), &path);

    let first_geoms = page_geometries(&path, None).expect("geometries for 1-page pdf");
    assert_eq!(first_geoms.len(), 1);

    let first_render =
        render_page(&path, None, 1, &RenderOptions { dpi: 72.0, max_width: Some(400), max_height: None })
            .expect("render page 1");
    assert!(first_render.width > 0 && first_render.height > 0);

    let text = extract_page_text(&path, None, 1).expect("extract page 1 text");
    assert!(text.contains("Alpha"), "expected Alpha in extracted text: {text}");
    assert!(document_has_text(&path, None, 2).expect("check text layer"));

    // Overwrite the exact same path with a 2-page document (different length & mtime).
    write_doc(&mut build_text_doc(2, "Beta", "Second version"), &path);

    let updated_geoms = page_geometries(&path, None).expect("geometries after overwrite");
    assert_eq!(updated_geoms.len(), 2, "stale FileStamp must invalidate cached handle");
    let page_two_text = extract_page_text(&path, None, 2).expect("extract page 2 text");
    assert!(page_two_text.contains("Beta"), "expected Beta on page 2: {page_two_text}");
}
