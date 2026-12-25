//! Invoice, EML, mail-merge, cleaner, and Turkish spellcheck commands extracted from `office.rs`.

use crate::office::{input_path, open_path, output_path, payload, to_value, OfficeErrorPayload};
use crate::office_convert::pdfcore_payload;
use officecore::cleaner::{self, CleanOptions, CleanResult};
use officecore::error::OfficeError;
use officecore::ubl;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

// ---------------------------------------------------------------------------
// e-Fatura / e-Arşiv (UBL-TR)
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceDocument {
    pub kind: String,
    pub title: String,
    /// The Writer model rendered with the app's own deterministic template.
    pub model: Value,
    pub invoice: ubl::UblInvoice,
    pub warnings: Vec<String>,
    pub issues: Vec<ubl::UblIssue>,
}

/// Parses a `.xml`/`.zip` UBL-TR invoice into the app's document shape.
pub fn invoice_document(path: &Path) -> Result<InvoiceDocument, OfficeErrorPayload> {
    let read = ubl::read_ubl_file(path).map_err(payload)?;
    let document = ubl::invoice_to_document(&read.invoice);
    Ok(InvoiceDocument {
        kind: "writer".into(),
        title: document.title.clone(),
        model: to_value(document)?,
        invoice: read.invoice,
        warnings: read.warnings,
        issues: read.issues,
    })
}

/// Reads every invoice in one `.xml`/`.zip` file.
pub fn invoice_package(path: &Path) -> Result<Vec<InvoiceDocument>, OfficeErrorPayload> {
    let reads = ubl::read_ubl_package_file(path).map_err(payload)?;
    let mut documents = Vec::with_capacity(reads.len());
    for read in reads {
        let document = ubl::invoice_to_document(&read.invoice);
        documents.push(InvoiceDocument {
            kind: "writer".into(),
            title: document.title.clone(),
            model: to_value(document)?,
            invoice: read.invoice,
            warnings: read.warnings,
            issues: read.issues,
        });
    }
    Ok(documents)
}

/// Reads an `.eml` message and extracts its attachments into the cache.
pub fn eml_message(path: &Path) -> Result<officecore::eml::EmlMessage, OfficeErrorPayload> {
    officecore::eml::read_eml_file(path, &officecore::eml::default_cache_dir()).map_err(payload)
}

/// Opens a `.xml`/`.zip` UBL-TR invoice and returns both the parsed fields and
/// the Writer model the app renders (never the invoice's own XSLT).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_open_invoice(path: String) -> Result<InvoiceDocument, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = input_path(&path)?;
        let json = crate::worker::run_json_or_local(&crate::worker::Job::InvoiceOpen { path })
            .map_err(|error| payload(OfficeError::invalid(error)))?;
        serde_json::from_str(&json)
            .map_err(|error| payload(OfficeError::internal(format!("the parser result is not valid: {error}"))))
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
pub struct InvoiceSummary {
    /// A Calc workbook model for the VAT summary; save it as `.xlsx`/`.ods`.
    pub workbook: Value,
    pub warnings: Vec<String>,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub count: usize,
}

/// Reads every invoice in one `.xml`/`.zip` file. A zip can hold several
/// invoices; the single-invoice command returns only the first.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_open_invoice_package(path: String) -> Result<Vec<InvoiceDocument>, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = input_path(&path)?;
        let json = crate::worker::run_json_or_local(&crate::worker::Job::InvoicePackage { path })
            .map_err(|error| payload(OfficeError::invalid(error)))?;
        serde_json::from_str(&json)
            .map_err(|error| payload(OfficeError::internal(format!("the parser result is not valid: {error}"))))
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// Reads every invoice in the selection and builds the VAT summary workbook.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_invoice_summary(paths: Vec<String>) -> Result<InvoiceSummary, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let mut invoices = Vec::new();
        let mut warnings = Vec::new();
        for path in &paths {
            let source = input_path(path)?;
            match ubl::read_ubl_package_file(&source) {
                Ok(reads) => {
                    for read in reads {
                        warnings.extend(read.warnings);
                        warnings.extend(read.issues.iter().map(|issue| issue.message.clone()));
                        invoices.push(read.invoice);
                    }
                }
                Err(error) => warnings.push(format!("{path}: {error}")),
            }
        }
        if invoices.is_empty() {
            return Err(payload(OfficeError::invalid("No UBL invoice could be read from the selection.")));
        }
        let count = invoices.len();
        let workbook = ubl::vat_summary_workbook(&invoices);
        Ok::<_, OfficeErrorPayload>(InvoiceSummary { workbook: to_value(workbook)?, warnings, count })
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// The dated reference VAT-rate table shown next to the validation results.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_vat_rates() -> Vec<ubl::VatRate> {
    ubl::vat_rates()
}

// ---------------------------------------------------------------------------
// Address mail merge
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMergeRequest {
    pub template: String,
    pub data: String,
    pub output_dir: String,
    /// "pdf" or "docx".
    pub format: String,
    /// A data field used as the output file name; otherwise `<template>-<n>`.
    #[serde(default)]
    pub name_field: Option<String>,
    /// Pack all produced row files into `<output_dir>/<stem>-merged.zip`.
    #[serde(default)]
    pub zip_archive: bool,
    /// Optional global AES-256 open password for PDF outputs (never logged/persisted).
    #[serde(default)]
    pub pdf_password: Option<String>,
    /// Optional CSV column supplying a per-row PDF open password (overrides `pdf_password`).
    #[serde(default)]
    pub password_field: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMergeError {
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub row: usize,
    pub message: String,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMergeReport {
    pub produced: Vec<String>,
    pub errors: Vec<MailMergeError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_path: Option<String>,
}

fn safe_file_stem(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .chars()
        .take(64)
        .collect()
}

/// Fills a Writer template's `{{alan}}` placeholders from a CSV file and writes
/// one document per row. A row that misses a placeholder is reported, not
/// written.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_mail_merge(request: MailMergeRequest) -> Result<MailMergeReport, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || mail_merge(request));
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

fn unique_entry_name(used: &mut std::collections::HashSet<String>, base: &str, ext: &str) -> String {
    let candidate = format!("{base}.{ext}");
    if used.insert(candidate.clone()) {
        return candidate;
    }
    let mut n = 2usize;
    loop {
        let next = format!("{base}-{n}.{ext}");
        if used.insert(next.clone()) {
            return next;
        }
        n += 1;
    }
}

fn mail_merge(request: MailMergeRequest) -> Result<MailMergeReport, OfficeErrorPayload> {
    let format = request.format.trim().to_ascii_lowercase();
    if format != "pdf" && format != "docx" {
        return Err(payload(OfficeError::invalid("The output format must be pdf or docx.")));
    }
    let template_path = input_path(&request.template)?;
    let opened = open_path(&template_path)?;
    let template: officecore::model::TextDocument = serde_json::from_value(opened.model)
        .map_err(|error| payload(OfficeError::invalid(format!("The template is not a Writer document: {error}"))))?;
    let data_path = input_path(&request.data)?;
    let data_bytes = std::fs::read(data_path.as_path())
        .map_err(|error| payload(OfficeError::from_io(error, data_path.as_path())))?;
    let rows = officecore::mailmerge::parse_rows(&data_bytes);
    if rows.is_empty() {
        return Err(payload(OfficeError::invalid("The data file has no data rows.")));
    }
    let out_dir = output_path(&request.output_dir)?;
    std::fs::create_dir_all(out_dir.as_path())
        .map_err(|error| payload(OfficeError::from_io(error, out_dir.as_path())))?;
    let stem = officecore::io::file_stem(&template_path);
    let mut produced = Vec::new();
    let mut errors = Vec::new();
    let mut used_names = std::collections::HashSet::new();
    let mut zip_writer = if request.zip_archive { Some(officecore::zip::ZipWriter::new()) } else { None };
    let global_pw = request.pdf_password.as_deref().filter(|s| !s.is_empty());

    for (index, row) in rows.iter().enumerate() {
        let missing = officecore::mailmerge::missing_fields(&template, row);
        if !missing.is_empty() {
            errors
                .push(MailMergeError { row: index + 1, message: format!("missing field(s): {}", missing.join(", ")) });
            continue;
        }
        let document = officecore::mailmerge::merge_document(&template, row);
        let base = request
            .name_field
            .as_deref()
            .and_then(|field| row.get(field))
            .map(|value| safe_file_stem(value))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("{stem}-{}", index + 1));
        let file_name = unique_entry_name(&mut used_names, &base, &format);
        let path = out_dir.as_path().join(&file_name);

        let bytes_res: Result<Vec<u8>, OfficeError> = if format == "pdf" {
            let raw_pdf = officecore::layout::document_to_pdf(&document);
            let row_pw = request
                .password_field
                .as_deref()
                .and_then(|col| row.get(col))
                .map(String::as_str)
                .filter(|s| !s.is_empty())
                .or(global_pw);
            if let Some(pw) = row_pw {
                pdfcore::security::protect_pdf_bytes(
                    &raw_pdf,
                    &pdfcore::security::ProtectOptions {
                        user_password: pw.to_string(),
                        owner_password: pw.to_string(),
                        allow_printing: true,
                        allow_copying: true,
                        allow_editing: true,
                        allow_commenting: true,
                    },
                )
                .map_err(|e| OfficeError::invalid(format!("PDF encryption failed: {e}")))
            } else {
                Ok(raw_pdf)
            }
        } else {
            officecore::docx::write_docx(&document)
        };

        match bytes_res {
            Ok(bytes) => {
                if let Some(zw) = zip_writer.as_mut() {
                    zw.add(&file_name, &bytes);
                    produced.push(file_name);
                } else {
                    match officecore::io::write_atomic(&path, &bytes) {
                        Ok(()) => produced.push(path.to_string_lossy().to_string()),
                        Err(error) => errors.push(MailMergeError { row: index + 1, message: error.to_string() }),
                    }
                }
            }
            Err(error) => errors.push(MailMergeError { row: index + 1, message: error.to_string() }),
        }
    }

    let archive_path = if let Some(zw) = zip_writer {
        if produced.is_empty() {
            None
        } else {
            let zpath = out_dir.as_path().join(format!("{stem}-merged.zip"));
            let zbytes = zw.finish();
            officecore::io::write_atomic(&zpath, &zbytes).map_err(payload)?;
            Some(zpath.to_string_lossy().to_string())
        }
    } else {
        None
    };

    Ok(MailMergeReport { produced, errors, archive_path })
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMergePreviewRequest {
    pub template: String,
    pub data: String,
    #[serde(default)]
    pub row_index: usize,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMergePreviewResult {
    pub placeholders: Vec<String>,
    pub headers: Vec<String>,
    pub row_count: usize,
    pub row_index: usize,
    pub missing_fields: Vec<String>,
    pub preview_text: String,
    pub row_values: Vec<(String, String)>,
}

/// Previews a single merged row from a Writer template and CSV without writing output files.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_mail_merge_preview(
    request: MailMergePreviewRequest,
) -> Result<MailMergePreviewResult, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || mail_merge_preview(request));
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

fn mail_merge_preview(request: MailMergePreviewRequest) -> Result<MailMergePreviewResult, OfficeErrorPayload> {
    let template_path = input_path(&request.template)?;
    let opened = open_path(&template_path)?;
    let template: officecore::model::TextDocument = serde_json::from_value(opened.model)
        .map_err(|error| payload(OfficeError::invalid(format!("The template is not a Writer document: {error}"))))?;
    let data_path = input_path(&request.data)?;
    let data_bytes = std::fs::read(data_path.as_path())
        .map_err(|error| payload(OfficeError::from_io(error, data_path.as_path())))?;
    let rows = officecore::mailmerge::parse_rows(&data_bytes);
    build_mail_merge_preview(&template, &rows, request.row_index)
}

fn build_mail_merge_preview(
    template: &officecore::model::TextDocument,
    rows: &[std::collections::BTreeMap<String, String>],
    requested_index: usize,
) -> Result<MailMergePreviewResult, OfficeErrorPayload> {
    let placeholders: Vec<String> = officecore::mailmerge::placeholders(template).into_iter().collect();
    if rows.is_empty() {
        return Ok(MailMergePreviewResult {
            placeholders,
            headers: Vec::new(),
            row_count: 0,
            row_index: 0,
            missing_fields: Vec::new(),
            preview_text: template
                .blocks
                .iter()
                .map(officecore::model::Block::plain_text)
                .collect::<Vec<_>>()
                .join("\n"),
            row_values: Vec::new(),
        });
    }
    let row_index = requested_index.min(rows.len() - 1);
    let row = &rows[row_index];
    let headers: Vec<String> = row.keys().cloned().collect();
    let missing_fields = officecore::mailmerge::missing_fields(template, row);
    let merged = officecore::mailmerge::merge_document(template, row);
    let preview_text = merged.blocks.iter().map(officecore::model::Block::plain_text).collect::<Vec<_>>().join("\n");
    let row_values: Vec<(String, String)> = row.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(MailMergePreviewResult {
        placeholders,
        headers,
        row_count: rows.len(),
        row_index,
        missing_fields,
        preview_text,
        row_values,
    })
}

/// Opens a KEP `.eml` message (read-only): headers, body and attachments. Each
/// attachment is written to a temp directory so the UI can open it; the message
/// itself is never modified and nothing is sent anywhere.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_open_eml(path: String) -> Result<officecore::eml::EmlMessage, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = input_path(&path)?;
        let json = crate::worker::run_json_or_local(&crate::worker::Job::EmlOpen { path })
            .map_err(|error| payload(OfficeError::invalid(error)))?;
        serde_json::from_str(&json)
            .map_err(|error| payload(OfficeError::internal(format!("the parser result is not valid: {error}"))))
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceQr {
    pub payload: pdfcore::gibqr::GibQr,
    pub raw: String,
    pub page: u32,
    /// Whether the payload's sender VKN/TCKN passes its checksum.
    pub tax_id_valid: bool,
    pub warnings: Vec<String>,
}

/// Reads the GİB karekod (e-Fatura QR) from a PDF's first pages (or a given
/// page). Returns `None` when no QR is found, so the UI can say so plainly.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_read_invoice_qr(path: String, page: Option<u32>) -> Result<Option<InvoiceQr>, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let source = input_path(&path)?;
        let found = match page {
            Some(page) => pdfcore::gibqr::decode_page(&source, None, page)
                .map_err(pdfcore_payload)?
                .map(|(qr, raw)| (qr, raw, page)),
            None => pdfcore::gibqr::decode_document(&source, None, 5).map_err(pdfcore_payload)?,
        };
        Ok::<_, OfficeErrorPayload>(found.map(|(payload, raw, page)| {
            let tax_id_valid = pdfcore::gibqr::tax_id_valid(&payload.vkn_tckn);
            let mut warnings = Vec::new();
            if payload.no.is_empty() {
                warnings.push("The QR payload carries no invoice number.".into());
            }
            if !payload.vkn_tckn.is_empty() && !tax_id_valid {
                warnings.push("The QR sender VKN/TCKN does not pass its checksum.".into());
            }
            InvoiceQr { payload, raw, page, tax_id_valid, warnings }
        }))
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

// ---------------------------------------------------------------------------
// Cleaner
// ---------------------------------------------------------------------------

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_clean(path: String, options: CleanOptions) -> Result<CleanResult, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let source = input_path(&path)?;
        cleaner::ensure_supported(&source).map_err(payload)?;
        cleaner::clean_package(&source, &options).map_err(payload)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_image_footprint(path: String) -> Result<u64, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let path = input_path(&path)?;
        cleaner::image_footprint(&path).map_err(payload)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellCheckMisspelling {
    pub word: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub start: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub end: usize,
    pub suggestions: Vec<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellCheckResponse {
    pub misspellings: Vec<SpellCheckMisspelling>,
}

/// Offline Turkish spell checker command. Async + `spawn_blocking`: a long
/// document must never block the UI thread while the analyzer walks it.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn turkish_spellcheck(text: String, suggestions_limit: Option<usize>) -> SpellCheckResponse {
    let limit = suggestions_limit.unwrap_or(4);
    let task = tauri::async_runtime::spawn_blocking(move || {
        turkish::check_text(&text)
            .into_iter()
            .map(|m| {
                let suggestions = if limit > 0 { turkish::suggestions(&m.word, limit) } else { Vec::new() };
                SpellCheckMisspelling { word: m.word, start: m.start, end: m.end, suggestions }
            })
            .collect::<Vec<_>>()
    });
    match task.await {
        Ok(misspellings) => SpellCheckResponse { misspellings },
        Err(_) => SpellCheckResponse { misspellings: Vec::new() },
    }
}

/// Suggestions for a single word.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn turkish_suggestions(word: String, limit: Option<usize>) -> Vec<String> {
    let limit = limit.unwrap_or(5);
    tauri::async_runtime::spawn_blocking(move || turkish::suggestions(&word, limit)).await.unwrap_or_default()
}

#[cfg(test)]
mod mailmerge_tests {
    use super::*;

    #[test]
    fn mail_merge_produces_one_document_per_row() {
        let dir = tempfile::tempdir().unwrap();
        let mut template = officecore::model::TextDocument::new_blank("Mektup");
        template.blocks = vec![officecore::model::Block::Paragraph {
            props: Default::default(),
            runs: vec![officecore::model::Run { text: "Sayın {{ad}},".into(), ..Default::default() }],
        }];
        let template_path = dir.path().join("mektup.docx");
        officecore::docx::write_docx_file(&template_path, &template).unwrap();
        let data_path = dir.path().join("veri.csv");
        std::fs::write(&data_path, "ad\nAyşe\nMehmet\n").unwrap();
        let out_dir = dir.path().join("cikti");

        let report = mail_merge(MailMergeRequest {
            template: template_path.to_string_lossy().to_string(),
            data: data_path.to_string_lossy().to_string(),
            output_dir: out_dir.to_string_lossy().to_string(),
            format: "pdf".into(),
            name_field: Some("ad".into()),
            zip_archive: false,
            pdf_password: None,
            password_field: None,
        })
        .expect("merge");
        assert_eq!(report.produced.len(), 2, "errors: {:?}", report.errors);
        assert!(report.errors.is_empty());
        assert!(report.archive_path.is_none());
        assert!(out_dir.join("Ayşe.pdf").exists());
        assert!(out_dir.join("Mehmet.pdf").exists());
    }

    #[test]
    fn mail_merge_zip_and_passwords_encrypt_per_row() {
        let dir = tempfile::tempdir().unwrap();
        let mut template = officecore::model::TextDocument::new_blank("Gizli");
        template.blocks = vec![officecore::model::Block::Paragraph {
            props: Default::default(),
            runs: vec![officecore::model::Run { text: "Belge {{ad}}".into(), ..Default::default() }],
        }];
        let template_path = dir.path().join("gizli.docx");
        officecore::docx::write_docx_file(&template_path, &template).unwrap();
        let data_path = dir.path().join("veri.csv");
        std::fs::write(&data_path, "ad,sifre\nAyşe,rowpw1\nMehmet,\n").unwrap();
        let out_dir = dir.path().join("out");

        let report = mail_merge(MailMergeRequest {
            template: template_path.to_string_lossy().to_string(),
            data: data_path.to_string_lossy().to_string(),
            output_dir: out_dir.to_string_lossy().to_string(),
            format: "pdf".into(),
            name_field: Some("ad".into()),
            zip_archive: true,
            pdf_password: Some("globalpw".into()),
            password_field: Some("sifre".into()),
        })
        .expect("merge zip");
        assert_eq!(report.produced.len(), 2);
        let zpath = std::path::PathBuf::from(report.archive_path.expect("archive path"));
        assert!(zpath.exists());
        let reader = officecore::zip::ZipReader::open(std::fs::read(&zpath).unwrap()).unwrap();
        let ayse_pdf = reader.read("Ayşe.pdf").unwrap();
        let wrong = lopdf::LoadOptions { password: Some("wrong".into()), ..Default::default() };
        let row_pw = lopdf::LoadOptions { password: Some("rowpw1".into()), ..Default::default() };
        let global_pw = lopdf::LoadOptions { password: Some("globalpw".into()), ..Default::default() };
        assert!(lopdf::Document::load_mem_with_options(&ayse_pdf, wrong).is_err());
        assert!(lopdf::Document::load_mem_with_options(&ayse_pdf, row_pw).is_ok());
        let mehmet_pdf = reader.read("Mehmet.pdf").unwrap();
        assert!(lopdf::Document::load_mem_with_options(&mehmet_pdf, global_pw).is_ok());
    }

    #[test]
    fn mail_merge_reports_a_missing_field() {
        let dir = tempfile::tempdir().unwrap();
        let mut template = officecore::model::TextDocument::new_blank("Mektup");
        template.blocks = vec![officecore::model::Block::Paragraph {
            props: Default::default(),
            runs: vec![officecore::model::Run { text: "{{ad}} {{soyad}}".into(), ..Default::default() }],
        }];
        let template_path = dir.path().join("m.docx");
        officecore::docx::write_docx_file(&template_path, &template).unwrap();
        let data_path = dir.path().join("v.csv");
        std::fs::write(&data_path, "ad\nAyşe\n").unwrap();
        let report = mail_merge(MailMergeRequest {
            template: template_path.to_string_lossy().to_string(),
            data: data_path.to_string_lossy().to_string(),
            output_dir: dir.path().join("out").to_string_lossy().to_string(),
            format: "docx".into(),
            name_field: None,
            zip_archive: false,
            pdf_password: None,
            password_field: None,
        })
        .unwrap();
        assert!(report.produced.is_empty());
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].message.contains("soyad"), "{}", report.errors[0].message);
    }

    #[test]
    fn mail_merge_preview_returns_placeholders_and_missing_fields() {
        let mut template = officecore::model::TextDocument::new_blank("Preview");
        template.blocks = vec![officecore::model::Block::Paragraph {
            props: Default::default(),
            runs: vec![officecore::model::Run { text: "Merhaba {{ad}} {{soyad}}!".into(), ..Default::default() }],
        }];
        let mut r1 = std::collections::BTreeMap::new();
        r1.insert("ad".into(), "Ayşe".into());
        r1.insert("soyad".into(), "Yılmaz".into());
        let mut r2 = std::collections::BTreeMap::new();
        r2.insert("ad".into(), "Mehmet".into());

        let first = build_mail_merge_preview(&template, &[r1.clone(), r2.clone()], 0).unwrap();
        assert_eq!(first.row_count, 2);
        assert_eq!(first.placeholders, vec!["ad", "soyad"]);
        assert_eq!(first.missing_fields, Vec::<String>::new());
        assert_eq!(first.preview_text, "Merhaba Ayşe Yılmaz!");

        let second = build_mail_merge_preview(&template, &[r1, r2], 5).unwrap();
        assert_eq!(second.row_index, 1);
        assert_eq!(second.missing_fields, vec!["soyad"]);
        assert_eq!(second.preview_text, "Merhaba Mehmet {{soyad}}!");
    }
}
