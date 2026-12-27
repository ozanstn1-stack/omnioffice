//! Layout recovery for PDF -> Word conversion.
//!
//! A PDF page is a set of positioned glyphs with no notion of a paragraph, a
//! heading or a list. This module rebuilds that structure from geometry and
//! font names, page by page:
//!
//! 1. glyphs are grouped into words and words into lines by baseline;
//! 2. running headers and footers (the same text in the top or bottom band of
//!    most pages) and bare page numbers are dropped;
//! 3. a simple two-column layout is found from a vertical gutter that splits
//!    most lines, and the left column is read before the right one;
//! 4. lines are merged into paragraphs from line spacing, indentation and
//!    sentence-ending punctuation, joining "exam-" + "ple" across the break;
//! 5. headings (larger or bold-only short lines), bulleted or numbered list
//!    items and simple tables (aligned rows of multi-cell lines) are marked.
//!
//! The result is plain data: pdfcore does not depend on the office model, so
//! the app maps [`RecoveredDocument`] onto its own document type. Text comes
//! from pdfium's character boxes when the engine is available and from the
//! content-stream runs of [`crate::content`] otherwise; the grouping itself
//! ([`recover_pages`]) is pure and works on either.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use lopdf::{Dictionary, Document, ObjectId};
use serde::{Deserialize, Serialize};

use crate::content::TextRunInfo;
use crate::docutil::object_to_f64;
use crate::error::{PdfError, PdfResult};
use crate::textbox::TextChar;

// ---------------------------------------------------------------------------
// Structure
// ---------------------------------------------------------------------------

/// A positioned piece of text: a word from pdfium or a run from the content
/// stream. Coordinates are points from the bottom-left of the page box.
#[derive(Debug, Clone, PartialEq)]
pub struct TextFragment {
    pub text: String,
    /// Left edge.
    pub x: f64,
    /// Advance width.
    pub width: f64,
    /// Baseline (the bottom of the glyph box for pdfium words).
    pub y: f64,
    /// Font size in points.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// The positioned text of one page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    /// 1-based page number.
    pub page: u32,
    pub width: f64,
    pub height: f64,
    pub fragments: Vec<TextFragment>,
}

/// How an ordered list counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumberStyle {
    Decimal,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListKind {
    Bullet,
    Numbered(NumberStyle),
}

/// A list item. The marker is stripped from the block text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    pub kind: ListKind,
    /// Nesting level, 0 for the outermost list.
    pub level: u32,
    /// Number of the first item of the list this item belongs to (1 for bullets).
    pub start: u32,
    /// The marker as printed: "•", "3.", "b)", "(iv)".
    pub marker: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlockKind {
    Paragraph,
    /// Heading level 1-3, ranked by font size across the document.
    Heading(u32),
    ListItem(ListItem),
    /// A simple table recovered from aligned cell rows.
    Table(TableLayout),
}

/// Text with one style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// One recovered table cell: its text with the original styling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCellLayout {
    pub spans: Vec<Span>,
    /// Left edge of the cell in page points, used to size the Word columns.
    #[serde(default)]
    pub x: f64,
}

/// A simple table recovered from consecutive rows of aligned cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableLayout {
    pub rows: Vec<Vec<TableCellLayout>>,
}

/// A paragraph, heading or list item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutBlock {
    pub kind: BlockKind,
    pub spans: Vec<Span>,
    /// Dominant font size in points.
    pub size: f64,
}

impl LayoutBlock {
    pub fn text(&self) -> String {
        spans_text(&self.spans)
    }
}

/// The blocks of one page in reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutPage {
    /// 1-based page number.
    pub page: u32,
    pub width: f64,
    pub height: f64,
    pub blocks: Vec<LayoutBlock>,
}

/// Where the positioned text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSource {
    /// pdfium character boxes: exact glyph geometry.
    Pdfium,
    /// Content-stream runs read with lopdf: exact origins, estimated widths.
    ContentStream,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecoveredDocument {
    pub pages: Vec<LayoutPage>,
    pub source: TextSource,
}

impl RecoveredDocument {
    /// False for a document without a text layer, such as a scan that was
    /// never OCRed.
    pub fn has_text(&self) -> bool {
        self.pages.iter().any(|page| !page.blocks.is_empty())
    }
}

// ---------------------------------------------------------------------------
// Recovery
// ---------------------------------------------------------------------------

/// Rebuilds headings, paragraphs and list items from positioned text.
pub fn recover_pages(pages: &[PageText]) -> Vec<LayoutPage> {
    let mut lines: Vec<Vec<Line>> = pages.iter().map(|page| build_lines(&on_page(page))).collect();
    drop_running_lines(pages, &mut lines);
    let document_body = body_size(lines.iter().flatten());
    let drafts: Vec<Vec<Draft>> = lines
        .into_iter()
        .map(|page_lines| {
            let chars: usize = page_lines.iter().map(Line::chars).sum();
            // A title page or a short last page says little about the body
            // size; fall back to the whole document.
            let body = if chars >= 200 { body_size(page_lines.iter()) } else { document_body };
            let bold: usize = page_lines.iter().filter(|line| line.bold()).map(Line::chars).sum();
            let space = median_space_width(&page_lines);
            page_drafts(&reading_flows(page_lines), body, bold * 2 > chars, space)
        })
        .collect();
    // Heading levels rank the distinct heading sizes of the whole document.
    let mut sizes: Vec<i64> = drafts
        .iter()
        .flatten()
        .filter(|draft| heading_kind(draft) == Some(HeadingKind::Large))
        .map(|draft| size_key(draft.size()))
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    pages
        .iter()
        .zip(drafts)
        .map(|(page, drafts)| LayoutPage {
            page: page.page,
            width: page.width,
            height: page.height,
            blocks: finish_blocks(drafts, &sizes),
        })
        .collect()
}

/// How far past the page box a fragment may start and still be kept.
pub(super) const PAGE_MARGIN: f64 = 72.0;

/// The widest text range the gutter search scans, in page units.
pub(super) const MAX_GUTTER_RANGE: f64 = 10_000.0;

/// The fragments of a page that sit on it (with a margin), without those with
/// coordinates that are not finite. Text placed far outside the page is
/// invisible and would only stretch the layout.
pub(super) fn on_page(page: &PageText) -> Vec<TextFragment> {
    let sane = |value: f64, fallback: f64| if value.is_finite() && value > 0.0 { value } else { fallback };
    let (width, height) = (sane(page.width, 612.0), sane(page.height, 792.0));
    page.fragments
        .iter()
        .filter(|fragment| {
            fragment.x.is_finite()
                && fragment.y.is_finite()
                && fragment.width.is_finite()
                && fragment.size.is_finite()
                && fragment.x >= -PAGE_MARGIN
                && fragment.x <= width + PAGE_MARGIN
                && fragment.y >= -PAGE_MARGIN
                && fragment.y <= height + PAGE_MARGIN
        })
        .cloned()
        .collect()
}

/// One visual line: fragments on a shared baseline, left to right.
#[derive(Debug, Clone)]
pub(super) struct Line {
    pub(super) fragments: Vec<TextFragment>,
    text: String,
    y: f64,
    x0: f64,
    x1: f64,
    pub(super) size: f64,
}

impl Line {
    pub(super) fn new(mut fragments: Vec<TextFragment>) -> Line {
        fragments.sort_by(|a, b| a.x.total_cmp(&b.x));
        let text = spans_text(&assemble([fragments.as_slice()]));
        // The size carrying most characters sets the size and baseline, so a
        // superscript does not move the line.
        let size = dominant_size(fragments.iter().map(|fragment| (fragment.size, fragment.text.chars().count())));
        let y = fragments
            .iter()
            .filter(|fragment| (fragment.size - size).abs() < 0.06)
            .max_by_key(|fragment| fragment.text.chars().count())
            .or(fragments.first())
            .map_or(0.0, |fragment| fragment.y);
        let x0 = fragments.iter().map(|fragment| fragment.x).fold(f64::INFINITY, f64::min);
        let x1 = fragments.iter().map(|fragment| fragment.x + fragment.width).fold(f64::NEG_INFINITY, f64::max);
        Line { fragments, text, y, x0, x1, size }
    }

    pub(super) fn chars(&self) -> usize {
        self.text.chars().filter(|character| !character.is_whitespace()).count()
    }

    pub(super) fn bold(&self) -> bool {
        self.fragments.iter().all(|fragment| fragment.bold)
    }
}

/// Groups fragments into lines by baseline, top of the page first.
pub(super) fn build_lines(fragments: &[TextFragment]) -> Vec<Line> {
    let mut sorted: Vec<&TextFragment> = fragments
        .iter()
        .filter(|fragment| {
            !fragment.text.trim().is_empty()
                && fragment.size > 0.0
                && fragment.x.is_finite()
                && fragment.y.is_finite()
                && fragment.width.is_finite()
        })
        .collect();
    sorted.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    // (reference baseline, reference size, members)
    let mut groups: Vec<(f64, f64, Vec<TextFragment>)> = Vec::new();
    for fragment in sorted {
        if let Some((y, size, members)) = groups.last_mut() {
            if (*y - fragment.y).abs() <= 0.45 * size.max(fragment.size) {
                members.push(fragment.clone());
                // Larger glyphs set the reference, so a superscript that
                // sorted first does not hold the line above its baseline.
                if fragment.size > *size {
                    (*y, *size) = (fragment.y, fragment.size);
                }
                continue;
            }
        }
        groups.push((fragment.y, fragment.size, vec![fragment.clone()]));
    }
    groups.into_iter().map(|(_, _, members)| Line::new(members)).collect()
}

/// The weighted median font size: the size most of the text is set in.
pub(super) fn body_size<'a>(lines: impl Iterator<Item = &'a Line>) -> f64 {
    let mut sizes: Vec<(f64, usize)> =
        lines.map(|line| (line.size, line.chars())).filter(|(_, chars)| *chars > 0).collect();
    sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: usize = sizes.iter().map(|(_, chars)| chars).sum();
    let mut seen = 0;
    for (size, chars) in &sizes {
        seen += chars;
        if seen * 2 >= total {
            return *size;
        }
    }
    12.0
}

pub(super) fn dominant_size(entries: impl Iterator<Item = (f64, usize)>) -> f64 {
    let mut totals: HashMap<i64, usize> = HashMap::new();
    for (size, chars) in entries {
        *totals.entry((size * 10.0).round() as i64).or_default() += chars.max(1);
    }
    totals.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0))).map_or(12.0, |(key, _)| key as f64 / 10.0)
}

pub(super) fn size_key(size: f64) -> i64 {
    (size * 2.0).round() as i64
}

pub(super) fn percentile(values: &mut [f64], rank: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(values[((values.len() - 1) as f64 * rank).round() as usize])
}

#[path = "pdf2doc_extract.rs"]
mod pdf2doc_extract;
#[path = "pdf2doc_tables.rs"]
mod pdf2doc_tables;
#[path = "pdf2doc_writers.rs"]
mod pdf2doc_writers;

pub use pdf2doc_extract::{content_stream_pages, font_style, pdfium_pages, recover_file};
use pdf2doc_tables::{drop_running_lines, median_space_width, reading_flows, table_starts, Column, Flow};
#[cfg(test)]
use pdf2doc_tables::{find_gutter, is_page_number};
use pdf2doc_writers::{
    assemble, finish_blocks, heading_kind, page_drafts, roman_value, spans_text, trim_spans, Draft, HeadingKind,
};
#[cfg(test)]
use pdf2doc_writers::{parse_marker, MarkerKind};

#[cfg(test)]
#[path = "pdf2doc_tests.rs"]
mod tests;
