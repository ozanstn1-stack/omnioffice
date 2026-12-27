//! Content-stream text run extraction and glyph blanking for PDF redaction.

use super::*;

/// One decoded show-text operation and the range it occupies in the page text.
#[derive(Debug, Clone)]
pub(super) struct TextPiece {
    pub(super) operation: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
    /// `Tj` only, so a partial edit does not have to rewrite a `TJ` array.
    pub(super) simple: bool,
}

/// Decodes a page and produces its text with per-operation spans.
pub(super) fn text_pieces(doc: &Document, page_id: ObjectId) -> PdfResult<(Content<Vec<Operation>>, Vec<TextPiece>)> {
    let content = doc
        .get_and_decode_page_content(page_id)
        .map_err(|error| PdfError::CorruptPdf(format!("content stream: {error}")))?;
    let mut pieces: Vec<TextPiece> = Vec::new();
    let mut cursor = 0usize;
    let mut current: Option<Vec<u8>> = None;
    for (index, operation) in content.operations.iter().enumerate() {
        if operation.operator == "Tf" {
            if let Some(Object::Name(name)) = operation.operands.first() {
                current = Some(name.clone());
            }
            continue;
        }
        let operator: &str = operation.operator.as_str();
        let text = match operator {
            "Tj" | "'" | "\"" => literal_text(doc, page_id, &operation.operands, current.as_deref()),
            "TJ" => array_text(doc, page_id, &operation.operands, current.as_deref()),
            _ => None,
        };
        let text = match text {
            Some(value) => value,
            None => continue,
        };
        let length = text.chars().count();
        if length == 0 {
            continue;
        }
        pieces.push(TextPiece {
            operation: index,
            start: cursor,
            end: cursor + length,
            text,
            simple: operator == "Tj",
        });
        cursor += length;
    }
    Ok((content, pieces))
}

/// Decodes one string operand using the current font's encoding.
fn literal_text(doc: &Document, page_id: ObjectId, operands: &[Object], font: Option<&[u8]>) -> Option<String> {
    let raw = operands.iter().find_map(|operand| match operand {
        Object::String(bytes, _) => Some(bytes.clone()),
        _ => None,
    })?;
    Some(decode_with(doc, page_id, font, &raw))
}

/// Decodes a `TJ` array, ignoring the kerning numbers between the strings.
fn array_text(doc: &Document, page_id: ObjectId, operands: &[Object], font: Option<&[u8]>) -> Option<String> {
    let array = operands.iter().find_map(|operand| match operand {
        Object::Array(items) => Some(items.clone()),
        _ => None,
    })?;
    let mut out = String::new();
    for element in &array {
        if let Ok(bytes) = element.as_str() {
            out.push_str(&decode_with(doc, page_id, font, bytes));
        }
    }
    Some(out)
}

/// Font-encoding aware byte-to-text conversion.
///
/// lopdf's `bytes_to_string` covers the simple, differences and ToUnicode
/// cases. The fallbacks are the two it does not: a UTF-16 byte-order mark (what
/// Writer and most producers emit for non-WinAnsi text) and a raw byte font
/// with no declared encoding.
pub(super) fn decode_with(doc: &Document, page_id: ObjectId, font: Option<&[u8]>, raw: &[u8]) -> String {
    if let Some(name) = font {
        let fonts = doc.get_page_fonts(page_id).ok();
        if let Some(fonts) = fonts {
            if let Some(dictionary) = fonts.get(name) {
                if let Ok(encoding) = dictionary.get_font_encoding(doc) {
                    if let Ok(text) = encoding.bytes_to_string(raw) {
                        if !text.contains('\u{fffd}') {
                            return text;
                        }
                    }
                }
            }
        }
    }
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        return decode_utf16(raw, u16::from_be_bytes);
    }
    if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        return decode_utf16(raw, u16::from_le_bytes);
    }
    raw.iter().map(|byte| *byte as char).collect()
}

fn decode_utf16(raw: &[u8], pair: fn([u8; 2]) -> u16) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(raw.len() / 2);
    let mut index = 2;
    while index + 1 < raw.len() {
        units.push(pair([raw[index], raw[index + 1]]));
        index += 2;
    }
    String::from_utf16_lossy(&units)
}

/// Replaces the characters of a `Tj` operand covered by `[from, to)`.
///
/// Keeping the glyph count preserves the horizontal advance of everything after
/// it on the same line, so the paragraph does not reflow - but the original
/// characters are gone from the file, which is the point.
pub(super) fn blank_range(
    doc: &Document,
    page_id: ObjectId,
    operands: &[Object],
    font: Option<&[u8]>,
    from: usize,
    to: usize,
) -> Vec<Object> {
    let raw = match operands.iter().find_map(|operand| match operand {
        Object::String(bytes, _) => Some(bytes.clone()),
        _ => None,
    }) {
        Some(bytes) => bytes,
        None => return operands.to_vec(),
    };
    let text = decode_with(doc, page_id, font, &raw);
    let characters: Vec<char> = text.chars().collect();
    if from >= characters.len() {
        return operands.to_vec();
    }
    let end = to.min(characters.len());
    let mut replacement: String = characters[..from].iter().collect();
    for _ in from..end {
        replacement.push(' ');
    }
    replacement.extend(characters[end..].iter());
    let mut out = operands.to_vec();
    for slot in out.iter_mut() {
        if let Object::String(_, format) = slot {
            // Keep the original string format so a literal `(...)` string does
            // not turn into a hex string; the replacement is printable ASCII.
            *slot = Object::String(replacement.clone().into_bytes(), *format);
            break;
        }
    }
    out
}

/// Finds `needle` in `haystack`, retrying with whitespace squeezed out.
///
/// pdfium and lopdf disagree about how much space sits between two glyphs often
/// enough that an exact match alone would report false negatives.
pub(super) fn locate(haystack: &str, needle: &str) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    if let Some(position) = haystack.find(needle) {
        return Some((position, position + needle.len()));
    }
    let target: String = needle.chars().filter(|c| !c.is_whitespace()).collect();
    if target.is_empty() {
        return None;
    }
    let mut collapsed = String::new();
    let mut offsets: Vec<usize> = Vec::new();
    for (index, character) in haystack.char_indices() {
        if character.is_whitespace() {
            continue;
        }
        collapsed.push(character);
        offsets.push(index);
    }
    let position = collapsed.find(&target)?;
    let start = *offsets.get(position)?;
    let last = position + target.chars().count().saturating_sub(1);
    let end = match offsets.get(last) {
        Some(byte) => {
            let width = haystack[*byte..].chars().next().map(char::len_utf8).unwrap_or(1);
            *byte + width
        }
        None => haystack.len(),
    };
    Some((start, end))
}

// ---------------------------------------------------------------------------
