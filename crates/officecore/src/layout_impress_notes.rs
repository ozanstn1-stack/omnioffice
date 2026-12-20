//! Impress PDF export entry points and Speaker Notes handout rendering.

use crate::layout_impress::{collect_slide_objects, draw_slide_object, theme_background, SlideRenderContext};
use crate::model::*;
use crate::pdfcanvas::{parse_hex, write_pdf_with_outlines, BuiltPage, Canvas, FontSet, LinkAnnot, Rgb, TextStyle};
use crate::pdfoutline::{LinkTarget, OutlineItem};
use std::collections::HashMap;

type PendingSlideLink = (usize, f64, f64, f64, f64, usize);

pub fn deck_to_pdf(deck: &Deck) -> Vec<u8> {
    deck_to_pdf_with_notes(deck, false)
}

pub fn deck_to_pdf_with_notes(deck: &Deck, include_notes: bool) -> Vec<u8> {
    let fonts = FontSet::new();
    let width = deck.size.width_pt.max(200.0);
    let height = deck.size.height_pt.max(150.0);
    let mut pages: Vec<BuiltPage> = Vec::new();
    let mut outlines: Vec<OutlineItem> = Vec::new();
    let mut slide_pages: HashMap<usize, usize> = HashMap::new();
    let mut pending_links: Vec<PendingSlideLink> = Vec::new();

    for (index, slide) in deck.slides.iter().enumerate() {
        if slide.hidden {
            continue;
        }
        let slide_num = index + 1;
        let page_idx = pages.len();
        slide_pages.insert(slide_num, page_idx);
        let objects = collect_slide_objects(deck, slide);
        let title = crate::pdfoutline::slide_outline_title(&objects.iter().collect::<Vec<_>>(), page_idx);
        outlines.push(OutlineItem { title, page_index: page_idx, y_pt: 0.0, depth: 0 });
        let context = SlideRenderContext { slide_number: slide_num as u32, footer: deck.footer.as_ref() };

        let mut slide_canvas = Canvas::new(width, height, &fonts);
        let bg = slide.background.as_deref().and_then(parse_hex).unwrap_or_else(|| theme_background(deck));
        slide_canvas.fill_rect(0.0, 0.0, width, height, bg, 1.0);
        let mut slide_pending: Vec<(f64, f64, f64, f64, usize)> = Vec::new();
        for object in &objects {
            draw_slide_object(&mut slide_canvas, object, height, &fonts, &context, &mut slide_pending);
        }
        let slide_page = slide_canvas.finish();

        if !include_notes {
            for (lx, ly, lw, lh, dest_slide) in slide_pending {
                pending_links.push((page_idx, lx, ly, lw, lh, dest_slide));
            }
            pages.push(slide_page);
        } else {
            let (page_w, page_h, margin) = (595.0, 842.0, 36.0);
            let max_w = page_w - margin * 2.0;
            let max_h = 360.0;
            let scale = (max_w / width).min(max_h / height);
            let (box_w, box_h) = (width * scale, height * scale);
            let (ox, oy) = ((page_w - box_w) / 2.0, margin);
            let mut handout = Canvas::new(page_w, page_h, &fonts);
            handout.page.ops.push_str(&format!("q\n{scale:.5} 0 0 {scale:.5} {ox:.2} {:.2} cm\n", page_h - oy - box_h));
            handout.page.ops.push_str(&slide_page.ops);
            handout.page.ops.push_str("Q\n");
            handout.page.images.extend(slide_page.images);
            handout.page.struct_items.extend(slide_page.struct_items);
            handout.page.struct_containers.extend(slide_page.struct_containers);
            handout.page.struct_roots.extend(slide_page.struct_roots);
            for mut annot in slide_page.links {
                annot.x = ox + annot.x * scale;
                annot.y = oy + annot.y * scale;
                annot.w *= scale;
                annot.h *= scale;
                handout.page.links.push(annot);
            }
            for (lx, ly, lw, lh, dest_slide) in slide_pending {
                pending_links.push((page_idx, ox + lx * scale, oy + ly * scale, lw * scale, lh * scale, dest_slide));
            }
            handout.stroke_rect(ox, oy, box_w, box_h, Rgb(148, 163, 184), 0.75);
            draw_notes_section(
                &mut handout,
                &fonts,
                slide_num,
                &slide.notes,
                margin,
                oy + box_h + 24.0,
                max_w,
                page_h - margin,
            );
            pages.push(handout.finish());
        }
    }

    if pages.is_empty() {
        let (pw, ph) = if include_notes { (595.0, 842.0) } else { (width, height) };
        let mut canvas = Canvas::new(pw, ph, &fonts);
        canvas.text(40.0, 60.0, "Empty presentation", &TextStyle { size_pt: 18.0, ..Default::default() });
        pages.push(canvas.finish());
    }
    for (src_page, x, y, w, h, dest_slide) in pending_links {
        if let (Some(page), Some(&dest_page)) = (pages.get_mut(src_page), slide_pages.get(&dest_slide)) {
            page.links.push(LinkAnnot {
                x,
                y,
                w,
                h,
                target: LinkTarget::Internal { page_index: dest_page, y_pt: 0.0 },
            });
        }
    }
    write_pdf_with_outlines(&pages, &fonts, &deck.title, "tr-TR", &outlines)
}

#[allow(clippy::too_many_arguments)]
fn draw_notes_section(
    canvas: &mut Canvas<'_>,
    fonts: &FontSet,
    slide_num: usize,
    notes: &str,
    left: f64,
    start_y: f64,
    width: f64,
    bottom_limit: f64,
) {
    canvas.line(left, start_y - 10.0, left + width, start_y - 10.0, Rgb(203, 213, 225), 0.75, "solid");
    let head_style = TextStyle { size_pt: 12.0, bold: true, color: Rgb(30, 41, 59), ..Default::default() };
    canvas.begin_marked("H2", None);
    canvas.text(left, start_y + 8.0, &format!("Speaker Notes — Slide {slide_num}"), &head_style);
    canvas.end_marked();

    let trimmed = notes.trim();
    let body_text = if trimmed.is_empty() { "(No speaker notes)" } else { trimmed };
    let body_color = if trimmed.is_empty() { Rgb(100, 116, 139) } else { Rgb(15, 23, 42) };
    let body_style = TextStyle { size_pt: 10.5, color: body_color, ..Default::default() };
    let mut y = start_y + 30.0;
    canvas.begin_marked("P", None);
    for para in body_text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if fonts.pick(false).advance_pt(&candidate, body_style.size_pt) > width && !line.is_empty() {
                if y > bottom_limit {
                    break;
                }
                canvas.text(left, y, &line, &body_style);
                y += 15.0;
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() && y <= bottom_limit {
            canvas.text(left, y, &line, &body_style);
            y += 15.0;
        }
    }
    canvas.end_marked();
}

/// Renders a multi-slide A4 handout PDF with `2`, `4`, or `6` slides per page.
/// Mode `2` draws ruled note lines beside each slide.
pub fn deck_to_handout_pdf(deck: &Deck, slides_per_page: u8) -> Vec<u8> {
    let fonts = FontSet::new();
    let per_page = match slides_per_page {
        2 => 2usize,
        6 => 6usize,
        _ => 4usize,
    };
    let width = deck.size.width_pt.max(200.0);
    let height = deck.size.height_pt.max(150.0);
    let (page_w, page_h, margin, gap) = (595.0, 842.0, 32.0, 18.0);
    let (cols, rows) = match per_page {
        2 => (1usize, 2usize),
        6 => (2usize, 3usize),
        _ => (2usize, 2usize),
    };
    let visible: Vec<(usize, &Slide)> = deck.slides.iter().enumerate().filter(|(_, s)| !s.hidden).collect();
    let mut pages = Vec::new();
    let mut outlines = Vec::new();

    for (sheet_idx, chunk) in visible.chunks(per_page).enumerate() {
        let mut sheet = Canvas::new(page_w, page_h, &fonts);
        let cell_w = (page_w - margin * 2.0 - gap * (cols as f64 - 1.0)) / cols as f64;
        let cell_h = (page_h - margin * 2.0 - gap * (rows as f64 - 1.0) - 14.0) / rows as f64;
        outlines.push(OutlineItem {
            title: format!("Handout Page {}", sheet_idx + 1),
            page_index: sheet_idx,
            y_pt: 0.0,
            depth: 0,
        });
        for (slot, &(slide_idx, slide)) in chunk.iter().enumerate() {
            let col = slot % cols;
            let row = slot / cols;
            let cx = margin + col as f64 * (cell_w + gap);
            let cy = margin + row as f64 * (cell_h + gap);
            let slide_num = slide_idx + 1;
            let slot_w = if per_page == 2 { cell_w * 0.62 } else { cell_w };
            let slot_h = cell_h - 14.0;
            let scale = (slot_w / width).min(slot_h / height);
            let (bw, bh) = (width * scale, height * scale);
            let ox = cx + (slot_w - bw) / 2.0;
            let oy = cy + (slot_h - bh) / 2.0;

            let mut sc = Canvas::new(width, height, &fonts);
            let bg = slide.background.as_deref().and_then(parse_hex).unwrap_or_else(|| theme_background(deck));
            sc.fill_rect(0.0, 0.0, width, height, bg, 1.0);
            let objects = collect_slide_objects(deck, slide);
            let context = SlideRenderContext { slide_number: slide_num as u32, footer: deck.footer.as_ref() };
            let mut dummy = Vec::new();
            for obj in &objects {
                draw_slide_object(&mut sc, obj, height, &fonts, &context, &mut dummy);
            }
            let built = sc.finish();
            sheet.page.ops.push_str(&format!("q\n{scale:.5} 0 0 {scale:.5} {ox:.2} {:.2} cm\n", page_h - oy - bh));
            sheet.page.ops.push_str(&built.ops);
            sheet.page.ops.push_str("Q\n");
            sheet.page.images.extend(built.images);
            sheet.stroke_rect(ox, oy, bw, bh, Rgb(148, 163, 184), 0.75);
            sheet.text(
                ox,
                oy + bh + 10.0,
                &format!("Slide {slide_num}"),
                &TextStyle { size_pt: 8.5, color: Rgb(100, 116, 139), ..Default::default() },
            );
            if per_page == 2 {
                let lx = cx + slot_w + 16.0;
                let rx = cx + cell_w;
                for line_i in 0..8 {
                    let ly = oy + 22.0 + line_i as f64 * 26.0;
                    if ly <= oy + bh {
                        sheet.line(lx, ly, rx, ly, Rgb(203, 213, 225), 0.6, "solid");
                    }
                }
            }
        }
        pages.push(sheet.finish());
    }
    if pages.is_empty() {
        let mut canvas = Canvas::new(page_w, page_h, &fonts);
        canvas.text(40.0, 60.0, "Empty presentation", &TextStyle { size_pt: 18.0, ..Default::default() });
        pages.push(canvas.finish());
    }
    write_pdf_with_outlines(&pages, &fonts, &deck.title, "tr-TR", &outlines)
}
