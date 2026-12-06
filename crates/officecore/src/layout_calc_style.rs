//! Styling, merge geometry, number formatting, print setup, and link helpers for Calc PDF export.

use crate::address::parse as parse_addr;
use crate::model::{safe_link_target, BorderStyle, Cell, CellValue, PrintSettings, Sheet};
use crate::pdfcanvas::{parse_hex, BuiltPage, Canvas, FontSet, LinkAnnot, Rgb, TextStyle};
use crate::pdfoutline::LinkTarget;
use std::collections::{HashMap, HashSet};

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
    Some((r1.min(r2), r1.max(r2)))
}

fn decimal_places(fmt: &str, default_places: usize) -> usize {
    let first_section = fmt.split(';').next().unwrap_or(fmt);
    if let Some((_, frac)) = first_section.split_once('.') {
        let count = frac.chars().take_while(|ch| matches!(ch, '0' | '#')).count();
        count.min(6)
    } else if first_section.contains('#') || first_section.contains('0') {
        0
    } else {
        default_places
    }
}

fn format_grouped(value: f64, decimals: usize) -> String {
    let neg = value < 0.0;
    let abs = value.abs();
    let fixed = format!("{abs:.decimals$}");
    let (int_part, dec_part) = fixed.split_once('.').map_or((fixed.as_str(), None), |(i, d)| (i, Some(d)));
    let mut grouped = String::with_capacity(int_part.len() + 6);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out: String = grouped.chars().rev().collect();
    if let Some(dec) = dec_part {
        if !dec.is_empty() {
            out.push('.');
            out.push_str(dec);
        }
    }
    if neg && abs >= 0.5_f64.powi(decimals as i32 + 1) {
        format!("-{out}")
    } else {
        out
    }
}

pub(crate) fn format_cell_display(value: &CellValue, number_format: &str) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Bool(v) => if *v { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Error(err) => err.clone(),
        CellValue::Number(number) => {
            let fmt = number_format.trim();
            if fmt.is_empty() || fmt.eq_ignore_ascii_case("General") || fmt == "@" {
                return if number.fract() == 0.0 && number.abs() < 1e15 {
                    format!("{}", *number as i64)
                } else {
                    let text = format!("{number:.4}");
                    text.trim_end_matches('0').trim_end_matches('.').to_string()
                };
            }
            if fmt.contains('%') {
                let places = decimal_places(fmt, 0);
                return format!("{:.*}%", places, number * 100.0);
            }
            let currency = ["₺", "$", "€", "£", "TRY"].into_iter().find(|sym| fmt.contains(sym));
            if let Some(sym) = currency {
                let places = decimal_places(fmt, 2);
                let num_s = format_grouped(*number, places);
                return if sym == "TRY" { format!("{num_s} TRY") } else { format!("{sym}{num_s}") };
            }
            if fmt.contains("#,") || fmt.contains("0,") {
                return format_grouped(*number, decimal_places(fmt, 0));
            }
            if fmt.contains('0') {
                let places = decimal_places(fmt, 0);
                return format!("{number:.places$}");
            }
            if number.fract() == 0.0 && number.abs() < 1e15 {
                format!("{}", *number as i64)
            } else {
                let text = format!("{number:.4}");
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
    }
}

pub(crate) struct MergeLayout {
    anchors: HashMap<(u32, u32), (u32, u32)>,
    covered: HashSet<(u32, u32)>,
}

impl MergeLayout {
    pub(crate) fn from_sheet(sheet: &Sheet) -> Self {
        let mut anchors = HashMap::new();
        let mut covered = HashSet::new();
        for merge in &sheet.merges {
            let (Some((r1, c1)), Some((r2, c2))) = (parse_addr(&merge.start), parse_addr(&merge.end)) else {
                continue;
            };
            let (sr, er) = (r1.min(r2), r1.max(r2));
            let (sc, ec) = (c1.min(c2), c1.max(c2));
            if sr == er && sc == ec {
                continue;
            }
            anchors.insert((sr, sc), (er - sr + 1, ec - sc + 1));
            for r in sr..=er {
                for c in sc..=ec {
                    if (r, c) != (sr, sc) {
                        covered.insert((r, c));
                    }
                }
            }
        }
        Self { anchors, covered }
    }

    pub(crate) fn is_covered(&self, row: u32, col: u32) -> bool {
        self.covered.contains(&(row, col))
    }

    pub(crate) fn span_rect(
        &self,
        sheet: &Sheet,
        row: u32,
        col: u32,
        strip_end: u32,
        col_widths: &[f64],
        base_h: f64,
    ) -> (f64, f64) {
        let Some(&(row_span, col_span)) = self.anchors.get(&(row, col)) else {
            return (col_widths.get(col as usize).copied().unwrap_or(0.0), base_h);
        };
        let end_col = (col + col_span - 1).min(strip_end);
        let w: f64 = (col..=end_col).filter_map(|c| col_widths.get(c as usize)).sum();
        let h: f64 = (row..row + row_span).map(|r| sheet.row_heights.get(&r).copied().unwrap_or(22.0)).sum();
        (w.max(col_widths.get(col as usize).copied().unwrap_or(0.0)), h.max(base_h))
    }
}

fn draw_border_line(canvas: &mut Canvas<'_>, x1: f64, y1: f64, x2: f64, y2: f64, border: &BorderStyle) {
    let width = match border.style.as_str() {
        "thick" => 1.5,
        "medium" | "double" => 1.0,
        _ => 0.6,
    };
    let dash = match border.style.as_str() {
        "dashed" => "dashed",
        "dotted" => "dotted",
        _ => "solid",
    };
    let color = parse_hex(&border.color).unwrap_or(Rgb(30, 41, 59));
    canvas.line(x1, y1, x2, y2, color, width, dash);
}

pub(crate) fn parse_internal_sheet_name(target: &str) -> Option<String> {
    let rest = target.strip_prefix('#')?;
    let raw_sheet = rest.split_once('!').map_or(rest, |(sheet, _)| sheet).trim();
    let trimmed =
        raw_sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).unwrap_or(raw_sheet).replace("''", "'");
    (!trimmed.is_empty()).then_some(trimmed)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_calc_cell(
    canvas: &mut Canvas<'_>,
    fonts: &FontSet,
    cell: Option<&Cell>,
    x: f64,
    y: f64,
    cell_w: f64,
    cell_h: f64,
    base_row_h: f64,
    show_gridlines: bool,
    page_idx: usize,
    pending_sheet_links: &mut Vec<(usize, f64, f64, f64, f64, String)>,
) {
    if let Some(cell) = cell {
        if let Some(fill) = cell.style.fill.as_deref().and_then(parse_hex) {
            canvas.fill_rect(x, y, cell_w, cell_h, fill, 1.0);
        }
    }
    if show_gridlines {
        canvas.stroke_rect(x, y, cell_w, cell_h, Rgb(226, 232, 240), 0.35);
    }
    let Some(cell) = cell else { return };
    if let Some(b) = &cell.style.borders.top {
        draw_border_line(canvas, x, y, x + cell_w, y, b);
    }
    if let Some(b) = &cell.style.borders.right {
        draw_border_line(canvas, x + cell_w, y, x + cell_w, y + cell_h, b);
    }
    if let Some(b) = &cell.style.borders.bottom {
        draw_border_line(canvas, x, y + cell_h, x + cell_w, y + cell_h, b);
    }
    if let Some(b) = &cell.style.borders.left {
        draw_border_line(canvas, x, y, x, y + cell_h, b);
    }
    let text = format_cell_display(&cell.value, &cell.style.number_format);
    let link_target = cell.link.as_deref().and_then(safe_link_target);
    let shown = if !text.is_empty() {
        text
    } else if let Some(target) = &link_target {
        cell.link_display.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| target.clone())
    } else {
        String::new()
    };
    if !shown.is_empty() {
        let color = cell.style.color.as_deref().and_then(parse_hex).unwrap_or_else(|| {
            if link_target.is_some() {
                Rgb(29, 78, 216)
            } else {
                Rgb::BLACK
            }
        });
        let style = TextStyle {
            size_pt: cell.style.size_pt.unwrap_or(9.0),
            bold: cell.style.bold,
            italic: cell.style.italic,
            underline: cell.style.underline || link_target.is_some(),
            strike: cell.style.strike,
            color,
            ..Default::default()
        };
        let clipped = crate::layout_calc::truncate_to_width(fonts, &shown, &style, (cell_w - 6.0).max(4.0));
        let text_width = fonts.pick(style.bold).advance_pt(&clipped, style.size_pt);
        let text_x = match cell.style.align.as_str() {
            "center" => x + (cell_w - text_width) / 2.0,
            "right" => x + cell_w - text_width - 3.0,
            _ => x + 3.0,
        };
        canvas.begin_marked("P", None);
        canvas.text(text_x, y + base_row_h * 0.68, &clipped, &style);
        canvas.end_marked();
    }
    if let Some(target) = link_target {
        if let Some(sheet_name) = parse_internal_sheet_name(&target) {
            pending_sheet_links.push((page_idx, x, y, cell_w, cell_h, sheet_name));
        } else {
            canvas.link(x, y, cell_w, cell_h, &target);
        }
    }
}

pub(crate) fn resolve_internal_sheet_links(
    pages: &mut [BuiltPage],
    sheet_pages: &HashMap<String, usize>,
    pending: Vec<(usize, f64, f64, f64, f64, String)>,
) {
    for (src_page, x, y, w, h, sheet_name) in pending {
        if let (Some(page), Some(&dest_page)) = (pages.get_mut(src_page), sheet_pages.get(&sheet_name)) {
            page.links.push(LinkAnnot {
                x,
                y,
                w,
                h,
                target: LinkTarget::Internal { page_index: dest_page, y_pt: 0.0 },
            });
        }
    }
}

pub(crate) struct CalcRowCtx<'a> {
    pub fonts: &'a FontSet,
    pub sheet: &'a Sheet,
    pub merges: &'a MergeLayout,
    pub col_widths: &'a [f64],
    pub strip: (u32, u32),
    pub strip_width: f64,
    pub left: f64,
    pub content_bottom: f64,
    pub grid: bool,
    pub page_idx: usize,
}

pub(crate) fn draw_sheet_row(
    canvas: &mut Canvas<'_>,
    ctx: &CalcRowCtx<'_>,
    row_idx: u32,
    y: f64,
    row_h: f64,
    pending_links: &mut Vec<(usize, f64, f64, f64, f64, String)>,
) {
    let label_style = TextStyle { size_pt: 8.0, color: Rgb(100, 116, 139), ..Default::default() };
    canvas.begin_struct("TR");
    if row_idx % 2 == 1 {
        canvas.fill_rect(ctx.left, y, ctx.strip_width, row_h, Rgb(248, 250, 252), 1.0);
    }
    canvas.begin_struct("TH");
    canvas.begin_marked("P", None);
    canvas.text(ctx.left - 20.0, y + row_h * 0.65, &(row_idx + 1).to_string(), &label_style);
    canvas.end_marked();
    canvas.end_struct();

    let mut x = ctx.left;
    for col in ctx.strip.0..=ctx.strip.1 {
        let w = ctx.col_widths[col as usize];
        if w <= 0.0 {
            continue;
        }
        canvas.begin_struct("TD");
        if !ctx.merges.is_covered(row_idx, col) {
            let (span_w, raw_h) = ctx.merges.span_rect(ctx.sheet, row_idx, col, ctx.strip.1, ctx.col_widths, row_h);
            let span_h = raw_h.min((ctx.content_bottom - y).max(row_h));
            let cell = ctx.sheet.cells.get(&crate::address::format(row_idx, col));
            draw_calc_cell(canvas, ctx.fonts, cell, x, y, span_w, span_h, row_h, ctx.grid, ctx.page_idx, pending_links);
        }
        canvas.end_struct();
        x += w;
    }
    canvas.end_struct();
}
