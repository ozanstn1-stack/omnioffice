//! Document text extraction helpers and `ai_document_preview`.

use super::{ai_error, emit_progress, office_error, MAX_PAGES_FOR_CONTEXT, MAX_TOTAL_CHARS, MIN_TEXT_CHARS};
use aicore::{prompts, AiError, CancelToken};
use officecore::model::{Deck, TextDocument, Workbook};
use officecore::{csvio, docx, legacy, odf, pptx, rtf, textio, xlsx};
use pdfcore::error::{ErrorCode, PdfError};
use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;

/// Content units of a Writer document: chunks of at most 4,000 characters so
/// one long document does not become a single prompt page.
pub(super) fn units_from_document(document: &TextDocument) -> Vec<(u32, String)> {
    let mut units: Vec<(u32, String)> = Vec::new();
    let mut current = String::new();
    for block in &document.blocks {
        let text = block.plain_text();
        if text.trim().is_empty() {
            continue;
        }
        if current.len() + text.len() > 4_000 && !current.is_empty() {
            units.push((units.len() as u32 + 1, std::mem::take(&mut current)));
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(&text);
    }
    if !current.trim().is_empty() {
        units.push((units.len() as u32 + 1, current));
    }
    units
}

/// One unit per sheet, with cell addresses so the assistant can talk about
/// specific cells.
pub(super) fn units_from_workbook(workbook: &Workbook) -> Vec<(u32, String)> {
    let mut units = Vec::new();
    for (index, sheet) in workbook.sheets.iter().enumerate() {
        let mut text = format!("Sheet: {}\n", sheet.name);
        for (address, cell) in &sheet.cells {
            let value = match &cell.value {
                officecore::model::CellValue::Text(value) => value.clone(),
                officecore::model::CellValue::Number(value) => value.to_string(),
                officecore::model::CellValue::Bool(value) => value.to_string(),
                officecore::model::CellValue::Error(value) => value.clone(),
                officecore::model::CellValue::Empty => {
                    if cell.formula.is_none() {
                        continue;
                    }
                    String::new()
                }
            };
            match &cell.formula {
                Some(formula) => text.push_str(&format!("{address}: {formula} = {value}\n")),
                None => text.push_str(&format!("{address}: {value}\n")),
            }
        }
        if text.lines().count() > 1 {
            units.push((index as u32 + 1, text));
        }
    }
    units
}

/// One unit per slide (shape text, group children and speaker notes).
pub(super) fn units_from_deck(deck: &Deck) -> Vec<(u32, String)> {
    fn object_text(object: &officecore::model::SlideObject, out: &mut String) {
        if let Some(frame) = &object.text {
            let plain = frame.plain();
            if !plain.trim().is_empty() {
                out.push_str(&plain);
                out.push('\n');
            }
        }
        for child in &object.children {
            object_text(child, out);
        }
    }
    let mut units = Vec::new();
    for (index, slide) in deck.slides.iter().enumerate() {
        let mut text = String::new();
        for object in &slide.objects {
            object_text(object, &mut text);
        }
        if !slide.notes.trim().is_empty() {
            text.push_str("\nNotes: ");
            text.push_str(&slide.notes);
            text.push('\n');
        }
        if !text.trim().is_empty() {
            units.push((index as u32 + 1, text));
        }
    }
    units
}

/// Text extraction for every non-PDF format the suite opens: office documents
/// (including legacy `.doc`/`.ppt` and the native `.oswk` unit), spreadsheets
/// and presentations. The returned "page" numbers are logical units - content
/// chunks, sheets or slides - so the existing page selector still works.
pub(super) fn extract_office_pages(
    path: &Path,
    pages: Option<&[u32]>,
    cancel: &CancelToken,
) -> Result<Vec<(u32, String)>, PdfError> {
    let extension = path.extension().map(|value| value.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let units: Vec<(u32, String)> = match extension.as_str() {
        "docx" | "docm" | "dotx" => units_from_document(&docx::read_docx_file(path).map_err(office_error)?.document),
        "odt" => units_from_document(&odf::read_odt_file(path).map_err(office_error)?.document),
        "rtf" => units_from_document(&rtf::read_rtf_file(path).map_err(office_error)?.document),
        "doc" | "dot" => units_from_document(&legacy::read_doc_file(path).map_err(office_error)?.document),
        "txt" | "md" | "markdown" | "html" | "htm" => {
            let bytes = std::fs::read(path).map_err(PdfError::from_io)?;
            let text = officecore::zip::decode_utf8(&bytes, "text").map_err(office_error)?;
            units_from_document(&textio::text_to_document(&text, &officecore::io::file_stem(path)))
        }
        "xlsx" | "xlsm" | "xls" | "ods" => {
            units_from_workbook(&xlsx::read_workbook_file(path).map_err(office_error)?.workbook)
        }
        "csv" | "tsv" => {
            let bytes = std::fs::read(path).map_err(PdfError::from_io)?;
            let mut options = csvio::CsvOptions::default();
            if extension == "tsv" {
                options.delimiter = "tab".into();
            }
            units_from_workbook(&csvio::parse_csv(&bytes, &options).map_err(office_error)?.workbook)
        }
        "pptx" | "pptm" => units_from_deck(&pptx::read_pptx_file(path).map_err(office_error)?.deck),
        "odp" => units_from_deck(&odf::read_odp_file(path).map_err(office_error)?.deck),
        "ppt" => units_from_deck(&legacy::read_ppt_file(path).map_err(office_error)?.document),
        "oswk" => {
            let bytes = std::fs::read(path).map_err(PdfError::from_io)?;
            let mut raw: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
                PdfError::coded(ErrorCode::CorruptPdf, format!("The unit file is not valid: {error}"))
            })?;
            officecore::unit::verify_checksum(&raw).map_err(office_error)?;
            officecore::schema::migrate_unit(&mut raw).map_err(office_error)?;
            let kind = raw.get("kind").and_then(|value| value.as_str()).unwrap_or_default().to_string();
            let model = raw.get("model").cloned().unwrap_or(serde_json::Value::Null);
            let json_error = |error: serde_json::Error| {
                PdfError::coded(ErrorCode::CorruptPdf, format!("The unit model could not be read: {error}"))
            };
            match kind.as_str() {
                "writer" => units_from_document(&serde_json::from_value(model).map_err(json_error)?),
                "calc" => units_from_workbook(&serde_json::from_value(model).map_err(json_error)?),
                "impress" => units_from_deck(&serde_json::from_value(model).map_err(json_error)?),
                other => {
                    return Err(PdfError::coded(
                        ErrorCode::Unsupported,
                        format!("The AI assistant cannot read .oswk units of kind {other}."),
                    ));
                }
            }
        }
        other => {
            return Err(PdfError::coded(
                ErrorCode::Unsupported,
                format!("The AI assistant does not support .{other} files."),
            ));
        }
    };

    let cleaned: Vec<(u32, String)> = units
        .into_iter()
        .filter_map(|(number, text)| {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                None
            } else {
                Some((number, text))
            }
        })
        .collect();
    if cleaned.is_empty() {
        return Err(ai_error(AiError::NoText));
    }
    let selected: Vec<(u32, String)> = match pages {
        Some(list) if !list.is_empty() => {
            let mut out = Vec::with_capacity(list.len());
            for page in list {
                match cleaned.iter().find(|(number, _)| number == page) {
                    Some(entry) => out.push(entry.clone()),
                    None => return Err(PdfError::RangeOutOfBounds),
                }
            }
            out
        }
        _ => cleaned.into_iter().take(MAX_PAGES_FOR_CONTEXT as usize).collect(),
    };
    if cancel.is_cancelled() {
        return Err(ai_error(AiError::Cancelled));
    }
    let characters: usize = selected.iter().map(|(_, text)| text.len()).sum();
    if characters < MIN_TEXT_CHARS {
        return Err(ai_error(AiError::NoText));
    }
    Ok(selected)
}

/// Extracts the page texts of a PDF (and reports progress/cancellation).
pub(super) fn extract_pages(
    app: &AppHandle,
    job_id: &str,
    path: &Path,
    password: Option<&str>,
    pages: Option<&[u32]>,
    cancel: &CancelToken,
) -> Result<Vec<(u32, String)>, PdfError> {
    // Bound concurrent extraction through the shared heavy-work limit so many
    // AI requests cannot each hold page buffers at once.
    let _permit = crate::concurrency::acquire_blocking();
    let extension = path.extension().map(|value| value.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if extension != "pdf" {
        return extract_office_pages(path, pages, cancel);
    }
    let geometries = pdfcore::render::page_geometries(path, password)?;
    let total = geometries.len() as u32;
    if total == 0 {
        return Err(ai_error(AiError::NoText));
    }
    let selected: Vec<u32> = match pages {
        Some(list) if !list.is_empty() => {
            for page in list {
                if *page == 0 || *page > total {
                    return Err(PdfError::RangeOutOfBounds);
                }
            }
            list.to_vec()
        }
        _ => (1..=total.min(MAX_PAGES_FOR_CONTEXT)).collect(),
    };
    let mut out = Vec::with_capacity(selected.len());
    let mut total_chars = 0usize;
    for (index, page) in selected.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(ai_error(AiError::Cancelled));
        }
        if total_chars >= MAX_TOTAL_CHARS {
            break;
        }
        emit_progress(app, job_id, "extract", index as u64, selected.len() as u64);
        let text = pdfcore::render::extract_page_text(path, password, *page).unwrap_or_default();
        let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !cleaned.is_empty() {
            total_chars += cleaned.len();
            out.push((*page, cleaned));
        }
    }
    let characters: usize = out.iter().map(|(_, text)| text.len()).sum();
    if characters < MIN_TEXT_CHARS {
        return Err(ai_error(AiError::NoText));
    }
    Ok(out)
}

pub(super) fn join_text(pages: &[(u32, String)]) -> String {
    prompts::format_pages(pages, false)
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiPreview {
    pub pages: u32,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub characters: u64,
    pub sample: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub estimated_words: u64,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_document_preview(
    app: AppHandle,
    path: String,
    pages: Option<Vec<u32>>,
    password: Option<String>,
) -> Result<AiPreview, PdfError> {
    let job_id = "ai-preview".to_string();
    let cancel = CancelToken::new();
    let path = crate::paths::input_file(&path)?;
    let extracted = extract_pages(&app, &job_id, path.as_path(), password.as_deref(), pages.as_deref(), &cancel)?;
    let text = join_text(&extracted);
    Ok(AiPreview {
        pages: extracted.len() as u32,
        characters: text.len() as u64,
        sample: text.chars().take(400).collect(),
        estimated_words: (text.len() / 6) as u64,
    })
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiTextResult {
    pub text: String,
    pub pages: u32,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub characters: u64,
    pub model: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
}
