//! Real PDF redaction.
//!
//! Drawing a black rectangle over a name is not redaction: the text stays in the
//! content stream, stays selectable, and comes back out of every text extractor.
//! This module removes the glyphs.
//!
//! How, and why this way:
//!
//! 1. pdfium reports a box and a Unicode value for every character on a page.
//! 2. lopdf decodes the page's content stream into operations, and the walk
//!    below turns each `Tj`/`TJ` operand back into the text a reader would show,
//!    using the same font-encoding path lopdf's own `replace_text` uses.
//! 3. A redaction rectangle selects a character range in step 1; the matching
//!    range in step 2 identifies the show-text operations to rewrite.
//! 4. A fully covered run is dropped. A partially covered one has the covered
//!    characters replaced with spaces in the same encoding, so the rest of the
//!    line keeps its spacing while the original glyphs are gone from the file.
//!
//! When a rectangle cannot be matched, the report says so instead of implying
//! the text is hidden. A redaction that quietly fails is worse than one that
//! admits it did not work.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use crate::docutil::{self, OverwritePolicy};
use crate::error::{PdfError, PdfResult};
use crate::progress::{CancelToken, ProgressCallback, ProgressReporter};
use crate::textbox::{self, CharBox, PageChars};

/// A rectangle to redact, in PDF page space (origin bottom-left, points).
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RedactionArea {
    /// 1-based page number.
    pub page: u32,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub left: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub bottom: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub right: f64,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub top: f64,
}

impl RedactionArea {
    pub fn rect(&self) -> CharBox {
        CharBox { left: self.left, bottom: self.bottom, right: self.right, top: self.top }
    }
}

/// How aggressively images under a redaction area are handled.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ImageRedaction {
    /// Paint over the area. The pixels - and any text baked into a scan - are
    /// still in the file, so this is concealment, not redaction.
    #[default]
    Obscure,
    /// Replace any image the page carries with a solid black image of the same
    /// dimensions. The pixels are genuinely gone. The rest of the page is not
    /// re-rendered, so a redacted scan shows a black block where the image was.
    RemovePixels,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RedactionOptions {
    /// `#RRGGBB` fill drawn over the redacted area.
    pub fill: String,
    pub images: ImageRedaction,
    /// Points of padding added around each area so anti-aliased glyph edges
    /// cannot leave a readable sliver.
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub padding_pt: f64,
    /// Drop the document's metadata, which often names the redacted party.
    pub remove_metadata: bool,
}

impl Default for RedactionOptions {
    fn default() -> Self {
        Self { fill: "#000000".into(), images: ImageRedaction::Obscure, padding_pt: 0.5, remove_metadata: true }
    }
}

/// The three-valued outcome of redaction verification. A boolean was not
/// enough: "the check ran" and "the check passed" are different statements, and
/// conflating them let a leak look like a success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RedactionVerification {
    /// The output was re-opened, the affected pages were re-extracted and none
    /// of the selected text remains.
    Removed,
    /// The check ran and still found selected text (or could not cover every
    /// affected page). The output must not be treated as safe.
    PossiblyPresent,
    /// The check could not run (no pdfium, or no extractable text layer on any
    /// affected page). Nothing is claimed either way.
    NotVerified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionReport {
    pub output: String,
    pub text_runs_removed: u32,
    pub characters_removed: u32,
    pub images_removed: u32,
    /// Areas where no text was found and so nothing was removed.
    pub unmatched_areas: u32,
    /// Notes the user must read, including any area to check by hand.
    pub warnings: Vec<String>,
    /// Three-valued verification outcome. Prefer this over `verified`.
    pub verification: RedactionVerification,
    /// True only when [`RedactionVerification::Removed`] holds: the output was
    /// re-opened, re-extracted and shown to be clean. Kept for compatibility.
    pub verified: bool,
    /// Masked samples of pre-redaction words that are still extractable from
    /// the output. Short samples only: the report must not restart the leak.
    pub remaining_matches: Vec<String>,
    /// Plain-language explanation of what verification did, or why it could
    /// not run.
    pub verification_message: String,
}

#[path = "redact_detect.rs"]
mod redact_detect;
pub use redact_detect::*;

#[path = "redact_text.rs"]
mod redact_text;
#[cfg(test)]
use redact_detect::same_line;
#[cfg(test)]
use redact_text::decode_with;
use redact_text::{blank_range, locate, text_pieces};

// The operation
// ---------------------------------------------------------------------------

/// Applies redaction areas to a PDF and reports exactly what was removed.
pub fn redact_pdf(
    input: &Path,
    output: &Path,
    areas: &[RedactionArea],
    options: &RedactionOptions,
    policy: OverwritePolicy,
    password: Option<&str>,
    progress: &ProgressCallback,
    cancel: &CancelToken,
) -> PdfResult<RedactionReport> {
    let target = docutil::resolve_output_path(output, policy)?;
    let mut doc = docutil::load_document(input, password)?;
    docutil::materialize_all_pages(&mut doc)?;
    let reporter = ProgressReporter::new(progress);
    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    if page_ids.is_empty() {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }

    let mut warnings: Vec<String> = Vec::new();
    let mut text_runs_removed = 0u32;
    let mut characters_removed = 0u32;
    let mut images_removed = 0u32;
    let mut unmatched_areas = 0u32;
    // The words that sat under a redaction area before the edit, kept for the
    // verification pass against the written output.
    let mut verification_words: Vec<(u32, String)> = Vec::new();

    // One geometry pass over the document, so every page's character boxes come
    // from a single parse rather than one parse per page.
    let mut wanted: Vec<u32> = areas.iter().map(|area| area.page).collect();
    wanted.sort_unstable();
    wanted.dedup();
    wanted.retain(|page| *page >= 1 && *page <= page_ids.len() as u32);
    let geometry: BTreeMap<u32, PageChars> = if wanted.is_empty() {
        BTreeMap::new()
    } else {
        let total = wanted.len() as u64;
        let (pages, truncated) = textbox::page_chars(input, password, &wanted, 400, cancel, &|page, _| {
            reporter.emit_step("redact.geometry", page as u64, total);
        })?;
        if truncated > 0 {
            warnings.push(format!("{truncated} page(s) were not analysed; check them by hand."));
        }
        pages
    };

    for (index, page_id) in page_ids.iter().enumerate() {
        cancel.check()?;
        let page_number = index as u32 + 1;
        reporter.emit_step("redact.page", page_number as u64, page_ids.len() as u64);
        let page_areas: Vec<RedactionArea> = areas.iter().filter(|area| area.page == page_number).copied().collect();
        if page_areas.is_empty() {
            continue;
        }
        let (mut content, pieces) = text_pieces(&doc, *page_id)?;
        let page_text: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
        let page_chars = geometry.get(&page_number);

        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for area in &page_areas {
            let padded = area.rect().padded(options.padding_pt);
            if let Some(chars) = page_chars {
                for word in chars.words() {
                    let text = word.text.trim();
                    if !text.is_empty() && word.box_rect.overlaps(&padded) {
                        verification_words.push((page_number, text.to_string()));
                    }
                }
            }
            let needle = page_chars.and_then(|chars| {
                let (start, end) = chars.indices_in(&padded)?;
                let slice: String = chars
                    .chars
                    .iter()
                    .skip(start)
                    .take(end.saturating_sub(start))
                    .filter_map(|entry| entry.as_char())
                    .collect();
                if slice.trim().is_empty() {
                    None
                } else {
                    Some(slice)
                }
            });
            match needle {
                Some(needle) => match locate(&page_text, &needle) {
                    Some((from, to)) => ranges.push((from, to)),
                    None => {
                        unmatched_areas += 1;
                        warnings.push(format!(
                            "Page {page_number}: the text under the selected area was not found in the content stream, so nothing was removed there. Check the result."
                        ));
                    }
                },
                None => {
                    unmatched_areas += 1;
                    let has_text = page_chars
                        .map(|chars| chars.chars.iter().any(|entry| entry.box_rect.overlaps(&padded)))
                        .unwrap_or(false);
                    if !has_text && options.images == ImageRedaction::Obscure {
                        warnings.push(format!(
                            "Page {page_number}: the selected area holds no text. It has been covered, but the pixels are still in the file - use image removal for a scan."
                        ));
                    }
                }
            }
        }

        let mut edits: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for piece in &pieces {
            for (from, to) in &ranges {
                let start = (*from).max(piece.start);
                let end = (*to).min(piece.end);
                if start >= end {
                    continue;
                }
                let local_start = start - piece.start;
                let local_end = end - piece.start;
                let slot = edits.entry(piece.operation).or_insert((usize::MAX, 0));
                slot.0 = slot.0.min(local_start);
                slot.1 = slot.1.max(local_end);
                characters_removed += (local_end - local_start) as u32;
            }
        }

        if !edits.is_empty() {
            let mut current_font: Option<Vec<u8>> = None;
            let mut drop: Vec<usize> = Vec::new();
            for (position, operation) in content.operations.iter_mut().enumerate() {
                if operation.operator == "Tf" {
                    if let Some(Object::Name(name)) = operation.operands.first() {
                        current_font = Some(name.clone());
                    }
                }
                let (from, to) = match edits.get(&position) {
                    Some(&range) => range,
                    None => continue,
                };
                let piece = pieces.iter().find(|candidate| candidate.operation == position);
                let length = piece.map(|entry| entry.text.chars().count()).unwrap_or_else(|| to.saturating_sub(from));
                if from == 0 && to >= length {
                    // The whole run is inside the area: remove the operation.
                    drop.push(position);
                    text_runs_removed += 1;
                } else if piece.map(|entry| entry.simple).unwrap_or(false) {
                    operation.operands =
                        blank_range(&doc, *page_id, &operation.operands, current_font.as_deref(), from, to);
                } else {
                    // A `TJ` array cannot be partially blanked without changing
                    // its kerning, so the run goes entirely and the box covers
                    // the gap.
                    drop.push(position);
                    text_runs_removed += 1;
                }
            }
            if !drop.is_empty() {
                let mut position = 0usize;
                content.operations.retain(|_| {
                    let keep = !drop.contains(&position);
                    position += 1;
                    keep
                });
            }
            let encoded =
                content.encode().map_err(|error| PdfError::ProcessingFailed(format!("encode content: {error}")))?;
            doc.change_page_content(*page_id, encoded)
                .map_err(|error| PdfError::ProcessingFailed(format!("write content: {error}")))?;
        }

        if options.images == ImageRedaction::RemovePixels {
            images_removed += replace_images_on_page(&mut doc, *page_id)?;
        }
        paint_boxes(&mut doc, *page_id, &page_areas, &options.fill)?;
    }

    if options.remove_metadata {
        strip_metadata(&mut doc);
    }

    docutil::save_document(&mut doc, &target, true)?;

    // Verification happens on the written file, not on the in-memory model:
    // the question is what a reader can extract from what was actually saved.
    let affected_pages: Vec<u32> = verification_words.iter().map(|(page, _)| *page).collect();
    let (verification, verified, remaining_matches, verification_message) =
        verify_redaction(&target, &verification_words, &affected_pages, &geometry);
    if !remaining_matches.is_empty() {
        warnings.push(format!(
            "Verification found {} redacted value(s) that can still be extracted from the output.",
            remaining_matches.len()
        ));
    }
    if verification == RedactionVerification::PossiblyPresent {
        warnings.push("The output is not safe to share until the flagged values are removed.".to_string());
    }

    Ok(RedactionReport {
        output: target.to_string_lossy().to_string(),
        text_runs_removed,
        characters_removed,
        images_removed,
        unmatched_areas,
        warnings,
        verification,
        verified,
        remaining_matches,
        verification_message,
    })
}

/// Re-opens the written output and checks that none of the words that sat
/// under a redaction area can still be extracted.
///
/// Returns a three-valued [`RedactionVerification`]. `Removed` is only returned
/// when every affected page was re-extracted and none of the selected text
/// remains; a leak or an uncovered page yields `PossiblyPresent`; a check that
/// could not run at all yields `NotVerified`. The report must never imply a
/// verification that did not happen or a success that is not true.
fn verify_redaction(
    output: &Path,
    words: &[(u32, String)],
    affected_pages: &[u32],
    geometry: &BTreeMap<u32, PageChars>,
) -> (RedactionVerification, bool, Vec<String>, String) {
    if !crate::render::is_available() {
        return (
            RedactionVerification::NotVerified,
            false,
            Vec::new(),
            "Verification skipped: pdfium is not available.".to_string(),
        );
    }
    let mut pages: Vec<u32> = affected_pages.to_vec();
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return (
            RedactionVerification::NotVerified,
            false,
            Vec::new(),
            "Verification skipped: no text areas were redacted.".to_string(),
        );
    }

    let mut remaining: Vec<String> = Vec::new();
    let mut checked_pages: Vec<u32> = Vec::new();
    let mut skipped_pages: Vec<u32> = Vec::new();
    for page in &pages {
        let has_text_layer = geometry.get(page).map(|chars| !chars.chars.is_empty()).unwrap_or(false);
        let text = if has_text_layer { crate::render::extract_page_text(output, None, *page).ok() } else { None };
        let Some(text) = text else {
            skipped_pages.push(*page);
            continue;
        };
        checked_pages.push(*page);
        for (_, word) in words.iter().filter(|(word_page, _)| word_page == page) {
            if locate(&text, word).is_some() {
                remaining.push(mask_sample(word));
            }
        }
    }
    remaining.sort();
    remaining.dedup();

    if checked_pages.is_empty() {
        return (
            RedactionVerification::NotVerified,
            false,
            remaining,
            format!("Verification skipped: page(s) {} carry no extractable text layer.", join_pages(&skipped_pages)),
        );
    }
    // A leak on any checked page is the strongest signal: report it even when
    // some pages could not be checked.
    if !remaining.is_empty() {
        let message = format!(
            "Verification found {} selected value(s) still extractable; the output is not safe to share.",
            remaining.len()
        );
        return (RedactionVerification::PossiblyPresent, false, remaining, message);
    }
    if !skipped_pages.is_empty() {
        return (
            RedactionVerification::PossiblyPresent,
            false,
            remaining,
            format!(
                "Verification ran on page(s) {}; page(s) {} have no text layer and were skipped, so removal could not be confirmed there.",
                join_pages(&checked_pages),
                join_pages(&skipped_pages)
            ),
        );
    }
    (
        RedactionVerification::Removed,
        true,
        remaining,
        format!(
            "Verification passed: page(s) {} were re-extracted and none of the selected text remains.",
            join_pages(&checked_pages)
        ),
    )
}

fn join_pages(pages: &[u32]) -> String {
    pages.iter().map(|page| page.to_string()).collect::<Vec<_>>().join(", ")
}

/// Masks the middle of a sample so the report can name what leaked without
/// reproducing it. At most eight characters are ever shown.
fn mask_sample(value: &str) -> String {
    let characters: Vec<char> = value.chars().collect();
    if characters.len() <= 2 {
        return "*".repeat(characters.len().max(1));
    }
    let show = characters.len().min(8);
    let head = if show > 5 { 3 } else { 1 };
    let tail = if show > 5 { 3 } else { 1 };
    let mut out = String::with_capacity(show);
    out.extend(characters.iter().take(head));
    for _ in 0..show.saturating_sub(head + tail) {
        out.push('*');
    }
    out.extend(characters.iter().skip(characters.len() - tail));
    out
}

/// Paints the opaque boxes over the removed content.
fn paint_boxes(doc: &mut Document, page_id: ObjectId, areas: &[RedactionArea], fill: &str) -> PdfResult<()> {
    if areas.is_empty() {
        return Ok(());
    }
    let color = crate::watermark::parse_hex_color(fill);
    let (r, g, b) = (color[0] as f64 / 255.0, color[1] as f64 / 255.0, color[2] as f64 / 255.0);
    let mut content = String::from("q\n");
    for area in areas {
        content.push_str(&format!(
            "{r:.4} {g:.4} {b:.4} rg\n{left:.2} {bottom:.2} {width:.2} {height:.2} re\nf\n",
            left = area.left.min(area.right),
            bottom = area.bottom.min(area.top),
            width = (area.right - area.left).abs().max(0.1),
            height = (area.top - area.bottom).abs().max(0.1)
        ));
    }
    content.push_str("Q\n");
    docutil::append_page_content(doc, page_id, content.into_bytes())
}

/// Replaces every image a redacted page carries with a solid black image.
///
/// Without a full placement-matrix walk this cannot tell which of several images
/// an area touches, so it is only offered as an explicit choice and the report
/// says how many images were removed.
fn replace_images_on_page(doc: &mut Document, page_id: ObjectId) -> PdfResult<u32> {
    // Resources, and the `/XObject` sub-dictionary inside them, may each be
    // stored inline or behind a reference, and the resource dictionary itself
    // may be inherited from an ancestor page node. Resolve all three cases.
    let mut xobjects: Vec<Object> = Vec::new();
    let mut seen: Vec<ObjectId> = Vec::new();

    let collect_xobjects = |doc: &Document, node: &Dictionary, out: &mut Vec<Object>, seen: &mut Vec<ObjectId>| {
        let resolved = match node.get(b"XObject") {
            Ok(Object::Dictionary(list)) => Some(list.clone()),
            Ok(Object::Reference(id)) => match doc.get_object(*id) {
                Ok(Object::Dictionary(list)) => Some(list.clone()),
                _ => None,
            },
            _ => None,
        };
        if let Some(list) = resolved {
            for (_, value) in list.iter() {
                out.push(value.clone());
            }
        }
        seen.clear();
    };

    if let Ok((Some(resources), _)) = doc.get_page_resources(page_id) {
        collect_xobjects(doc, resources, &mut xobjects, &mut seen);
    }
    if xobjects.is_empty() {
        if let Ok(Object::Dictionary(page)) = doc.get_object(page_id) {
            let resolved = match page.get(b"Resources") {
                Ok(Object::Dictionary(resources)) => Some(resources.clone()),
                Ok(Object::Reference(id)) => match doc.get_object(*id) {
                    Ok(Object::Dictionary(resources)) => Some(resources.clone()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(resources) = resolved {
                collect_xobjects(doc, &resources, &mut xobjects, &mut seen);
            }
        }
    }
    if xobjects.is_empty() {
        return Ok(0);
    }

    let mut replaced = 0u32;
    for value in &xobjects {
        let image_id = match value.as_reference() {
            Ok(id) => id,
            Err(_) => continue,
        };
        if seen.contains(&image_id) {
            continue;
        }
        seen.push(image_id);
        let (width, height) = match doc.get_object(image_id) {
            Ok(Object::Stream(stream)) => (
                stream.dict.get(b"Width").ok().and_then(|value| value.as_i64().ok()).unwrap_or(0),
                stream.dict.get(b"Height").ok().and_then(|value| value.as_i64().ok()).unwrap_or(0),
            ),
            _ => continue,
        };
        if width <= 0 || height <= 0 || width > 20_000 || height > 20_000 {
            continue;
        }
        // Keep the dictionary so every `Do` still resolves, and replace only the
        // pixel data with black.
        if let Ok(Object::Stream(stream)) = doc.get_object_mut(image_id) {
            let mut dictionary = stream.dict.clone();
            dictionary.set(b"ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
            dictionary.set(b"BitsPerComponent", Object::Integer(8));
            // The pixel data is dropped, so every entry that described it has
            // to go; the size is re-declared below.
            for key in [b"SMask".as_slice(), b"Decode", b"Filter", b"DecodeParms"] {
                dictionary.remove(key);
            }
            dictionary.remove(b"Width");
            dictionary.remove(b"Height");
            dictionary.set(b"Width", Object::Integer(width));
            dictionary.set(b"Height", Object::Integer(height));
            *stream = Stream::new(dictionary, Vec::new());
            replaced += 1;
        }
    }
    Ok(replaced)
}
/// Drops the metadata, actions and name trees that can name the redacted party.
fn strip_metadata(doc: &mut Document) {
    // Byte-string keys need a named binding: an inline array literal makes
    // Rust infer `[_; 6]` and lose the `&[u8]` element type.
    const INFO_KEYS: [&[u8]; 6] = [b"Title", b"Author", b"Subject", b"Keywords", b"Creator", b"Producer"];
    const CATALOG_KEYS: [&[u8]; 5] = [b"OpenAction", b"AA", b"Names", b"Metadata", b"AcroForm"];

    if let Ok(info_id) = doc.trailer.get(b"Info").and_then(|value| value.as_reference()) {
        if let Ok(Object::Dictionary(info)) = doc.get_object_mut(info_id) {
            for key in INFO_KEYS {
                info.remove(key);
            }
        }
    }
    doc.trailer.remove(b"Info");
    if let Ok(root) = doc.trailer.get(b"Root").and_then(|value| value.as_reference()) {
        if let Ok(Object::Dictionary(catalog)) = doc.get_object_mut(root) {
            for key in CATALOG_KEYS {
                catalog.remove(key);
            }
        }
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
