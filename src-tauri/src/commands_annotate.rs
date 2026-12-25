//! Editable annotation, redaction, compare, and document inspection commands.

use super::*;

// ---------------------------------------------------------------------------
// Editable annotations (real /Annots dictionaries)
// ---------------------------------------------------------------------------

/// Lists a document's annotations in display space (top-left origin).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_list_annotations(
    path: String,
    password: Option<String>,
) -> Result<Vec<pdfcore::annotate::EditableAnnotation>, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || match password {
        None => crate::worker::run_json_decoded(&crate::worker::Job::PdfListAnnotations { path }),
        Some(pw) => pdfcore::annotate::list_annotations_in_file(&path, Some(&pw)),
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotateEditableRequest {
    pub input: String,
    pub output: OutputSpec,
    pub annotations: Vec<pdfcore::annotate::Annotation>,
    /// Keep existing signatures by appending the annotations as a new revision
    /// (default on).
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_annotate_editable(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AnnotateEditableRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // Real annotations are additive: appending them as a new revision
        // keeps every existing signature valid and visible as "what was signed".
        if signatures > 0 && request.keep_signatures {
            let updated = pdfcore::annotate::annotate_editable_pdf_incremental(&bytes, &request.annotations)?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the annotations were appended as a new revision"
                )),
            });
        }

        let path = pdfcore::annotate::annotate_editable_pdf(
            input.as_path(),
            &output,
            &request.annotations,
            policy,
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: if signatures > 0 {
                Some(format!("{signatures} signature(s) invalidated - this change rewrites the document"))
            } else {
                None
            },
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditAnnotationsRequest {
    pub input: String,
    pub output: OutputSpec,
    pub edits: Vec<pdfcore::annotate::AnnotationEditItem>,
    #[serde(default)]
    pub password: Option<String>,
}

/// Moves, resizes, updates or deletes existing annotations by index. The edits
/// are appended as a new revision, so existing signatures stay valid.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_edit_annotations(
    request: EditAnnotationsRequest,
) -> Result<pdfcore::annotate::AnnotationEditReport, PdfError> {
    run_blocking(move || {
        let (output, policy) = request.output.resolve()?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let (updated, report) = pdfcore::annotate::edit_annotations(&bytes, &request.edits)?;
        let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
        pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
        // Encrypted input is refused by the core (`PasswordRequired`); a
        // password would have to be applied before the bytes are re-encoded.
        let _ = request.password;
        Ok(report)
    })
    .await
}

// ---------------------------------------------------------------------------
// Redaction
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactRequest {
    pub input: String,
    pub output: OutputSpec,
    pub areas: Vec<pdfcore::redact::RedactionArea>,
    pub options: pdfcore::redact::RedactionOptions,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn redact_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: RedactRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let result = pdfcore::redact::redact_pdf(
            input.as_path(),
            &output,
            &request.areas,
            &request.options,
            policy,
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        // Surface the real verification outcome. A redaction that still leaves
        // selected values extractable must never look like a clean success.
        let mut notes: Vec<String> = Vec::new();
        if result.characters_removed == 0 && result.unmatched_areas > 0 {
            notes.push(format!("{} area(s) did not match any text.", result.unmatched_areas));
        }
        if let Some(remaining) = result.remaining_matches.first() {
            notes.push(format!(
                "WARNING: {} selected value(s) are still extractable after redaction (e.g. {}). The output is not safe to share.",
                result.remaining_matches.len(),
                remaining
            ));
        } else if !result.verification_message.is_empty() {
            notes.push(result.verification_message.clone());
        }
        let message = if notes.is_empty() { None } else { Some(notes.join(" ")) };
        Ok(OpResult {
            path: result.output.clone(),
            page_count: None,
            original_bytes: None,
            output_bytes: Some(std::fs::metadata(&result.output).map(|m| m.len()).unwrap_or(0)),
            reduction: None,
            message,
        })
    })
    .await
}

/// What a certificate is built for: the original file, the redacted output and
/// the item list (page, category, rule - never a value).
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionCertificateRequest {
    pub original_path: String,
    pub redacted_path: String,
    pub items: Vec<pdfcore::certificate::CertificateItem>,
    /// Optional RFC 3161 authority; when set, the certified digest is stamped.
    #[serde(default)]
    pub tsa_url: Option<String>,
}

/// Builds the verifiable redaction certificate (digests, items, optional
/// RFC 3161 timestamp). See `pdfcore::certificate` for the guarantees.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn redact_certificate_build(
    request: RedactionCertificateRequest,
) -> Result<pdfcore::certificate::RedactionCertificate, PdfError> {
    run_blocking(move || {
        let original = crate::paths::read_input_file(&request.original_path, MAX_DOCUMENT_BYTES)?;
        let redacted = crate::paths::read_input_file(&request.redacted_path, MAX_DOCUMENT_BYTES)?;
        let timestamp = match request.tsa_url.as_deref().map(str::trim).filter(|url| !url.is_empty()) {
            Some(url) => {
                // The authority stamps the certified digest (the file with the
                // certificate stripped), which is what verification checks.
                let digest = pdfcore::certificate::certified_digest(&redacted)?;
                let token = crate::sign::request_timestamp(url, digest.sha256.as_bytes())?;
                let time = pdfcore::timestamp::parse_token_time(&token);
                Some(pdfcore::timestamp::TimestampToken { token, time })
            }
            None => None,
        };
        pdfcore::certificate::build_certificate(&original, &redacted, request.items, timestamp)
    })
    .await
}

/// Embeds the certificate into the redacted PDF (embedded file + XMP) and
/// returns the verification of the file it just wrote.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn redact_certificate_embed(
    path: String,
    certificate: pdfcore::certificate::RedactionCertificate,
) -> Result<pdfcore::certificate::CertificateVerification, PdfError> {
    run_blocking(move || {
        let target = crate::paths::output_file(&path)?;
        let bytes = crate::paths::read_input_file(&path, MAX_DOCUMENT_BYTES)?;
        let embedded = pdfcore::certificate::embed_certificate(&bytes, &certificate)?;
        write_atomic(target.as_path(), &embedded)?;
        pdfcore::certificate::verify_certificate(&embedded)
    })
    .await
}

/// Extracts and verifies the certificate a PDF carries, if any.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn redact_certificate_verify(
    path: String,
) -> Result<pdfcore::certificate::CertificateVerification, PdfError> {
    run_blocking(move || {
        let bytes = crate::paths::read_input_file(&path, MAX_DOCUMENT_BYTES)?;
        pdfcore::certificate::verify_certificate(&bytes)
    })
    .await
}

/// Patterns found on one page, so the UI can show the user what it is about to
/// remove and let them deselect any of it.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn detect_sensitive_text(
    path: String,
    page: u32,
    password: Option<String>,
) -> Result<Vec<pdfcore::redact::RedactionMatch>, PdfError> {
    run_blocking(move || {
        let path = crate::paths::input_file(&path)?.into_path_buf();
        if let Some(pw) = password {
            let cancel = CancelToken::new();
            let (pages, _) = pdfcore::textbox::page_chars(&path, Some(&pw), &[page], 1, &cancel, &|_, _| {})?;
            let chars =
                pages.get(&page).ok_or_else(|| PdfError::Internal(format!("page {page} has no extractable text")))?;
            return Ok(pdfcore::redact::detect_sensitive(chars));
        }
        crate::worker::run_json_decoded(&crate::worker::Job::PdfDetectSensitive { path, page })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectRedactionMatchesRequest {
    pub path: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub case_sensitive: Option<bool>,
    /// 1-based pages; `None` or empty scans the whole document.
    #[serde(default)]
    pub pages: Option<Vec<u32>>,
    /// Also run the built-in sensitive-data detector (KVKK patterns) on every
    /// scanned page, next to the keywords and the regular expression.
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

/// Upper bound on the pages one detection scan walks. An explicit page list is
/// capped the same way, so a huge selection cannot pin the UI.
const MAX_REDACT_SCAN_PAGES: u32 = 5000;

/// Keyword and regular-expression matches for redaction, in page order. The
/// single-page [`detect_sensitive_text`] built-in detector stays separate.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn detect_redaction_matches(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: DetectRedactionMatchesRequest,
) -> Result<Vec<pdfcore::redact::RedactionMatch>, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let path = crate::paths::input_file(&request.path)?;
        let requested: Vec<u32> = request.pages.unwrap_or_default().into_iter().filter(|page| *page >= 1).collect();
        let pages: Vec<u32> = if requested.is_empty() {
            // Every page: the cheap geometry pass only reports page count.
            let total = pdfcore::render::page_geometries(path.as_path(), request.password.as_deref())?.len() as u32;
            (1..=total.min(MAX_REDACT_SCAN_PAGES)).collect()
        } else {
            requested.into_iter().take(MAX_REDACT_SCAN_PAGES as usize).collect()
        };
        let options = pdfcore::redact::PatternOptions {
            keywords: request.keywords,
            pattern: request.pattern,
            case_sensitive: request.case_sensitive.unwrap_or(false),
        };
        let on_page =
            |page: u32, total: u32| emit_progress_simple(progress, "redact.patterns", page as u64, total as u64);
        let (pages_chars, _) = pdfcore::textbox::page_chars(
            path.as_path(),
            request.password.as_deref(),
            &pages,
            MAX_REDACT_SCAN_PAGES,
            cancel,
            &on_page,
        )?;
        let mut matches = Vec::new();
        for chars in pages_chars.values() {
            cancel.check()?;
            if request.auto {
                matches.extend(pdfcore::redact::detect_sensitive(chars));
            }
            // Invalid regex patterns surface here as `InvalidInput`.
            matches.extend(pdfcore::redact::detect_patterns(chars, &options)?);
        }
        Ok(matches)
    })
    .await
}

// ---------------------------------------------------------------------------
// Compare
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareRequest {
    pub left: String,
    pub right: String,
    #[serde(default)]
    pub left_password: Option<String>,
    #[serde(default)]
    pub right_password: Option<String>,
    pub options: pdfcore::compare::CompareOptions,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn compare_pdfs(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: CompareRequest,
) -> Result<pdfcore::compare::CompareReport, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let left = crate::paths::input_file(&request.left)?;
        let right = crate::paths::input_file(&request.right)?;
        pdfcore::compare::compare_pdfs(
            left.as_path(),
            right.as_path(),
            request.left_password.as_deref(),
            request.right_password.as_deref(),
            &request.options,
            progress,
            cancel,
        )
    })
    .await
}

// ---------------------------------------------------------------------------
// Inspector
// ---------------------------------------------------------------------------

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn inspect_document(
    path: String,
    password: Option<String>,
) -> Result<pdfcore::inspect::DocumentInspection, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || match password {
        None => crate::worker::run_json_decoded(&crate::worker::Job::PdfInspect { path }),
        Some(pw) => pdfcore::inspect::inspect_document(&path, Some(&pw)),
    })
    .await
}
