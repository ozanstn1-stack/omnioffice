//! Saddle-stitch booklet (LTR/RTL) and tiled poster imposition with cut marks.

use crate::docutil::{
    load_document, materialize_all_pages, own_page_resources, page_mediabox, page_rotation, resolve_output_path,
    save_document, Matrix, OverwritePolicy,
};
use crate::error::{PdfError, PdfResult};
use crate::nup::{nup_pdf_bytes, NupOptions};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const A4_PORTRAIT: (f64, f64) = (595.28, 841.89);
const LETTER_PORTRAIT: (f64, f64) = (612.0, 792.0);

/// Options for saddle-stitch booklet imposition (2 pages per landscape side).
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BookletOptions {
    /// Target sheet size: `source`, `a4`, or `letter`.
    pub page_size: String,
    /// Right-to-left binding order (Arabic/Hebrew/manga booklets).
    pub rtl: bool,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub margin_pt: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub gutter_pt: f64,
    pub border: bool,
}

impl Default for BookletOptions {
    fn default() -> Self {
        Self { page_size: "a4".into(), rtl: false, margin_pt: 18.0, gutter_pt: 12.0, border: false }
    }
}

/// Options for splitting each PDF page into a tiled multi-page poster.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PosterOptions {
    /// Horizontal tile count, clamped to `1..=6`.
    pub cols: u32,
    /// Vertical tile count, clamped to `1..=6`.
    pub rows: u32,
    /// Shared overlap margin between adjacent tiles in points (`0..=72`).
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub overlap_pt: f64,
    /// Draw crisp 12 pt corner cut/registration ticks on each tile.
    pub cut_marks: bool,
    /// Target tile sheet size: `a4`, `letter`, or `source`.
    pub page_size: String,
}

impl Default for PosterOptions {
    fn default() -> Self {
        Self { cols: 2, rows: 2, overlap_pt: 18.0, cut_marks: true, page_size: "a4".into() }
    }
}

/// Computes the 0-based saddle-stitch page order padded to a multiple of 4.
/// When `rtl` is true, each spread's left and right pages are swapped.
pub fn booklet_page_order(page_count: usize, rtl: bool) -> Vec<Option<usize>> {
    if page_count == 0 {
        return Vec::new();
    }
    let total = page_count.div_ceil(4) * 4;
    let mut padded: Vec<Option<usize>> = (0..page_count).map(Some).collect();
    padded.resize(total, None);
    let mut out = Vec::with_capacity(total);
    let mut sheet = 0usize;
    while sheet * 4 < total {
        let mut front = (padded[total - 2 * sheet - 1], padded[2 * sheet]);
        let mut back = (padded[2 * sheet + 1], padded[total - 2 * sheet - 2]);
        if rtl {
            front = (front.1, front.0);
            back = (back.1, back.0);
        }
        out.extend([front.0, front.1, back.0, back.1]);
        sheet += 1;
    }
    out
}

fn page_to_form(doc: &mut Document, page_id: ObjectId) -> PdfResult<(ObjectId, f64, f64, f64, f64, i32)> {
    let media = page_mediabox(doc, page_id)?;
    let page_w = (media[2] - media[0]).abs().max(1.0);
    let page_h = (media[3] - media[1]).abs().max(1.0);
    let rotation = page_rotation(doc, page_id)?;
    let (display_w, display_h) = if rotation == 90 || rotation == 270 { (page_h, page_w) } else { (page_w, page_h) };
    let content = doc.get_page_content(page_id);
    let resources_id = own_page_resources(doc, page_id)?;
    let mut dict = Dictionary::new();
    dict.set("Type", "XObject");
    dict.set("Subtype", "Form");
    dict.set("FormType", 1i64);
    dict.set(
        "BBox",
        vec![
            Object::Real(media[0] as f32),
            Object::Real(media[1] as f32),
            Object::Real(media[2] as f32),
            Object::Real(media[3] as f32),
        ],
    );
    dict.set("Resources", Object::Reference(resources_id));
    let form_id = doc.add_object(Object::Stream(Stream::new(dict, content)));
    Ok((form_id, page_w, page_h, display_w, display_h, rotation))
}

fn replace_pages(doc: &mut Document, new_kids: Vec<ObjectId>) -> PdfResult<()> {
    let pages_id = doc.add_object(Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => new_kids.iter().copied().map(Object::Reference).collect::<Vec<_>>(),
        "Count" => new_kids.len() as i64,
    }));
    for kid in new_kids {
        if let Ok(dict) = doc.get_dictionary_mut(kid) {
            dict.set("Parent", Object::Reference(pages_id));
        }
    }
    let catalog_id =
        doc.catalog().map_err(|_| PdfError::InvalidPdf("document has no catalog".into())).and_then(|_| {
            doc.trailer
                .get(b"Root")
                .ok()
                .and_then(|o| o.as_reference().ok())
                .ok_or_else(|| PdfError::InvalidPdf("missing catalog reference".into()))
        })?;
    doc.get_dictionary_mut(catalog_id)?.set("Pages", Object::Reference(pages_id));
    Ok(())
}

/// Builds a saddle-stitch booklet PDF in memory (LTR or RTL) reusing `nup::nup_pdf_bytes`.
pub fn make_booklet_bytes(input: &[u8], options: &BookletOptions) -> PdfResult<Vec<u8>> {
    let mut doc = Document::load_mem(input).map_err(|e| PdfError::InvalidPdf(format!("failed to load PDF: {e}")))?;
    materialize_all_pages(&mut doc)?;
    let pages: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().collect();
    if pages.is_empty() {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }
    let first_box = page_mediabox(&doc, pages[0].1)?;
    let order = booklet_page_order(pages.len(), options.rtl);
    let mut reordered_kids = Vec::with_capacity(order.len());
    for slot in order {
        match slot {
            Some(idx) => {
                // Clone page dict so a page referenced once keeps its own indirect slot.
                let source_id = pages[idx].1;
                reordered_kids.push(source_id);
            }
            None => {
                let blank_content = doc.add_object(Stream::new(Dictionary::new(), Vec::new()));
                let blank_page = doc.add_object(dictionary! {
                    "Type" => "Page",
                    "MediaBox" => vec![
                        Object::Real(first_box[0] as f32),
                        Object::Real(first_box[1] as f32),
                        Object::Real(first_box[2] as f32),
                        Object::Real(first_box[3] as f32),
                    ],
                    "Contents" => blank_content,
                });
                reordered_kids.push(blank_page);
            }
        }
    }
    replace_pages(&mut doc, reordered_kids)?;
    let mut ordered_bytes = Vec::new();
    doc.save_to(&mut ordered_bytes).map_err(|e| PdfError::ProcessingFailed(format!("failed to write booklet: {e}")))?;
    let page_size = options.page_size.trim().to_ascii_lowercase();
    let normalized_size = match page_size.as_str() {
        "source" | "a4" | "letter" => page_size,
        _ => "a4".to_string(),
    };
    let nup_options = NupOptions {
        per_sheet: 2,
        booklet: false,
        orientation: "landscape".into(),
        page_size: normalized_size,
        margin_pt: options.margin_pt,
        gutter_pt: options.gutter_pt,
        border: options.border,
        pages: Vec::new(),
    };
    nup_pdf_bytes(&ordered_bytes, &nup_options)
}

/// File-based wrapper for [`make_booklet_bytes`].
pub fn make_booklet(
    input: &Path,
    output: &Path,
    options: &BookletOptions,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    let mut doc = load_document(input, password)?;
    let mut decrypted = Vec::new();
    doc.save_to(&mut decrypted).map_err(|e| PdfError::ProcessingFailed(format!("failed to read PDF: {e}")))?;
    let booklet_bytes = make_booklet_bytes(&decrypted, options)?;
    let mut out_doc =
        Document::load_mem(&booklet_bytes).map_err(|e| PdfError::ProcessingFailed(format!("invalid booklet: {e}")))?;
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut out_doc, &final_path, true)?;
    Ok(final_path)
}

fn tile_sheet_size(page_size: &str, source_w: f64, source_h: f64) -> (f64, f64) {
    match page_size.trim().to_ascii_lowercase().as_str() {
        "letter" => LETTER_PORTRAIT,
        "source" => (source_w.max(1.0), source_h.max(1.0)),
        _ => A4_PORTRAIT,
    }
}

fn draw_cut_marks(content: &mut String, tile_w: f64, tile_h: f64) {
    let m = 12.0f64.min(tile_w * 0.1).min(tile_h * 0.1);
    let inset = 2.0f64;
    content.push_str("0.4 w\n0.35 G\n");
    // Corner ticks
    content.push_str(&format!("{inset:.2} {inset:.2} m {:.2} {inset:.2} l S\n", inset + m));
    content.push_str(&format!("{inset:.2} {inset:.2} m {inset:.2} {:.2} l S\n", inset + m));
    content.push_str(&format!("{:.2} {inset:.2} m {:.2} {inset:.2} l S\n", tile_w - inset, tile_w - inset - m));
    content.push_str(&format!("{:.2} {inset:.2} m {:.2} {:.2} l S\n", tile_w - inset, tile_w - inset, inset + m));
    content.push_str(&format!("{inset:.2} {:.2} m {:.2} {:.2} l S\n", tile_h - inset, inset + m, tile_h - inset));
    content.push_str(&format!("{inset:.2} {:.2} m {inset:.2} {:.2} l S\n", tile_h - inset, tile_h - inset - m));
    content.push_str(&format!(
        "{:.2} {:.2} m {:.2} {:.2} l S\n",
        tile_w - inset,
        tile_h - inset,
        tile_w - inset - m,
        tile_h - inset
    ));
    content.push_str(&format!(
        "{:.2} {:.2} m {:.2} {:.2} l S\n",
        tile_w - inset,
        tile_h - inset,
        tile_w - inset,
        tile_h - inset - m
    ));
}

/// Tiles each source PDF page across a `cols × rows` grid of poster sheets in memory.
pub fn make_poster_bytes(input: &[u8], options: &PosterOptions) -> PdfResult<Vec<u8>> {
    let mut doc = Document::load_mem(input).map_err(|e| PdfError::InvalidPdf(format!("failed to load PDF: {e}")))?;
    materialize_all_pages(&mut doc)?;
    let pages: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().collect();
    if pages.is_empty() {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }
    let cols = options.cols.clamp(1, 6) as usize;
    let rows = options.rows.clamp(1, 6) as usize;
    let overlap = if options.overlap_pt.is_finite() { options.overlap_pt.clamp(0.0, 72.0) } else { 0.0 };
    let mut out_kids = Vec::with_capacity(pages.len().saturating_mul(cols * rows));

    for (idx, (_, page_id)) in pages.iter().enumerate() {
        let (form_id, page_w, page_h, display_w, display_h, rotation) = page_to_form(&mut doc, *page_id)?;
        let (tile_w, tile_h) = tile_sheet_size(&options.page_size, display_w, display_h);
        let eff_overlap_x = overlap.min((tile_w * 0.4).max(0.0));
        let eff_overlap_y = overlap.min((tile_h * 0.4).max(0.0));
        let step_x = (tile_w - eff_overlap_x).max(1.0);
        let step_y = (tile_h - eff_overlap_y).max(1.0);
        let canvas_w = tile_w + (cols.saturating_sub(1)) as f64 * step_x;
        let canvas_h = tile_h + (rows.saturating_sub(1)) as f64 * step_y;
        let scale = (canvas_w / display_w).min(canvas_h / display_h);
        let placed_w = display_w * scale;
        let placed_h = display_h * scale;
        let offset_x = (canvas_w - placed_w) / 2.0;
        let offset_y = (canvas_h - placed_h) / 2.0;
        let form_name = format!("Pf{idx}");
        let to_display = Matrix::display_to_page(rotation, page_w, page_h).inverse().unwrap_or(Matrix::IDENTITY);

        for row in 0..rows {
            for col in 0..cols {
                let win_x = col as f64 * step_x;
                let win_y = (rows - 1 - row) as f64 * step_y;
                let matrix = Matrix::translate(offset_x - win_x, offset_y - win_y)
                    .mul(Matrix::scale(scale, scale))
                    .mul(to_display);
                let mut stream =
                    format!("q\n0 0 {tile_w:.4} {tile_h:.4} re W n\n{}\n/{form_name} Do\nQ\n", matrix.to_cm());
                if options.cut_marks {
                    draw_cut_marks(&mut stream, tile_w, tile_h);
                }
                let mut xobjects = Dictionary::new();
                xobjects.set(form_name.as_str(), Object::Reference(form_id));
                let resources_id = doc.add_object(Object::Dictionary(dictionary! {
                    "XObject" => Object::Dictionary(xobjects),
                }));
                let content_id = doc.add_object(Stream::new(Dictionary::new(), stream.into_bytes()));
                let tile_page = doc.add_object(dictionary! {
                    "Type" => "Page",
                    "MediaBox" => vec![
                        Object::Real(0.0),
                        Object::Real(0.0),
                        Object::Real(tile_w as f32),
                        Object::Real(tile_h as f32),
                    ],
                    "Resources" => Object::Reference(resources_id),
                    "Contents" => Object::Reference(content_id),
                });
                out_kids.push(tile_page);
            }
        }
    }

    replace_pages(&mut doc, out_kids)?;
    doc.prune_objects();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).map_err(|e| PdfError::ProcessingFailed(format!("failed to write poster: {e}")))?;
    Ok(bytes)
}

/// File-based wrapper for [`make_poster_bytes`].
pub fn make_poster(
    input: &Path,
    output: &Path,
    options: &PosterOptions,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    let mut doc = load_document(input, password)?;
    let mut decrypted = Vec::new();
    doc.save_to(&mut decrypted).map_err(|e| PdfError::ProcessingFailed(format!("failed to read PDF: {e}")))?;
    let poster_bytes = make_poster_bytes(&decrypted, options)?;
    let mut out_doc =
        Document::load_mem(&poster_bytes).map_err(|e| PdfError::ProcessingFailed(format!("invalid poster: {e}")))?;
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut out_doc, &final_path, true)?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf(pages: usize) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for i in 0..pages {
            let content = doc.add_object(Stream::new(Dictionary::new(), format!("BT ({i}) Tj ET").into_bytes()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
                "Contents" => content,
            });
            kids.push(page.into());
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => pages as i64,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn booklet_page_order_handles_padding_and_rtl() {
        assert_eq!(booklet_page_order(1, false), vec![None, Some(0), None, None]);
        assert_eq!(booklet_page_order(3, false), vec![None, Some(0), Some(1), Some(2)]);
        assert_eq!(booklet_page_order(4, false), vec![Some(3), Some(0), Some(1), Some(2)]);
        assert_eq!(booklet_page_order(4, true), vec![Some(0), Some(3), Some(2), Some(1)]);
        assert_eq!(booklet_page_order(5, false), vec![None, Some(0), Some(1), None, None, Some(2), Some(3), Some(4)]);
        assert_eq!(booklet_page_order(8, false).len(), 8);
    }

    #[test]
    fn make_booklet_bytes_pads_five_pages_to_four_sides() {
        let out = make_booklet_bytes(&sample_pdf(5), &BookletOptions::default()).unwrap();
        let doc = Document::load_mem(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 4);

        let rtl = make_booklet_bytes(&sample_pdf(4), &BookletOptions { rtl: true, ..Default::default() }).unwrap();
        let rtl_doc = Document::load_mem(&rtl).unwrap();
        assert_eq!(rtl_doc.get_pages().len(), 2);
    }

    #[test]
    fn make_poster_bytes_tiles_pages_clamps_bounds_and_draws_cut_marks() {
        let out = make_poster_bytes(&sample_pdf(1), &PosterOptions::default()).unwrap();
        let doc = Document::load_mem(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 4);
        let content = String::from_utf8_lossy(&doc.get_page_content(pages[&1])).to_string();
        assert!(content.contains("0.4 w"), "expected cut marks stroke width: {content}");

        let clamped = make_poster_bytes(
            &sample_pdf(2),
            &PosterOptions { cols: 99, rows: 0, overlap_pt: 200.0, cut_marks: false, page_size: "letter".into() },
        )
        .unwrap();
        let clamped_doc = Document::load_mem(&clamped).unwrap();
        // 2 source pages * (cols=6 * rows=1) = 12 pages
        assert_eq!(clamped_doc.get_pages().len(), 12);
    }
}
