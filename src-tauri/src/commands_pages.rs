//! Page manipulation, compression, OCR, security, conversion, layout, outline, stamps, and imposition commands.

use super::*;

// ---------------------------------------------------------------------------
// Page operations
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagesRequest {
    pub input: String,
    #[serde(default)]
    pub pages: Vec<u32>,
    pub output: OutputSpec,
    #[serde(default)]
    pub selection: Option<String>,
    #[serde(default)]
    pub degrees: Option<i32>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn extract_pages(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PagesRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let pages = validate_pages(input.as_path(), &request)?;
        emit_progress_simple(progress, "extract", 0, 1);
        let path =
            pdfcore::organize::extract_pages(input.as_path(), &pages, &output, policy, request.password.as_deref())?;
        cancel.check()?;
        let pages = pdfcore::info::pdf_info(&path, None).map(|i| i.page_count).unwrap_or(0);
        emit_progress_simple(progress, "extract", 1, 1);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(pages),
            original_bytes: std::fs::metadata(input.as_path()).ok().map(|m| m.len()),
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

fn validate_pages(input: &Path, request: &PagesRequest) -> Result<Vec<u32>, PdfError> {
    if request.pages.is_empty() {
        if let Some(selection) = &request.selection {
            let doc = pdfcore::docutil::load_document(input, request.password.as_deref())?;
            let total = doc.get_pages().len() as u32;
            return pdfcore::pages::parse_page_selection(selection, total);
        }
        return Err(PdfError::InvalidInput("no pages selected".into()));
    }
    Ok(request.pages.clone())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn delete_pages(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PagesRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let pages = validate_pages(input.as_path(), &request)?;
        let path =
            pdfcore::organize::delete_pages(input.as_path(), &pages, &output, policy, request.password.as_deref())?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn rotate_pages(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PagesRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let pages = validate_pages(input.as_path(), &request)?;
        let degrees = request.degrees.unwrap_or(90);
        let path = pdfcore::organize::rotate_pages(
            input.as_path(),
            &pages,
            degrees,
            &output,
            policy,
            request.password.as_deref(),
        )?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    pub input: String,
    pub plan: Vec<pdfcore::docutil::PagePlanItem>,
    pub output: OutputSpec,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

/// Organizer "Apply": order, deletions, duplicates and rotations in one step.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn apply_page_plan(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PlanRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        emit_progress_simple(progress, "organize", 0, 1);
        let path = pdfcore::organize::apply_page_plan(
            input.as_path(),
            &request.plan,
            &output,
            policy,
            request.password.as_deref(),
        )?;
        cancel.check()?;
        emit_progress_simple(progress, "organize", 1, 1);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(request.plan.len() as u32),
            original_bytes: std::fs::metadata(input.as_path()).ok().map(|m| m.len()),
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitRequest {
    pub input: String,
    pub mode: SplitMode,
    pub output_dir: String,
    #[serde(default)]
    pub overwrite: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitResponse {
    pub parts: Vec<pdfcore::organize::SplitPart>,
    pub output_dir: String,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn split_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: SplitRequest,
) -> Result<SplitResponse, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let input = crate::paths::input_file(&request.input)?;
        let output_dir = crate::paths::directory(&request.output_dir, crate::files::FileAccess::ReadWrite)?;
        let parts = pdfcore::organize::split_pdf(
            input.as_path(),
            &request.mode,
            output_dir.as_path(),
            policy(&request.overwrite),
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        Ok(SplitResponse { parts, output_dir: request.output_dir.clone() })
    })
    .await
}

// ---------------------------------------------------------------------------
// Compression
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::compress::CompressOptions,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn estimate_compression(
    input: String,
    options: pdfcore::compress::CompressOptions,
    password: Option<String>,
) -> Result<pdfcore::compress::CompressEstimate, PdfError> {
    run_blocking(move || {
        let input = crate::paths::input_file(&input)?;
        pdfcore::compress::estimate_compression(input.as_path(), &options, password.as_deref())
    })
    .await
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn compress_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: CompressRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let result = pdfcore::compress::compress_pdf(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        Ok(OpResult {
            path: result.path.clone(),
            page_count: None,
            original_bytes: Some(result.original_bytes),
            output_bytes: Some(result.output_bytes),
            reduction: Some(result.reduction),
            message: None,
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// OCR
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::ocr::OcrOptions,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ocr_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: OcrRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let result = pdfcore::ocr::ocr_pdf(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        // D7: the OCR output records the scanned document it came from.
        crate::provenance::attach_pdf_manifest(
            &std::path::PathBuf::from(&result.path),
            "ocr",
            &[input.as_path().to_path_buf()],
        );
        Ok(OpResult {
            path: result.path.clone(),
            page_count: Some(result.pages_processed),
            original_bytes: std::fs::metadata(input.as_path()).ok().map(|m| m.len()),
            output_bytes: std::fs::metadata(&result.path).ok().map(|m| m.len()),
            reduction: None,
            message: Some(format!(
                "{} pages, {} characters, {} ms",
                result.pages_processed, result.characters, result.duration_ms
            )),
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Security
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectRequest {
    pub input: String,
    pub output: OutputSpec,
    pub user_password: String,
    pub owner_password: String,
    #[serde(default = "default_true")]
    pub allow_printing: bool,
    #[serde(default = "default_true")]
    pub allow_copying: bool,
    #[serde(default = "default_true")]
    pub allow_editing: bool,
    #[serde(default = "default_true")]
    pub allow_commenting: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn protect_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: ProtectRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let path = pdfcore::security::protect_pdf(
            input.as_path(),
            &output,
            &pdfcore::security::ProtectOptions {
                user_password: request.user_password.clone(),
                owner_password: request.owner_password.clone(),
                allow_printing: request.allow_printing,
                allow_copying: request.allow_copying,
                allow_editing: request.allow_editing,
                allow_commenting: request.allow_commenting,
            },
            policy,
            request.password.as_deref(),
        )?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockRequest {
    pub input: String,
    pub output: OutputSpec,
    pub password: String,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn unlock_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: UnlockRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let path = pdfcore::security::unlock_pdf(input.as_path(), &output, &request.password, policy)?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Conversion
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToImagesRequest {
    pub input: String,
    pub output_dir: String,
    pub format: pdfcore::images::ImageFormat,
    #[serde(default = "default_dpi")]
    pub dpi: u32,
    #[serde(default = "default_quality")]
    pub jpeg_quality: u8,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default = "default_prefix")]
    pub name_prefix: String,
    #[serde(default)]
    pub pages: Vec<u32>,
    #[serde(default)]
    pub overwrite: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

fn default_dpi() -> u32 {
    150
}
fn default_quality() -> u8 {
    90
}
fn default_prefix() -> String {
    "page".into()
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToImagesResponse {
    pub files: Vec<pdfcore::convert::ImageOutput>,
    pub total_bytes: u64,
    pub dpi: u32,
    pub format: String,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_to_images(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PdfToImagesRequest,
) -> Result<PdfToImagesResponse, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let input = crate::paths::input_file(&request.input)?;
        let output_dir = crate::paths::directory(&request.output_dir, crate::files::FileAccess::ReadWrite)?;
        let result = pdfcore::convert::pdf_to_images(
            input.as_path(),
            output_dir.as_path(),
            request.format,
            request.dpi,
            request.jpeg_quality,
            request.grayscale,
            &request.name_prefix,
            &request.pages,
            policy(&request.overwrite),
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        Ok(PdfToImagesResponse {
            files: result.files,
            total_bytes: result.total_bytes,
            dpi: result.dpi,
            format: result.format,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagesToPdfRequest {
    pub items: Vec<pdfcore::images::ImageItem>,
    pub output: OutputSpec,
    pub options: pdfcore::images::ImageToPdfOptions,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn images_to_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: ImagesToPdfRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let items: Vec<pdfcore::images::ImageItem> = request
            .items
            .iter()
            .map(|item| {
                Ok(pdfcore::images::ImageItem {
                    path: crate::paths::input_file(&item.path)?.into_path_buf().to_string_lossy().to_string(),
                    rotation_delta: item.rotation_delta,
                })
            })
            .collect::<Result<_, PdfError>>()?;
        let path = pdfcore::images::images_to_pdf(&items, &request.options, &output, policy, progress, cancel)?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(items.len() as u32),
            original_bytes: items
                .iter()
                .filter_map(|i| std::fs::metadata(&i.path).ok())
                .map(|m| m.len())
                .reduce(|a, b| a + b),
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Layout / metadata / stamps
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResizeRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::pagelayout::ResizeOptions,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn resize_pages(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: ResizeRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let path = pdfcore::pagelayout::resize_pages(
            input.as_path(),
            &output,
            &request.options,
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
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropRequest {
    pub input: String,
    pub output: OutputSpec,
    pub crops: Vec<pdfcore::pagelayout::CropItem>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn crop_pages(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: CropRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let path = pdfcore::pagelayout::crop_pages(
            input.as_path(),
            &output,
            &request.crops,
            policy,
            request.password.as_deref(),
        )?;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: None,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataRequest {
    pub input: String,
    pub output: OutputSpec,
    pub metadata: pdfcore::metadata::PdfMetadata,
    #[serde(default)]
    pub remove: bool,
    /// Keep existing signatures by appending the change as a new revision
    /// (default on). Removing metadata cannot be expressed that way, so it
    /// always rewrites - and says so in the result message.
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn edit_metadata(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: MetadataRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // Appending a revision keeps every signature meaningful: each one still
        // covers exactly the bytes it signed. A removal cannot be expressed as
        // an appended revision, so it falls back to a rewrite (and reports what
        // that cost).
        if signatures > 0 && request.keep_signatures && !request.remove {
            let updated = pdfcore::metadata::edit_metadata_incremental(&bytes, &request.metadata)?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the change was appended as a new revision"
                )),
            });
        }

        let path = pdfcore::metadata::edit_metadata_file(
            input.as_path(),
            &output,
            &request.metadata,
            request.remove,
            policy,
            request.password.as_deref(),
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
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberingRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::numbering::NumberingOptions,
    /// Keep existing signatures by appending the numbers as a new revision
    /// (default on).
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn add_page_numbers(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: NumberingRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // Page numbers are additive: appending them as a new revision keeps
        // every existing signature valid.
        if signatures > 0 && request.keep_signatures {
            let updated = pdfcore::numbering::numbering_pdf_incremental(&bytes, &request.options)?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the page numbers were appended as a new revision"
                )),
            });
        }

        let path = pdfcore::numbering::add_page_numbers(
            input.as_path(),
            &output,
            &request.options,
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
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::watermark::WatermarkOptions,
    /// Keep existing signatures by appending the watermark as a new revision
    /// (default on).
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn watermark_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: WatermarkRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // A watermark is additive: appending it as a new revision keeps every
        // existing signature valid and visible as "what was signed".
        if signatures > 0 && request.keep_signatures {
            let updated = pdfcore::watermark::watermark_pdf_incremental(&bytes, &request.options)?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the watermark was appended as a new revision"
                )),
            });
        }

        let path = pdfcore::watermark::add_watermark(
            input.as_path(),
            &output,
            &request.options,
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
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotateRequest {
    pub input: String,
    pub output: OutputSpec,
    pub annotations: Vec<pdfcore::annotate::Annotation>,
    /// Keep existing signatures by appending the stamp as a new revision
    /// (default on).
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn annotate_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AnnotateRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // A stamp is additive: appending it as a new revision keeps every
        // existing signature valid and visible as "what was signed".
        if signatures > 0 && request.keep_signatures {
            let updated = pdfcore::annotate::annotate_pdf_incremental(&bytes, &request.annotations)?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the stamp was appended as a new revision"
                )),
            });
        }

        let path = pdfcore::annotate::annotate_pdf(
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

// ---------------------------------------------------------------------------
// Document finishing (outline, stamps, N-up)
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetOutlineRequest {
    pub input: String,
    pub output: OutputSpec,
    pub entries: Vec<pdfcore::inspect::OutlineEntry>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

/// Writes the document outline (bookmarks) as a new revision, so existing
/// signatures stay valid. An empty entry list removes the outline.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_set_outline(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: SetOutlineRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, _cancel| {
        let (output, policy) = request.output.resolve()?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let updated = pdfcore::inspect::write_outline(&bytes, &request.entries)?;
        let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
        pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
        // Encrypted input is refused by the core (`PasswordRequired`); a
        // password would have to be applied before the bytes are re-encoded.
        let _ = request.password;
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: None,
            original_bytes: Some(bytes.len() as u64),
            output_bytes: Some(updated.len() as u64),
            reduction: None,
            message: Some(match request.entries.len() {
                0 => "the outline was removed".to_string(),
                1 => "1 outline entry written".to_string(),
                count => format!("{count} outline entries written"),
            }),
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StampRequest {
    pub input: String,
    pub output: OutputSpec,
    #[serde(default)]
    pub header_footer: Option<pdfcore::stamp::HeaderFooterOptions>,
    #[serde(default)]
    pub bates: Option<pdfcore::stamp::BatesOptions>,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
    /// Keep existing signatures by appending the stamps as a new revision
    /// (default on).
    #[serde(default = "default_true")]
    pub keep_signatures: bool,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn stamp_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: StampRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let bytes = crate::paths::read_input_file(&request.input, 2u64 * 1024 * 1024 * 1024)?;
        let signatures = pdfcore::incremental::signature_count(&bytes);

        // A stamp is additive: appending it as a new revision keeps every
        // existing signature valid and visible as "what was signed".
        if signatures > 0 && request.keep_signatures {
            let updated =
                pdfcore::stamp::stamp_pdf_incremental(&bytes, request.header_footer.as_ref(), request.bates.as_ref())?;
            let path = pdfcore::docutil::resolve_output_path(&output, policy)?;
            pdfcore::docutil::write_bytes_atomic(&path, &updated)?;
            return Ok(OpResult {
                path: path.display().to_string(),
                page_count: None,
                original_bytes: Some(bytes.len() as u64),
                output_bytes: Some(updated.len() as u64),
                reduction: None,
                message: Some(format!(
                    "{signatures} signature(s) preserved - the stamps were appended as a new revision"
                )),
            });
        }

        let path = pdfcore::stamp::stamp_pdf(
            input.as_path(),
            &output,
            request.header_footer.as_ref(),
            request.bates.as_ref(),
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
pub struct NupRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::nup::NupOptions,
    #[serde(default)]
    pub password: Option<String>,
    pub job_id: Option<String>,
}

/// N-up sheets and saddle-stitch booklets.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn nup_pdf(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: NupRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let original_bytes = std::fs::metadata(input.as_path()).ok().map(|m| m.len());
        let path = pdfcore::nup::nup_pdf(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
            progress,
            cancel,
        )?;
        cancel.check()?;
        let page_count = pdfcore::info::pdf_info(&path, None).map(|info| info.page_count).unwrap_or(0);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(page_count),
            original_bytes,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookletRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::booklet::BookletOptions,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub job_id: Option<String>,
}

/// Saddle-stitch booklet imposition (LTR or RTL).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_booklet(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: BookletRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let original_bytes = std::fs::metadata(input.as_path()).ok().map(|m| m.len());
        let path = pdfcore::booklet::make_booklet(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
        )?;
        cancel.check()?;
        let page_count = pdfcore::info::pdf_info(&path, None).map(|info| info.page_count).unwrap_or(0);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(page_count),
            original_bytes,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosterRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::booklet::PosterOptions,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub job_id: Option<String>,
}

/// Tiled multi-page poster imposition with optional corner cut marks.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_poster(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: PosterRequest,
) -> Result<OpResult, PdfError> {
    operation_with_progress(app, registry, request.job_id.clone(), move |_progress, cancel| {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        let original_bytes = std::fs::metadata(input.as_path()).ok().map(|m| m.len());
        let path = pdfcore::booklet::make_poster(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
        )?;
        cancel.check()?;
        let page_count = pdfcore::info::pdf_info(&path, None).map(|info| info.page_count).unwrap_or(0);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(page_count),
            original_bytes,
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityFixRequest {
    pub input: String,
    pub output: OutputSpec,
    pub options: pdfcore::accessibility::AccessibilityFixOptions,
    #[serde(default)]
    pub password: Option<String>,
}

/// 1-click PDF accessibility metadata fixer (`/Lang`, `/DisplayDocTitle`, `/MarkInfo`, `/Info /Title`).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_fix_accessibility(
    request: AccessibilityFixRequest,
) -> Result<pdfcore::accessibility::AccessibilityFixReport, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let (output, policy) = request.output.resolve()?;
        let input = crate::paths::input_file(&request.input)?;
        pdfcore::accessibility::fix_accessibility_metadata(
            input.as_path(),
            &output,
            &request.options,
            policy,
            request.password.as_deref(),
        )
    })
    .await
    .map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}
