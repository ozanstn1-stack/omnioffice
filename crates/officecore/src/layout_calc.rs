//! Calc spreadsheet PDF layout and tagged-PDF table export.

use crate::layout_calc_style::{
    draw_sheet_row, page_metrics, parse_print_area, parse_repeat_rows, resolve_internal_sheet_links, MergeLayout,
};
use crate::model::{Sheet, Workbook};
use crate::pdfcanvas::{write_pdf_with_outlines, BuiltPage, Canvas, FontSet, Rgb, TextStyle};
use crate::pdfoutline::OutlineItem;
use std::collections::HashMap;

fn column_width_px(sheet: &Sheet, column: u32) -> f64 {
    sheet.col_widths.get(&column).copied().unwrap_or(96.0)
}

fn row_height_px(sheet: &Sheet, row: u32) -> f64 {
    sheet.row_heights.get(&row).copied().unwrap_or(22.0)
}

pub(crate) fn truncate_to_width(fonts: &FontSet, text: &str, style: &TextStyle, width: f64) -> String {
    if fonts.pick(style.bold).advance_pt(text, style.size_pt) <= width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{out}{ch}");
        if fonts.pick(style.bold).advance_pt(&candidate, style.size_pt) > width - 8.0 {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// Renders a workbook: each sheet becomes landscape/configured pages with outlines, links & styling.
pub fn workbook_to_pdf(workbook: &Workbook, sheet_limit: usize) -> Vec<u8> {
    let fonts = FontSet::new();
    let mut pages: Vec<BuiltPage> = Vec::new();
    let mut outlines: Vec<OutlineItem> = Vec::new();
    let mut sheet_pages: HashMap<String, usize> = HashMap::new();
    let mut pending_links: Vec<(usize, f64, f64, f64, f64, String)> = Vec::new();
    for sheet in workbook.sheets.iter().take(sheet_limit.max(1)) {
        let start_page = pages.len();
        sheet_pages.entry(sheet.name.clone()).or_insert(start_page);
        let sheet_built = render_sheet(&fonts, sheet, workbook, start_page, &mut pending_links);
        let sheet_end = start_page + sheet_built.len();
        outlines.push(OutlineItem { title: sheet.name.clone(), page_index: start_page, y_pt: 0.0, depth: 0 });
        pages.extend(sheet_built);
        let chart_built = crate::layout_calc_charts::render_sheet_charts(&fonts, sheet, workbook, pages.len());
        if !chart_built.is_empty() {
            outlines.push(OutlineItem {
                title: format!("{} — Charts", sheet.name),
                page_index: sheet_end,
                y_pt: 0.0,
                depth: 1,
            });
            pages.extend(chart_built);
        }
    }
    if pages.is_empty() {
        let mut canvas = Canvas::new(842.0, 595.0, &fonts);
        canvas.begin_marked("P", None);
        canvas.text(40.0, 60.0, "Empty workbook", &TextStyle { size_pt: 16.0, ..Default::default() });
        canvas.end_marked();
        pages.push(canvas.finish());
    }
    resolve_internal_sheet_links(&mut pages, &sheet_pages, pending_links);
    write_pdf_with_outlines(&pages, &fonts, &workbook.title, "tr-TR", &outlines)
}

fn render_sheet(
    fonts: &FontSet,
    sheet: &Sheet,
    workbook: &Workbook,
    base_page_idx: usize,
    pending_links: &mut Vec<(usize, f64, f64, f64, f64, String)>,
) -> Vec<BuiltPage> {
    let m = page_metrics(&sheet.print);
    let (mut min_row, mut min_col, mut max_row, mut max_col) = (0u32, 0u32, 0u32, 0u32);
    if let Some((r1, c1, r2, c2)) = parse_print_area(&sheet.print) {
        (min_row, min_col, max_row, max_col) = (r1, c1, r2.min(2_000), c2.min(60));
    } else {
        for address in sheet.cells.keys() {
            if let Some((row, col)) = crate::address::parse(address) {
                max_row = max_row.max(row);
                max_col = max_col.max(col);
            }
        }
        max_row = max_row.min(2_000);
        max_col = max_col.min(60);
    }

    let col_widths: Vec<f64> = (0..=max_col).map(|col| column_width_px(sheet, col).min(220.0)).collect();
    let available_width = (m.width - m.margin_left - m.margin_right).max(120.0);
    let mut strips: Vec<(u32, u32)> = Vec::new();
    let (mut start, mut width) = (min_col, 0.0);
    for col in min_col..=max_col {
        let cw = col_widths[col as usize];
        if width + cw > available_width && col > start {
            strips.push((start, col - 1));
            start = col;
            width = 0.0;
        }
        width += cw;
    }
    strips.push((start, max_col));

    let merges = MergeLayout::from_sheet(sheet);
    let repeat_rows = parse_repeat_rows(&sheet.print);
    let grid = sheet.show_gridlines || sheet.print.print_gridlines;
    let title_style = TextStyle { size_pt: 13.0, bold: true, ..Default::default() };
    let small = TextStyle { size_pt: 8.5, color: Rgb(90, 100, 115), ..Default::default() };
    let header_style = TextStyle { size_pt: 8.5, bold: true, color: Rgb(60, 70, 85), ..Default::default() };

    let mut pages = Vec::new();
    for strip in strips {
        let strip_width: f64 = (strip.0..=strip.1).map(|c| col_widths[c as usize]).sum();
        let mut row = min_row;
        loop {
            let page_idx = base_page_idx + pages.len();
            let mut canvas = Canvas::new(m.width, m.height, fonts);
            canvas.begin_pagination_artifact("Header");
            canvas.text(m.margin_left, m.margin_top + 12.0, &sheet.name, &title_style);
            let sub = format!(
                "{} | columns {}-{}",
                workbook.title,
                crate::address::column_name(strip.0),
                crate::address::column_name(strip.1)
            );
            canvas.text(m.margin_left, m.margin_top + 26.0, &sub, &small);
            canvas.end_artifact();

            canvas.begin_struct("Table");
            canvas.begin_struct("TR");
            let mut x = m.margin_left;
            canvas.fill_rect(m.margin_left, m.content_top - 14.0, strip_width, 14.0, Rgb(241, 245, 249), 1.0);
            for col in strip.0..=strip.1 {
                let cw = col_widths[col as usize];
                if cw > 0.0 {
                    canvas.begin_struct("TH");
                    canvas.begin_marked("P", None);
                    canvas.text(x + 3.0, m.content_top - 3.0, &crate::address::column_name(col), &header_style);
                    canvas.end_marked();
                    canvas.end_struct();
                }
                x += cw;
            }
            canvas.end_struct();

            let mut y = m.content_top;
            let row_ctx = crate::layout_calc_style::CalcRowCtx {
                fonts,
                sheet,
                merges: &merges,
                col_widths: &col_widths,
                strip,
                strip_width,
                left: m.margin_left,
                content_bottom: m.content_bottom,
                grid,
                page_idx,
            };
            if let Some((rep_start, rep_end)) = repeat_rows {
                if row > rep_end {
                    for rep in rep_start..=rep_end {
                        let rh = row_height_px(sheet, rep);
                        if rh > 0.0 && y + rh <= m.content_bottom - 30.0 {
                            draw_sheet_row(&mut canvas, &row_ctx, rep, y, rh, pending_links);
                            y += rh;
                        }
                    }
                }
            }
            let mut last_row = row;
            while last_row <= max_row {
                let rh = row_height_px(sheet, last_row);
                if rh <= 0.0 {
                    last_row += 1;
                    continue;
                }
                if y + rh > m.content_bottom {
                    break;
                }
                draw_sheet_row(&mut canvas, &row_ctx, last_row, y, rh, pending_links);
                y += rh;
                last_row += 1;
            }
            canvas.end_struct();

            canvas.begin_pagination_artifact("Footer");
            canvas.text(
                m.width - m.margin_right - 60.0,
                m.height - m.margin_bottom,
                &format!("Page {}", pages.len() + 1),
                &small,
            );
            canvas.end_artifact();
            pages.push(canvas.finish());
            if last_row > max_row || last_row == row {
                break;
            }
            row = last_row;
        }
    }
    pages
}
