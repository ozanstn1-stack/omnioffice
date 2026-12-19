//! Calc PDF page metrics, print area, repeat rows/cols, and header/footer stamping.

use crate::address::parse as parse_addr;
use crate::model::{PrintSettings, Sheet};
use crate::pdfcanvas::{Canvas, FontSet, Rgb, TextStyle};

pub(crate) struct CalcPageMetrics {
    pub width: f64,
    pub height: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub content_top: f64,
    pub content_bottom: f64,
}

pub(crate) fn page_metrics(print: &PrintSettings) -> CalcPageMetrics {
    let default_print = PrintSettings::default();
    let default_layout = print.paper_size == default_print.paper_size
        && !print.landscape
        && (print.margin_left - default_print.margin_left).abs() < 0.01
        && (print.margin_right - default_print.margin_right).abs() < 0.01
        && (print.margin_top - default_print.margin_top).abs() < 0.01
        && (print.margin_bottom - default_print.margin_bottom).abs() < 0.01;
    let (base_w, base_h) = match print.paper_size {
        1 => (612.0, 792.0),  // Letter
        5 => (612.0, 1008.0), // Legal
        _ => (595.0, 842.0),  // A4
    };
    let (width, height) = if default_layout || print.landscape { (base_h, base_w) } else { (base_w, base_h) };
    let (margin_left, margin_right, margin_top, margin_bottom) = if default_layout {
        (28.0, 28.0, 28.0, 28.0)
    } else {
        (
            (print.margin_left * 72.0).clamp(24.0, 108.0),
            (print.margin_right * 72.0).clamp(24.0, 108.0),
            (print.margin_top * 72.0).clamp(24.0, 108.0),
            (print.margin_bottom * 72.0).clamp(24.0, 108.0),
        )
    };
    CalcPageMetrics {
        width,
        height,
        margin_left,
        margin_right,
        margin_top,
        margin_bottom,
        content_top: margin_top + 40.0,
        content_bottom: (height - margin_bottom - 16.0).max(margin_top + 80.0),
    }
}

pub(crate) fn parse_print_area(print: &PrintSettings) -> Option<(u32, u32, u32, u32)> {
    let raw = print.print_area.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let clean = raw.rsplit_once('!').map_or(raw, |(_, range)| range).replace('$', "");
    let (start_s, end_s) = clean.split_once(':').unwrap_or((clean.as_str(), clean.as_str()));
    let (r1, c1) = parse_addr(start_s.trim())?;
    let (r2, c2) = parse_addr(end_s.trim())?;
    Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

pub(crate) fn parse_repeat_rows(print: &PrintSettings) -> Option<(u32, u32)> {
    let raw = print.print_titles_rows.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let clean = raw.replace('$', "");
    let (a, b) = clean.split_once(':').unwrap_or((clean.as_str(), clean.as_str()));
    let r1 = a.trim().parse::<u32>().ok()?.checked_sub(1)?;
    let r2 = b.trim().parse::<u32>().ok()?.checked_sub(1)?;
    Some((r1.min(r2), r2.max(r1)))
}

/// Expands Excel print header/footer `&L`, `&C`, `&R`, `&P`, `&N`, `&A`, `&F`, `&D` tokens.
pub(crate) fn expand_print_header_footer(
    template: &str,
    page: usize,
    total_pages: usize,
    sheet_name: &str,
    book_title: &str,
    date_text: &str,
) -> (String, String, String) {
    let mut left = String::new();
    let mut center = String::new();
    let mut right = String::new();
    let mut zone = 'C';
    let mut chars = template.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if let Some(&code) = chars.peek() {
                match code.to_ascii_uppercase() {
                    'L' | 'C' | 'R' => {
                        chars.next();
                        zone = code.to_ascii_uppercase();
                        continue;
                    }
                    'P' | 'N' | 'A' | 'F' | 'D' => {
                        chars.next();
                        let target = match zone {
                            'L' => &mut left,
                            'R' => &mut right,
                            _ => &mut center,
                        };
                        match code.to_ascii_uppercase() {
                            'P' => target.push_str(&page.to_string()),
                            'N' => target.push_str(&total_pages.to_string()),
                            'A' => target.push_str(sheet_name),
                            'F' => target.push_str(book_title),
                            _ => target.push_str(date_text),
                        }
                        continue;
                    }
                    '&' => {
                        chars.next();
                    }
                    _ => {}
                }
            }
        }
        let target = match zone {
            'L' => &mut left,
            'R' => &mut right,
            _ => &mut center,
        };
        target.push(ch);
    }
    (left.trim().to_string(), center.trim().to_string(), right.trim().to_string())
}

pub(crate) fn parse_repeat_cols(print: &PrintSettings) -> Option<(u32, u32)> {
    let raw = print.print_titles_cols.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let clean = raw.replace('$', "");
    let (a, b) = clean.split_once(':').unwrap_or((clean.as_str(), clean.as_str()));
    let c1 = crate::address::parse_col(a.trim())?;
    let c2 = crate::address::parse_col(b.trim())?;
    Some((c1.min(c2), c1.max(c2)))
}

pub(crate) fn build_col_strips(
    sheet: &Sheet,
    min_col: u32,
    max_col: u32,
    col_widths: &[f64],
    available_width: f64,
) -> Vec<Vec<u32>> {
    let repeat_cols: Vec<u32> = parse_repeat_cols(&sheet.print)
        .map(|(rc1, rc2)| (rc1..=rc2.min(max_col)).filter(|&c| c >= min_col).collect())
        .unwrap_or_default();
    let repeat_width: f64 = repeat_cols.iter().map(|&c| col_widths[c as usize]).sum();
    let use_repeat = !repeat_cols.is_empty() && repeat_width < available_width - 24.0;
    let mut strips: Vec<Vec<u32>> = Vec::new();
    let mut cur: Vec<u32> = Vec::new();
    let mut width = 0.0;
    for col in min_col..=max_col {
        if !strips.is_empty() && use_repeat && repeat_cols.contains(&col) {
            continue;
        }
        let cw = col_widths[col as usize];
        let min_len = if !strips.is_empty() && use_repeat { repeat_cols.len() } else { 0 };
        if width + cw > available_width && cur.len() > min_len {
            strips.push(cur);
            cur = if use_repeat { repeat_cols.clone() } else { Vec::new() };
            width = if use_repeat { repeat_width } else { 0.0 };
        }
        cur.push(col);
        width += cw;
    }
    if !cur.is_empty() {
        strips.push(cur);
    }
    strips
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stamp_calc_header_footer(
    canvas: &mut Canvas<'_>,
    fonts: &FontSet,
    sheet: &Sheet,
    book_title: &str,
    m: &CalcPageMetrics,
    strip: &[u32],
    page_num: usize,
    total_pages: usize,
) {
    let title_style = TextStyle { size_pt: 13.0, bold: true, ..Default::default() };
    let small = TextStyle { size_pt: 8.5, color: Rgb(90, 100, 115), ..Default::default() };
    let content_w = (m.width - m.margin_left - m.margin_right).max(120.0);
    let draw_zones = |c: &mut Canvas<'_>, y: f64, tpl: &str| {
        let (l, mid, r) = expand_print_header_footer(tpl, page_num, total_pages, &sheet.name, book_title, "");
        if !l.is_empty() {
            c.text(m.margin_left, y, &l, &small);
        }
        if !mid.is_empty() {
            let w = fonts.pick(false).advance_pt(&mid, small.size_pt);
            c.text(m.margin_left + (content_w - w) / 2.0, y, &mid, &small);
        }
        if !r.is_empty() {
            let w = fonts.pick(false).advance_pt(&r, small.size_pt);
            c.text(m.width - m.margin_right - w, y, &r, &small);
        }
    };
    canvas.begin_pagination_artifact("Header");
    if !sheet.print.header.trim().is_empty() {
        draw_zones(canvas, m.margin_top + 12.0, &sheet.print.header);
    } else {
        canvas.text(m.margin_left, m.margin_top + 12.0, &sheet.name, &title_style);
        let first = strip.first().copied().unwrap_or(0);
        let last = strip.last().copied().unwrap_or(first);
        let sub = format!(
            "{} | columns {}-{}",
            book_title,
            crate::address::column_name(first),
            crate::address::column_name(last)
        );
        canvas.text(m.margin_left, m.margin_top + 26.0, &sub, &small);
    }
    canvas.end_artifact();
    canvas.begin_pagination_artifact("Footer");
    if !sheet.print.footer.trim().is_empty() {
        draw_zones(canvas, m.height - m.margin_bottom, &sheet.print.footer);
    } else {
        canvas.text(m.width - m.margin_right - 60.0, m.height - m.margin_bottom, &format!("Page {page_num}"), &small);
    }
    canvas.end_artifact();
}
