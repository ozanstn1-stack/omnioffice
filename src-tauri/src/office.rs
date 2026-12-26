//! Office document commands: open/save/convert/export/clean plus the local
//! stores behind autosave, recovery, version history and the productivity
//! modules (Notes, Planner, Data, Draw).
//!
//! Everything here is local-first: no network access, no telemetry, and no
//! document content leaves the machine.

use officecore::csvio::{self, CsvOptions};
use officecore::error::OfficeError;
use officecore::model::*;
use officecore::{docx, epub, layout, odf, pptx, rtf, textio, udf, xlsx};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
pub struct OfficeErrorPayload {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for OfficeErrorPayload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<OfficeError> for OfficeErrorPayload {
    fn from(error: OfficeError) -> Self {
        Self { code: error.code, message: error.message }
    }
}

pub(crate) fn payload(error: OfficeError) -> OfficeErrorPayload {
    error.into()
}

/// Validates an input file coming from the frontend through the shared path
/// policy, surfacing a normal office error on rejection.
pub(crate) fn input_path(raw: &str) -> Result<PathBuf, OfficeErrorPayload> {
    crate::paths::input_file(raw)
        .map(|path| path.into_path_buf())
        .map_err(|error| payload(OfficeError::invalid(error.to_string())))
}

/// Validates an output file coming from the frontend through the shared path
/// policy.
pub(crate) fn output_path(raw: &str) -> Result<PathBuf, OfficeErrorPayload> {
    crate::paths::output_file(raw)
        .map(|path| path.into_path_buf())
        .map_err(|error| payload(OfficeError::invalid(error.to_string())))
}

// ---------------------------------------------------------------------------
// Wire types
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDocument {
    pub kind: String,
    pub title: String,
    pub path: String,
    pub model: Value,
    pub warnings: Vec<String>,
    /// True when the file was a legacy binary format (`.doc`/`.xls`/`.ppt`). The
    /// frontend must not save back to it: the tab keeps an empty path so the
    /// first save asks for a modern destination.
    #[serde(default)]
    pub legacy: bool,
    /// Write token for an in-place save (issued in the app process, not the
    /// worker: the token registry is per process).
    #[serde(default)]
    pub token: String,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDocument {
    pub path: String,
    pub warnings: Vec<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ConvertOptions {
    pub delimiter: Option<String>,
    pub has_header: Option<bool>,
    pub encoding: Option<String>,
    pub pdf_mode: Option<String>,
    pub image_format: Option<String>,
    #[cfg_attr(feature = "bindings", specta(type = Option<specta_typescript::Number>))]
    pub dpi: Option<f64>,
    pub jpeg_quality: Option<u8>,
    pub grayscale: Option<bool>,
    pub page_size: Option<String>,
    pub orientation: Option<String>,
    #[cfg_attr(feature = "bindings", specta(type = Option<specta_typescript::Number>))]
    pub margin_pt: Option<f64>,
    /// Password for an encrypted PDF input. `office_convert` keeps its
    /// `{ input, output, options }` request shape; the frontend carries this
    /// inside the options bag. It is only ever passed to pdfcore and never
    /// persisted or logged.
    #[serde(default)]
    pub password: Option<String>,
}

pub(crate) fn extension(path: &Path) -> String {
    path.extension().map(|value| value.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub(crate) fn kind_for_extension(extension: &str) -> Option<&'static str> {
    match extension {
        "docx" | "docm" | "dotx" | "odt" | "epub" | "udf" | "rtf" | "txt" | "md" | "markdown" | "html" | "htm"
        | "oswk-writer" => Some("writer"),
        "xlsx" | "xlsm" | "xls" | "ods" | "csv" | "tsv" | "oswk-calc" => Some("calc"),
        "pptx" | "pptm" | "odp" | "oswk-impress" => Some("impress"),
        _ => None,
    }
}

pub(crate) fn is_native(path: &Path) -> bool {
    extension(path) == "oswk"
}

pub(crate) fn to_value<T: Serialize>(model: T) -> Result<Value, OfficeErrorPayload> {
    serde_json::to_value(model)
        .map_err(|error| payload(OfficeError::internal(format!("Could not serialize the document model: {error}"))))
}

pub(crate) fn writer_from_value(model: Value) -> Result<TextDocument, OfficeErrorPayload> {
    serde_json::from_value(model)
        .map_err(|error| payload(OfficeError::invalid(format!("The document model is not valid: {error}"))))
}

pub(crate) fn workbook_from_value(model: Value) -> Result<Workbook, OfficeErrorPayload> {
    serde_json::from_value(model)
        .map_err(|error| payload(OfficeError::invalid(format!("The spreadsheet model is not valid: {error}"))))
}

pub(crate) fn deck_from_value(model: Value) -> Result<Deck, OfficeErrorPayload> {
    serde_json::from_value(model)
        .map_err(|error| payload(OfficeError::invalid(format!("The presentation model is not valid: {error}"))))
}

// ---------------------------------------------------------------------------
// Open
// ---------------------------------------------------------------------------

pub fn open_path(path: &Path) -> Result<OpenDocument, OfficeErrorPayload> {
    let extension = extension(path);
    let path_text = path.to_string_lossy().to_string();
    let mut legacy = false;
    let (kind, title, model, warnings): (String, String, Value, Vec<String>) = match extension.as_str() {
        "docx" | "docm" | "dotx" => {
            let read = docx::read_docx_file(path).map_err(payload)?;
            ("writer".to_string(), read.document.title.clone(), to_value(read.document)?, read.warnings)
        }
        // Word 97-2003: prefer a locally installed LibreOffice for fidelity,
        // fall back to the built-in CFB text importer. Never edited in place.
        "doc" | "dot" => {
            legacy = true;
            if let Some(converted) = try_libreoffice(path, "docx") {
                let read = docx::read_docx_file(&converted.path).map_err(payload)?;
                let mut warnings = vec![
                    "Converted with the installed LibreOffice. The original .doc file is unchanged; save as .docx or .oswk to keep your edits."
                        .to_string(),
                ];
                warnings.extend(read.warnings);
                let title = if read.document.title.trim().is_empty() {
                    officecore::io::file_stem(path)
                } else {
                    read.document.title.clone()
                };
                ("writer".to_string(), title, to_value(read.document)?, warnings)
            } else {
                let read = officecore::legacy::read_doc_file(path).map_err(payload)?;
                ("writer".to_string(), officecore::io::file_stem(path), to_value(read.document)?, read.warnings)
            }
        }
        // PowerPoint 97-2003: same strategy as Word.
        "ppt" => {
            legacy = true;
            if let Some(converted) = try_libreoffice(path, "pptx") {
                let read = pptx::read_pptx_file(&converted.path).map_err(payload)?;
                let mut warnings = vec![
                    "Converted with the installed LibreOffice. The original .ppt file is unchanged; save as .pptx or .oswk to keep your edits."
                        .to_string(),
                ];
                warnings.extend(read.warnings);
                let title = if read.deck.title.trim().is_empty() {
                    officecore::io::file_stem(path)
                } else {
                    read.deck.title.clone()
                };
                ("impress".to_string(), title, to_value(read.deck)?, warnings)
            } else {
                let read = officecore::legacy::read_ppt_file(path).map_err(payload)?;
                ("impress".to_string(), officecore::io::file_stem(path), to_value(read.document)?, read.warnings)
            }
        }
        "odt" => {
            let read = odf::read_odt_file(path).map_err(payload)?;
            ("writer".to_string(), read.document.title.clone(), to_value(read.document)?, read.warnings)
        }
        "epub" => {
            let read = epub::read_epub_file(path).map_err(payload)?;
            ("writer".to_string(), read.document.title.clone(), to_value(read.document)?, read.warnings)
        }
        // UYAP `.udf`: a ZIP whose `content.xml` carries the text. Closed
        // format; see `officecore::udf` for what is modelled.
        "udf" => {
            let read = udf::read_udf_file(path).map_err(payload)?;
            ("writer".to_string(), read.document.title.clone(), to_value(read.document)?, read.warnings)
        }
        "rtf" => {
            let read = rtf::read_rtf_file(path).map_err(payload)?;
            ("writer".to_string(), read.document.title.clone(), to_value(read.document)?, read.warnings)
        }
        "txt" | "md" | "markdown" | "html" | "htm" => {
            let bytes = officecore::io::read_bytes(path).map_err(payload)?;
            let text = officecore::zip::decode_utf8(&bytes, "text").map_err(payload)?;
            let title = officecore::io::file_stem(path);
            let document = textio::text_to_document(&text, &title);
            let mut warnings = Vec::new();
            if extension == "html" || extension == "htm" {
                warnings.push("HTML files are imported as plain text; formatting is not preserved.".into());
            }
            ("writer".to_string(), title, to_value(document)?, warnings)
        }
        "xlsx" | "xlsm" | "ods" => {
            let read = xlsx::read_workbook_file(path).map_err(payload)?;
            ("calc".to_string(), read.workbook.title.clone(), to_value(read.workbook)?, read.warnings)
        }
        // Excel 97-2003: prefer a locally installed LibreOffice for fidelity,
        // fall back to the calamine values-only import. Never edited in place.
        "xls" => {
            legacy = true;
            if let Some(converted) = try_libreoffice(path, "xlsx") {
                let read = xlsx::read_workbook_file(&converted.path).map_err(payload)?;
                let mut warnings = vec![
                    "Converted with the installed LibreOffice. The original .xls file is unchanged; save as .xlsx or .oswk to keep your edits."
                        .to_string(),
                ];
                warnings.extend(read.warnings);
                let title = if read.workbook.title.trim().is_empty() {
                    officecore::io::file_stem(path)
                } else {
                    read.workbook.title.clone()
                };
                ("calc".to_string(), title, to_value(read.workbook)?, warnings)
            } else {
                let read = xlsx::read_workbook_file(path).map_err(payload)?;
                let mut warnings = read.warnings;
                warnings.push(
                    "Legacy Excel (.xls) files import the cached values only; the original is unchanged - save as .xlsx or .oswk to keep your edits."
                        .into(),
                );
                ("calc".to_string(), officecore::io::file_stem(path), to_value(read.workbook)?, warnings)
            }
        }
        "csv" | "tsv" => {
            let bytes = officecore::io::read_bytes(path).map_err(payload)?;
            let mut options = CsvOptions::default();
            if extension == "tsv" {
                options.delimiter = "tab".into();
            }
            let read = csvio::parse_csv(&bytes, &options).map_err(payload)?;
            let mut workbook = read.workbook;
            workbook.title = officecore::io::file_stem(path);
            ("calc".to_string(), workbook.title.clone(), to_value(workbook)?, read.warnings)
        }
        "pptx" | "pptm" => {
            let read = pptx::read_pptx_file(path).map_err(payload)?;
            ("impress".to_string(), read.deck.title.clone(), to_value(read.deck)?, read.warnings)
        }
        "odp" => {
            let read = odf::read_odp_file(path).map_err(payload)?;
            ("impress".to_string(), read.deck.title.clone(), to_value(read.deck)?, read.warnings)
        }
        "oswk" => {
            let bytes = officecore::io::read_bytes(path).map_err(payload)?;
            let mut raw: Value = serde_json::from_slice(&bytes)
                .map_err(|error| payload(OfficeError::corrupt(format!("The unit file is not valid: {error}"))))?;
            // Corrupt-file detection: verify the content checksum before the
            // migration touches anything. A mismatch means damage or an
            // out-of-app edit, not a file we should silently reinterpret.
            officecore::unit::verify_checksum(&raw).map_err(payload)?;
            // Schema migration: older files gain the V3 fields with defaults,
            // newer files are refused instead of being misread.
            let migration = officecore::schema::migrate_unit(&mut raw).map_err(payload)?;
            let mut unit: NativeUnit = serde_json::from_value(raw)
                .map_err(|error| payload(OfficeError::corrupt(format!("The unit file is not valid: {error}"))))?;
            let title = unit.title.clone();
            let kind = unit.kind.clone();
            let mut warnings = unit.warnings;
            if migration.migrated {
                warnings.push(format!(
                    "This document was migrated from schema {} to {}{}",
                    migration.from_version,
                    migration.to_version,
                    if migration.notes.is_empty() {
                        ".".to_string()
                    } else {
                        format!(" ({} change(s)).", migration.notes.len())
                    }
                ));
                warnings.extend(migration.notes);
            }
            // Unknown envelope fields survive: hand the extensions map back so a
            // later save can merge it in. Stored on the model value under a
            // reserved key the frontend ignores and returns unchanged.
            if !unit.extensions.is_empty() {
                if let Value::Object(ref mut model) = unit.model {
                    model.insert("__oswkExtensions".into(), Value::Object(unit.extensions));
                }
            }
            (kind, title, unit.model, warnings)
        }
        "pdf" => {
            return Err(payload(OfficeError::unsupported(
                "PDF files open in the PDF module, not in Writer, Calc or Impress.",
            )));
        }
        other => {
            return Err(payload(OfficeError::unsupported(format!("Opening .{other} files is not supported yet."))));
        }
    };
    Ok(OpenDocument { kind, title, path: path_text, model, warnings, legacy, token: String::new() })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_open_document(path: String) -> Result<OpenDocument, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || -> Result<OpenDocument, OfficeErrorPayload> {
        let path = input_path(&path)?;
        // Untrusted parse: it runs in a worker process, so a malformed file
        // can kill the parser, never the app (see `crate::worker`).
        let json =
            crate::worker::run_json_or_local(&crate::worker::Job::OfficeOpen { path: path.as_path().to_path_buf() })
                .map_err(|error| payload(OfficeError::invalid(error)))?;
        let document: OpenDocument = serde_json::from_str(&json)
            .map_err(|error| payload(OfficeError::internal(format!("the parser result is not valid: {error}"))))?;
        Ok(document)
    });
    let mut document =
        task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))??;
    if !document.legacy {
        // The registry lives in this process; the worker's JSON cannot carry a
        // usable token, so it is issued here for an in-place save.
        document.token =
            crate::files::issue(std::path::Path::new(&document.path), crate::files::FileAccess::ReadWrite).token;
    }
    Ok(document)
}

// ---------------------------------------------------------------------------
// Save
// ---------------------------------------------------------------------------

/// The pdfcore watermark options that mirror a Writer watermark model.
fn watermark_options(watermark: &Watermark) -> pdfcore::watermark::WatermarkOptions {
    pdfcore::watermark::WatermarkOptions {
        kind: "text".into(),
        text: watermark.text.clone(),
        font_size_pt: watermark.font_pt,
        bold: watermark.bold,
        color: watermark.color.clone().unwrap_or_else(|| "#94a3b8".into()),
        opacity: watermark.opacity,
        rotation_deg: watermark.rotation,
        position: "center".into(),
        margin_pt: 24.0,
        tile: false,
        image_path: None,
        image_scale: 0.35,
        pages: Vec::new(),
    }
}

/// Applies a Writer watermark to freshly exported PDF bytes as an incremental
/// revision (so a signed PDF keeps its signatures). Returns the original bytes
/// and a warning when the watermark cannot be drawn.
pub(crate) fn watermark_pdf(bytes: Vec<u8>, watermark: Option<&Watermark>) -> (Vec<u8>, Option<String>) {
    let Some(watermark) = watermark.filter(|watermark| !watermark.text.trim().is_empty()) else {
        return (bytes, None);
    };
    match pdfcore::watermark::watermark_pdf_incremental(&bytes, &watermark_options(watermark)) {
        Ok(marked) => (marked, None),
        Err(error) => (bytes, Some(format!("The watermark could not be added to the PDF: {error}"))),
    }
}

pub fn save_model(kind: &str, model: Value, path: &Path) -> Result<SaveDocument, OfficeErrorPayload> {
    let extension = extension(path);
    let mut warnings = Vec::new();
    match kind {
        "writer" => {
            let document = writer_from_value(model)?;
            match extension.as_str() {
                "docx" => {
                    let bytes = docx::write_docx(&document).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "odt" => {
                    let bytes = odf::write_odt(&document).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "epub" => {
                    let bytes = epub::write_epub(&document).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "udf" => {
                    let bytes = udf::write_udf(&document).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "rtf" => {
                    rtf::write_rtf_file(path, &document).map_err(payload)?;
                }
                "txt" => {
                    officecore::io::write_atomic(path, textio::document_to_text(&document).as_bytes())
                        .map_err(payload)?;
                }
                "md" | "markdown" => {
                    officecore::io::write_atomic(path, textio::document_to_markdown(&document).as_bytes())
                        .map_err(payload)?;
                }
                "html" | "htm" => {
                    officecore::io::write_atomic(path, textio::document_to_html(&document).as_bytes())
                        .map_err(payload)?;
                }
                "pdf" => {
                    let (bytes, watermark_warning) =
                        watermark_pdf(layout::document_to_pdf(&document), document.watermark.as_ref());
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                    if let Some(warning) = watermark_warning {
                        warnings.push(warning);
                    }
                }
                other => {
                    return Err(payload(OfficeError::unsupported(format!(
                        "Saving Writer documents as .{other} is not supported."
                    ))));
                }
            }
            if document.comments.iter().any(|comment| !comment.resolved) {
                warnings.push("RTF/TXT exports cannot carry comments; DOCX and ODT keep them.".into());
            }
        }
        "calc" => {
            let workbook = workbook_from_value(model)?;
            match extension.as_str() {
                "xlsx" => {
                    let result = xlsx::write_xlsx_package(&workbook).map_err(payload)?;
                    warnings.extend(result.warnings);
                    officecore::io::write_atomic(path, &result.bytes).map_err(payload)?;
                }
                "ods" => {
                    let bytes = odf::write_ods(&workbook).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "csv" | "tsv" => {
                    let mut options = CsvOptions::default();
                    if extension == "tsv" {
                        options.delimiter = "tab".into();
                    }
                    let bytes = csvio::write_csv(&workbook, workbook.active_sheet, &options).map_err(payload)?;
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                "pdf" => {
                    let bytes = layout::workbook_to_pdf(&workbook, 20);
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                    warnings.push(
                        "Charts are rendered in the app; the PDF export draws their data ranges as labelled boxes."
                            .into(),
                    );
                }
                other => {
                    return Err(payload(OfficeError::unsupported(format!(
                        "Saving spreadsheets as .{other} is not supported."
                    ))));
                }
            }
        }
        "impress" => {
            let deck = deck_from_value(model)?;
            match extension.as_str() {
                "pptx" => {
                    let result = pptx::write_pptx_package(&deck).map_err(payload)?;
                    warnings.extend(result.warnings);
                    officecore::io::write_atomic(path, &result.bytes).map_err(payload)?;
                }
                "odp" => {
                    let result = odf::write_odp_package(&deck).map_err(payload)?;
                    warnings.extend(result.warnings);
                    officecore::io::write_atomic(path, &result.bytes).map_err(payload)?;
                }
                "pdf" => {
                    let bytes = layout::deck_to_pdf(&deck);
                    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
                }
                other => {
                    return Err(payload(OfficeError::unsupported(format!(
                        "Saving presentations as .{other} is not supported."
                    ))));
                }
            }
        }
        other => {
            return Err(payload(OfficeError::invalid(format!("Unknown document type {other}."))));
        }
    }
    Ok(SaveDocument { path: path.to_string_lossy().to_string(), warnings })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_save_document(
    kind: String,
    model: Value,
    path: String,
) -> Result<SaveDocument, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = output_path(&path)?;
        save_model(&kind, model, &path)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// The canonical `.oswk` envelope.
///
/// `documentType` is the model family (`writer`/`calc`/`impress`), `kind` is
/// kept as an alias for older readers, `applicationVersion` records the build
/// that wrote the file, `checksum` is a SHA-256 of the serialized `model`, and
/// `extensions` is a free-form bag for future metadata that older builds must
/// preserve rather than drop. Unknown keys are round-tripped untouched.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeUnit {
    pub format: String,
    /// Schema version of the model (see `officecore::schema`).
    pub version: u32,
    #[serde(default)]
    pub schema_version: Option<u32>,
    /// Canonical document family. Older files only carry `kind`.
    #[serde(default)]
    pub document_type: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub application_version: Option<String>,
    pub title: String,
    pub saved_at: String,
    /// SHA-256 hex of the canonical serialization of `model`.
    #[serde(default)]
    pub checksum: Option<String>,
    /// Feature names the model actually uses, so a reader knows what matters.
    #[serde(default)]
    pub feature_manifest: Vec<String>,
    /// Free-form extension bag; never pruned by a save.
    #[serde(default)]
    pub extensions: serde_json::Map<String, Value>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub model: Value,
}

/// Saves the native unit format (`.oswk`): the complete model as JSON so no
/// information the suite understands is ever lost.
pub fn save_native(kind: &str, title: &str, model: Value, path: &Path) -> Result<SaveDocument, OfficeErrorPayload> {
    save_native_with_metadata(kind, title, model, path, serde_json::Map::new())
}

/// Like [`save_native`] but merges preserved `extensions` from a previously
/// read unit so unknown keys survive a round trip.
pub fn save_native_with_metadata(
    kind: &str,
    title: &str,
    model: Value,
    path: &Path,
    extensions: serde_json::Map<String, Value>,
) -> Result<SaveDocument, OfficeErrorPayload> {
    let checksum = officecore::unit::checksum_of(&model);
    let features = officecore::unit::feature_manifest(kind, &model);
    let unit = NativeUnit {
        format: "office-swiss-army-knife".into(),
        version: officecore::schema::SCHEMA_VERSION,
        schema_version: Some(officecore::schema::SCHEMA_VERSION),
        document_type: Some(kind.to_string()),
        kind: kind.to_string(),
        application_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        title: title.to_string(),
        saved_at: timestamp(),
        checksum: Some(checksum),
        feature_manifest: features,
        extensions,
        warnings: Vec::new(),
        model,
    };
    let bytes = serde_json::to_vec_pretty(&unit)
        .map_err(|error| payload(OfficeError::internal(format!("Could not encode the unit file: {error}"))))?;
    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
    Ok(SaveDocument { path: path.to_string_lossy().to_string(), warnings: Vec::new() })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_save_unit(
    kind: String,
    title: String,
    model: Value,
    path: String,
) -> Result<SaveDocument, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = output_path(&path)?;
        save_native(&kind, &title, model, &path)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// The capability matrix for one file extension (Compatibility Center).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_capabilities(extension: String) -> officecore::compat::FormatCapabilities {
    officecore::compat::format_capabilities(&extension)
}

/// What the document *model* supports for a kind, independent of the format.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_model_capabilities(kind: String) -> officecore::compat::DocumentCapabilities {
    officecore::compat::model_capabilities(&kind)
}

/// Lists every extension this build can open.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_supported_extensions() -> Vec<String> {
    officecore::compat::supported_open_extensions().iter().map(|value| value.to_string()).collect()
}

/// Reports what `kind`'s model would lose if it were saved as `target`.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_compatibility(
    kind: String,
    model: Value,
    target: String,
) -> Result<officecore::compat::CompatibilityReport, OfficeErrorPayload> {
    let report = match kind.as_str() {
        "writer" => officecore::compat::document_feature_report(&writer_from_value(model)?, &target),
        "calc" => officecore::compat::workbook_feature_report(&workbook_from_value(model)?, &target),
        "impress" => officecore::compat::deck_feature_report(&deck_from_value(model)?, &target),
        other => return Err(payload(OfficeError::invalid(format!("Unknown document kind '{other}'.")))),
    };
    Ok(report)
}

pub fn timestamp() -> String {
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or(0);
    let days = now / 86_400;
    let seconds = now % 86_400;
    let (year, month, day) = civil_from_days(days as i64 + 719_468);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", seconds / 3600, (seconds % 3600) / 60, seconds % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    // `saturating_sub` keeps the floor-division branch well-defined for
    // extreme negative input instead of overflowing in debug builds.
    let era = if z >= 0 { z } else { z.saturating_sub(146_096) } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------------------
// PDF export
// ---------------------------------------------------------------------------

pub fn export_pdf(kind: &str, model: Value, path: &Path) -> Result<SaveDocument, OfficeErrorPayload> {
    let mut warnings = Vec::new();
    let bytes = match kind {
        "writer" => {
            let document = writer_from_value(model)?;
            let (bytes, watermark_warning) =
                watermark_pdf(layout::document_to_pdf(&document), document.watermark.as_ref());
            if let Some(warning) = watermark_warning {
                warnings.push(warning);
            }
            bytes
        }
        "calc" => layout::workbook_to_pdf(&workbook_from_value(model)?, 20),
        "impress" => layout::deck_to_pdf(&deck_from_value(model)?),
        "impress_notes" => layout::deck_to_pdf_with_notes(&deck_from_value(model)?, true),
        "impress_handout_2" => layout::deck_to_handout_pdf(&deck_from_value(model)?, 2),
        "impress_handout_4" => layout::deck_to_handout_pdf(&deck_from_value(model)?, 4),
        "impress_handout_6" => layout::deck_to_handout_pdf(&deck_from_value(model)?, 6),
        other => return Err(payload(OfficeError::invalid(format!("Cannot export {other} to PDF.")))),
    };
    officecore::io::write_atomic(path, &bytes).map_err(payload)?;
    Ok(SaveDocument { path: path.to_string_lossy().to_string(), warnings })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_export_pdf(kind: String, model: Value, path: String) -> Result<SaveDocument, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = output_path(&path)?;
        export_pdf(&kind, model, &path)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// Files passed on the command line (Windows file associations / "Open with").
/// Only existing file paths are returned; anything else is ignored.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_startup_files(app: tauri::AppHandle) -> Vec<crate::files::FileRef> {
    crate::launch::startup_tokens_logged(&app, std::env::args().collect())
}

pub use crate::office_convert::*;
pub use crate::office_extras::*;
pub use crate::office_storage::*;

#[cfg(test)]
#[path = "office_tests.rs"]
mod tests;
