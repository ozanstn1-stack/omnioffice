//! PDFium-backed, reading-order text layer extraction for the PDF Reader.

use std::collections::BTreeMap;
use std::path::Path;

use pdfium_render::prelude::*;

use crate::content::TextRunInfo;
use crate::error::PdfResult;

/// One decoded glyph in top-down display point coordinates (`(0, 0)` at top-left).
#[derive(Debug, Clone)]
pub(crate) struct MappedChar {
    pub ch: char,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub has_box: bool,
    pub font_size_pt: f64,
    pub invisible: bool,
    pub generated: bool,
}

#[derive(Debug, Clone)]
struct LineAccum {
    text: String,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    last_char_left: f64,
    font_size_pt: f64,
    invisible: bool,
}

/// Returns positioned, decoded text runs in display coordinates for the PDF Reader.
pub fn list_reader_text_runs(path: &Path, password: Option<&str>) -> PdfResult<Vec<TextRunInfo>> {
    if !crate::render::is_available() {
        let fallback = crate::content::list_text_runs_in_file(path, password)?;
        return Ok(sanitize_fallback_runs(fallback));
    }
    crate::render::with_cached_document(path, password, |doc| {
        let mut all = Vec::new();
        for (idx, page) in doc.pages().iter().enumerate() {
            let page_num = idx as u32 + 1;
            let display_w = f64::from(page.width().value).max(1.0);
            let display_h = f64::from(page.height().value).max(1.0);
            let scale = (16.0_f64).min(65536.0 / display_w.max(display_h)).max(1.0);
            let target_w = (display_w * scale).round().max(1.0);
            let target_h = (display_h * scale).round().max(1.0);
            let (sx, sy) = (target_w / display_w, target_h / display_h);
            let config = PdfRenderConfig::new().set_target_width(target_w as i32).set_target_height(target_h as i32);
            let raw = crate::textbox::read_page_chars(&page, page_num);
            let mut mapped = Vec::with_capacity(raw.chars.len());
            for entry in &raw.chars {
                let Some(ch) = usable_char(entry.code) else { continue };
                let (has_box, left, top, right, bottom) =
                    if entry.box_rect.width() > 0.0 || entry.box_rect.height() > 0.0 {
                        map_char_rect(&page, &config, sx, sy, &entry.box_rect)
                    } else {
                        (false, 0.0, 0.0, 0.0, 0.0)
                    };
                mapped.push(MappedChar {
                    ch,
                    left,
                    top,
                    right,
                    bottom,
                    has_box,
                    font_size_pt: entry.font_size_pt.max(1.0),
                    invisible: entry.invisible,
                    generated: entry.generated,
                });
            }
            all.extend(group_chars_into_runs(page_num, display_h, &mapped));
        }
        Ok(all)
    })
}

fn map_char_rect(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    sx: f64,
    sy: f64,
    rect: &crate::textbox::CharBox,
) -> (bool, f64, f64, f64, f64) {
    let p1 = page.points_to_pixels(PdfPoints::new(rect.left as f32), PdfPoints::new(rect.top as f32), config);
    let p2 = page.points_to_pixels(PdfPoints::new(rect.right as f32), PdfPoints::new(rect.bottom as f32), config);
    match (p1, p2) {
        (Ok((x1, y1)), Ok((x2, y2))) => {
            let (ax, bx) = (f64::from(x1) / sx, f64::from(x2) / sx);
            let (ay, by) = (f64::from(y1) / sy, f64::from(y2) / sy);
            let (left, right, top, bottom) = (ax.min(bx), ax.max(bx), ay.min(by), ay.max(by));
            let ok = left.is_finite() && top.is_finite() && right.is_finite() && bottom.is_finite();
            (ok, left, top, right, bottom)
        }
        _ => (false, 0.0, 0.0, 0.0, 0.0),
    }
}

pub(crate) fn usable_char(code: u32) -> Option<char> {
    let ch = char::from_u32(code)?;
    if matches!(code, 0 | 0x00AD | 0xFEFF | 0xFFFD | 0xFFFE | 0xFFFF) {
        return None;
    }
    (!ch.is_control() || matches!(ch, '\r' | '\n' | '\t')).then_some(ch)
}

fn is_combining_mark(ch: char) -> bool {
    matches!(ch as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// Groups page glyphs in top-down display coordinates into visual line-segment runs.
pub(crate) fn group_chars_into_runs(page: u32, display_h: f64, chars: &[MappedChar]) -> Vec<TextRunInfo> {
    let mut raw_runs = Vec::new();
    let mut current: Option<LineAccum> = None;
    let mut pending_space = false;

    for entry in chars {
        let ch = entry.ch;
        if ch == '\r' || ch == '\n' {
            if let Some(acc) = current.take() {
                push_accum(page, display_h, acc, &mut raw_runs);
            }
            pending_space = false;
            continue;
        }
        if ch.is_whitespace() || (entry.generated && ch == ' ') {
            pending_space = true;
            continue;
        }
        if !entry.has_box {
            if is_combining_mark(ch) {
                if let Some(acc) = current.as_mut() {
                    acc.text.push(ch);
                }
            }
            continue;
        }
        let char_h = (entry.bottom - entry.top).max(entry.font_size_pt).max(1.0);
        let char_cy = (entry.top + entry.bottom) * 0.5;
        let can_continue = current.as_ref().is_some_and(|acc| {
            let line_h = (acc.bottom - acc.top).max(acc.font_size_pt).max(1.0);
            let line_cy = (acc.top + acc.bottom) * 0.5;
            let ref_h = line_h.max(char_h).max(1.0);
            (char_cy - line_cy).abs() <= 0.48 * ref_h
                && char_h <= line_h * 1.85
                && line_h <= char_h * 1.85
                && entry.left >= acc.last_char_left - 0.30 * ref_h
                && entry.left - acc.right <= 1.8 * ref_h
        });
        if can_continue {
            if let Some(acc) = current.as_mut() {
                let line_h = (acc.bottom - acc.top).max(acc.font_size_pt).max(1.0);
                let ref_h = line_h.max(char_h).max(1.0);
                if (pending_space || entry.left - acc.right > 0.22 * ref_h)
                    && !acc.text.ends_with(' ')
                    && !is_combining_mark(ch)
                {
                    acc.text.push(' ');
                }
                acc.text.push(ch);
                acc.left = acc.left.min(entry.left);
                acc.top = acc.top.min(entry.top);
                acc.right = acc.right.max(entry.right);
                acc.bottom = acc.bottom.max(entry.bottom);
                acc.last_char_left = entry.left;
                acc.font_size_pt = acc.font_size_pt.max(entry.font_size_pt);
                acc.invisible &= entry.invisible;
            }
        } else {
            if let Some(acc) = current.take() {
                push_accum(page, display_h, acc, &mut raw_runs);
            }
            current = Some(LineAccum {
                text: ch.to_string(),
                left: entry.left,
                top: entry.top,
                right: entry.right,
                bottom: entry.bottom,
                last_char_left: entry.left,
                font_size_pt: entry.font_size_pt,
                invisible: entry.invisible,
            });
        }
        pending_space = false;
    }
    if let Some(acc) = current.take() {
        push_accum(page, display_h, acc, &mut raw_runs);
    }
    dedup_adjacent_and_reindex(order_page_runs(display_h, raw_runs))
}

fn push_accum(page: u32, display_h: f64, acc: LineAccum, out: &mut Vec<TextRunInfo>) {
    let text = acc.text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let run = TextRunInfo {
        page,
        index: 0,
        text,
        font: None,
        font_size_pt: (acc.bottom - acc.top).max(acc.font_size_pt).max(1.0),
        x: acc.left,
        y: display_h - acc.bottom,
        width_pt: (acc.right - acc.left).max(1.0),
        render_mode: if acc.invisible { 3 } else { 0 },
        editable: false,
        note: None,
    };
    if !is_fake_bold_dup(out.last(), &run) {
        out.push(run);
    }
}

fn is_fake_bold_dup(prev: Option<&TextRunInfo>, next: &TextRunInfo) -> bool {
    let Some(prev) = prev else { return false };
    let tol = 0.15 * prev.font_size_pt.max(next.font_size_pt).max(1.0);
    prev.text == next.text && (prev.x - next.x).abs() <= tol && (prev.y - next.y).abs() <= tol
}

fn dedup_adjacent_and_reindex(runs: Vec<TextRunInfo>) -> Vec<TextRunInfo> {
    let mut out: Vec<TextRunInfo> = Vec::with_capacity(runs.len());
    for mut run in runs {
        if is_fake_bold_dup(out.last(), &run) {
            continue;
        }
        run.index = out.len() as u32;
        out.push(run);
    }
    out
}

fn display_center_y(display_h: f64, run: &TextRunInfo) -> f64 {
    let h = run.font_size_pt.max(1.0);
    (display_h - run.y - h) + h * 0.5
}

fn sort_rows_left_to_right(runs: &mut [TextRunInfo], display_h: f64) {
    let mut start = 0;
    while start < runs.len() {
        let base_cy = display_center_y(display_h, &runs[start]);
        let base_h = runs[start].font_size_pt.max(1.0);
        let mut end = start + 1;
        while end < runs.len()
            && (display_center_y(display_h, &runs[end]) - base_cy).abs()
                <= 0.45 * base_h.min(runs[end].font_size_pt.max(1.0))
        {
            end += 1;
        }
        if end - start > 1 {
            runs[start..end].sort_by(|a, b| a.x.total_cmp(&b.x));
        }
        start = end;
    }
}

/// Normalizes a page's runs into natural visual reading order.
pub(crate) fn order_page_runs(display_h: f64, mut runs: Vec<TextRunInfo>) -> Vec<TextRunInfo> {
    if runs.len() <= 1 {
        return runs;
    }
    let scrambled = (0..runs.len()).any(|i| {
        let cy_i = display_center_y(display_h, &runs[i]);
        let h_i = runs[i].font_size_pt.max(1.0);
        ((i + 1)..runs.len()).any(|j| {
            let cy_j = display_center_y(display_h, &runs[j]);
            let end_a = runs[i].x + runs[i].width_pt.max(1.0);
            let end_b = runs[j].x + runs[j].width_pt.max(1.0);
            let overlaps = runs[i].x < end_b && runs[j].x < end_a;
            cy_j + 0.45 * h_i.min(runs[j].font_size_pt.max(1.0)) < cy_i && overlaps
        })
    });
    if scrambled {
        runs.sort_by(|a, b| display_center_y(display_h, a).total_cmp(&display_center_y(display_h, b)));
    }
    sort_rows_left_to_right(&mut runs, display_h);
    runs
}

/// Sanitizes content-stream runs when PDFium is unavailable (Linux dev environments).
pub(crate) fn sanitize_fallback_runs(runs: Vec<TextRunInfo>) -> Vec<TextRunInfo> {
    let mut by_page: BTreeMap<u32, Vec<TextRunInfo>> = BTreeMap::new();
    for mut run in runs {
        let total = run.text.chars().count();
        let nuls = run.text.chars().filter(|&c| c == '\0').count();
        if total == 0 || nuls * 4 >= total {
            continue;
        }
        let cleaned: String = run
            .text
            .chars()
            .filter_map(|c| match c {
                '\t' => Some(' '),
                '\r' | '\n' => None,
                other => usable_char(other as u32),
            })
            .collect();
        let trimmed = cleaned.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        run.text = trimmed;
        run.editable = false;
        by_page.entry(run.page).or_default().push(run);
    }
    by_page
        .into_values()
        .flat_map(|page_runs| {
            let max_h = page_runs.iter().map(|r| r.y + r.font_size_pt.max(1.0)).fold(842.0_f64, f64::max);
            dedup_adjacent_and_reindex(order_page_runs(max_h, page_runs))
        })
        .collect()
}

#[cfg(test)]
#[path = "reader_text_tests.rs"]
mod tests;
