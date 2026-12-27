//! Text extraction backends (pdfium character boxes and lopdf content streams) for [`super`].

use super::*;

// ---------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------

/// Recovers the block structure of every page of a PDF.
///
/// pdfium is preferred because it places every glyph exactly. When the engine
/// is missing or cannot open the file, the content streams are read with lopdf
/// instead, which also reports password problems precisely.
pub fn recover_file(path: &Path, password: Option<&str>) -> PdfResult<RecoveredDocument> {
    if crate::render::is_available() {
        if let Ok(pages) = pdfium_pages(path, password) {
            return Ok(RecoveredDocument { pages: recover_pages(&pages), source: TextSource::Pdfium });
        }
    }
    let pages = content_stream_pages(path, password)?;
    Ok(RecoveredDocument { pages: recover_pages(&pages), source: TextSource::ContentStream })
}

/// The words of every page, from pdfium's character boxes.
pub fn pdfium_pages(path: &Path, password: Option<&str>) -> PdfResult<Vec<PageText>> {
    let pdfium = crate::render::pdfium_instance()?;
    let document =
        pdfium.load_pdf_from_file(path, password).map_err(|error| PdfError::InvalidPdf(format!("pdfium: {error}")))?;
    let mut out = Vec::new();
    for (index, page) in document.pages().iter().enumerate() {
        let number = index as u32 + 1;
        let (left, bottom, width, height) = match page.boundaries().media() {
            Ok(media) => (
                media.bounds.left().value as f64,
                media.bounds.bottom().value as f64,
                media.bounds.width().value as f64,
                media.bounds.height().value as f64,
            ),
            Err(_) => (0.0, 0.0, page.width().value as f64, page.height().value as f64),
        };
        let chars = crate::textbox::read_page_chars(&page, number);
        out.push(PageText { page: number, width, height, fragments: words_from_chars(&chars.chars, left, bottom) });
    }
    Ok(out)
}

/// Groups pdfium characters into styled words.
///
/// pdfium already orders the characters for reading and inserts generated
/// spaces and line breaks; a word also ends where the style or the baseline
/// changes or where the next glyph does not follow the previous one.
fn words_from_chars(chars: &[TextChar], left: f64, bottom: f64) -> Vec<TextFragment> {
    let mut out = Vec::new();
    let mut current: Option<TextFragment> = None;
    for entry in chars {
        // pdfium reports a line-end hyphen as a special character.
        let character = if entry.hyphen { Some('-') } else { entry.as_char() };
        let character = character.filter(|value| {
            !entry.generated
                && !value.is_whitespace()
                && !value.is_control()
                && !matches!(value, '\u{fffd}' | '\u{fffe}')
        });
        let rect = entry.box_rect;
        let Some(character) = character.filter(|_| rect.width() > 0.0 || rect.height() > 0.0) else {
            out.extend(current.take());
            continue;
        };
        let size = if entry.font_size_pt > 0.0 { entry.font_size_pt } else { rect.height() };
        let (bold, italic) = font_style(&entry.font_name);
        let (x, right, y) = (rect.left - left, rect.right - left, rect.bottom - bottom);
        if let Some(word) = current.as_mut() {
            let end = word.x + word.width;
            let continues = word.bold == bold
                && word.italic == italic
                && (word.size - size).abs() <= 0.5
                && (word.y - y).abs() <= 0.3 * size.max(word.size)
                && x >= end - 0.3 * size
                && x - end <= 0.25 * size;
            if continues {
                word.text.push(character);
                word.width = word.width.max(right - word.x);
                continue;
            }
        }
        out.extend(current.take());
        current = Some(TextFragment { text: character.to_string(), x, width: right - x, y, size, bold, italic });
    }
    out.extend(current);
    out
}

/// Bold and italic as the font name spells them: "Arial-BoldMT",
/// "Times-Italic", "Helvetica-BoldOblique", TeX's "CMBX10" and "CMTI10".
pub fn font_style(name: &str) -> (bool, bool) {
    // Subset fonts carry a six-letter tag: "ABCDEF+Calibri-Bold".
    let base = match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 => rest,
        _ => name,
    };
    let lower = base.to_ascii_lowercase();
    let bold = ["bold", "black", "heavy", "demibold"].iter().any(|key| lower.contains(key))
        || lower.ends_with("demi")
        || lower.starts_with("cmbx");
    let italic = ["italic", "oblique", "slanted", "kursiv"].iter().any(|key| lower.contains(key))
        || lower.ends_with("-it")
        || lower.ends_with("boldit")
        || lower.starts_with("cmti")
        || lower.starts_with("cmsl");
    (bold, italic)
}

/// The text runs of every page, read from the content streams with lopdf.
pub fn content_stream_pages(path: &Path, password: Option<&str>) -> PdfResult<Vec<PageText>> {
    let doc = crate::docutil::load_document(path, password)?;
    let mut out = Vec::new();
    let mut fonts = crate::content::FontCache::new(&doc);
    for (number, page_id) in doc.get_pages() {
        let [left, bottom, right, top] = media_box(&doc, page_id).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        // A page whose content cannot be decoded contributes no text rather
        // than failing the whole conversion.
        let runs = crate::content::page_text_runs(&doc, &mut fonts, number, page_id).unwrap_or_default();
        let fragments = run_fragments(&runs, &font_table(&doc, page_id), left, bottom);
        out.push(PageText { page: number, width: right - left, height: top - bottom, fragments });
    }
    Ok(out)
}

/// Turns content-stream runs into fragments with measured widths.
///
/// [`crate::content`] places a run that follows another without a text
/// positioning operator at a rough estimate of the previous run's end; such a
/// chained run is moved to the measured end instead, so the gap between the
/// two is not mistaken for a space.
fn run_fragments(
    runs: &[TextRunInfo],
    fonts: &HashMap<Vec<u8>, FontMetrics>,
    left: f64,
    bottom: f64,
) -> Vec<TextFragment> {
    let mut out = Vec::new();
    // Origin and estimated advance of the previous run, and its measured end.
    let mut previous: Option<(f64, f64, f64, f64)> = None;
    for run in runs {
        let size = run.font_size_pt.abs();
        let metrics = run.font.as_deref().and_then(|name| fonts.get(name.as_bytes()));
        let measure = |text: &str| match metrics {
            Some(metrics) => metrics.width(text, size),
            None => crate::numbering::helvetica_text_width(text, size),
        };
        let chained = previous.is_some_and(|(x, y, advance, _)| {
            (run.y - y).abs() < 0.01 && (run.x - (x + advance)).abs() < 0.01 && advance > 0.0
        });
        let start = match previous {
            Some((.., end)) if chained => end,
            _ => run.x,
        };
        previous = Some((run.x, run.y, run.text.chars().count() as f64 * size * 0.5, start + measure(&run.text)));
        let trimmed = run.text.trim();
        if trimmed.is_empty() || size <= 0.0 {
            continue;
        }
        let lead = &run.text[..run.text.len() - run.text.trim_start().len()];
        let (bold, italic) = metrics.map(|metrics| font_style(&metrics.base_font)).unwrap_or((false, false));
        out.push(TextFragment {
            text: trimmed.to_string(),
            x: start + measure(lead) - left,
            width: measure(trimmed),
            y: run.y - bottom,
            size,
            bold,
            italic,
        });
    }
    out
}

/// Advance widths of one font resource, enough to place the end of a run.
#[derive(Debug, Clone, Default)]
struct FontMetrics {
    base_font: String,
    first_char: u32,
    /// Glyph widths in thousandths of an em, from `/Widths`.
    widths: Vec<f64>,
    /// Width for codes outside the table: the average of the table.
    fallback: f64,
}

impl FontMetrics {
    fn width(&self, text: &str, size: f64) -> f64 {
        // Standard fonts often come without a width table; Helvetica's
        // metrics are a fair estimate for any proportional face.
        if self.widths.is_empty() {
            return crate::numbering::helvetica_text_width(text, size);
        }
        let total: f64 = text
            .chars()
            .map(|character| {
                (character as u32)
                    .checked_sub(self.first_char)
                    .and_then(|index| self.widths.get(index as usize))
                    .copied()
                    .filter(|width| *width > 0.0)
                    .unwrap_or(self.fallback)
            })
            .sum();
        total * size / 1000.0
    }
}

fn font_table(doc: &Document, page_id: ObjectId) -> HashMap<Vec<u8>, FontMetrics> {
    let Ok(fonts) = doc.get_page_fonts(page_id) else { return HashMap::new() };
    fonts.into_iter().map(|(name, font)| (name, font_metrics(doc, font))).collect()
}

fn font_metrics(doc: &Document, font: &Dictionary) -> FontMetrics {
    let resolve = |key: &[u8]| font.get(key).ok().and_then(|value| doc.dereference(value).ok()).map(|(_, value)| value);
    let base_font = resolve(b"BaseFont")
        .and_then(|value| value.as_name().ok())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .unwrap_or_default();
    let first_char = resolve(b"FirstChar").and_then(object_to_f64).unwrap_or(0.0).max(0.0) as u32;
    let widths: Vec<f64> = resolve(b"Widths")
        .and_then(|value| value.as_array().ok())
        .map(|items| {
            items
                .iter()
                .map(|item| doc.dereference(item).ok().and_then(|(_, value)| object_to_f64(value)).unwrap_or(0.0))
                .collect()
        })
        .unwrap_or_default();
    let used: Vec<f64> = widths.iter().copied().filter(|width| *width > 0.0).collect();
    let fallback = if used.is_empty() { 500.0 } else { used.iter().sum::<f64>() / used.len() as f64 };
    FontMetrics { base_font, first_char, widths, fallback }
}

/// The page's MediaBox, inherited from the page tree when the page has none.
fn media_box(doc: &Document, page_id: ObjectId) -> Option<[f64; 4]> {
    let mut node = doc.get_dictionary(page_id).ok()?;
    for _ in 0..32 {
        if let Ok(value) = node.get(b"MediaBox") {
            let (_, value) = doc.dereference(value).ok()?;
            let numbers: Vec<f64> = value
                .as_array()
                .ok()?
                .iter()
                .filter_map(|item| doc.dereference(item).ok().and_then(|(_, value)| object_to_f64(value)))
                .collect();
            let [x0, y0, x1, y1] = numbers[..] else { return None };
            return Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]);
        }
        let parent = node.get(b"Parent").ok()?.as_reference().ok()?;
        node = doc.get_dictionary(parent).ok()?;
    }
    None
}
