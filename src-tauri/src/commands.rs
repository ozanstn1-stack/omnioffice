//! Tauri command surface. Each command maps a UI request to one pdfcore
//! operation, forwarding progress events and honoring cancellation.
//!
//! Privacy notes:
//! * Passwords are accepted as parameters but never logged, never persisted.
//! * Only file paths, timestamps and tool names are stored for "recent files".
//! * Everything runs locally in-process (plus bundled pdfium/tesseract/qpdf).

use crate::jobs::{emit_progress, JobRegistry};
use base64::Engine;
use pdfcore::docutil::OverwritePolicy;
use pdfcore::engines::{self, EngineStatus, OcrLanguage};
use pdfcore::error::PdfError;
use pdfcore::pages::SplitMode;
use pdfcore::progress::CancelToken;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

fn policy(value: &Option<String>) -> OverwritePolicy {
    match value.as_deref() {
        Some("replace") => OverwritePolicy::Replace,
        Some("unique_name") => OverwritePolicy::UniqueName,
        _ => OverwritePolicy::Error,
    }
}

async fn run_blocking<T, F>(work: F) -> Result<T, PdfError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, PdfError> + Send + 'static,
{
    // Commands are async; heavy work happens on the blocking pool so the UI
    // thread and the async runtime stay responsive. Await the handle instead
    // of block_on(): blocking inside an async runtime would panic.
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| PdfError::Internal(format!("worker thread failed: {e}")))?
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    pub path: String,
    pub page_count: Option<u32>,
    pub original_bytes: Option<u64>,
    pub output_bytes: Option<u64>,
    #[cfg_attr(feature = "bindings", specta(type = Option<specta_typescript::Number>))]
    pub reduction: Option<f64>,
    pub message: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSpec {
    pub path: String,
    #[serde(default)]
    pub overwrite: Option<String>,
}

impl OutputSpec {
    pub(crate) fn resolve(&self) -> Result<(PathBuf, OverwritePolicy), PdfError> {
        let path = crate::paths::output_file(&self.path)?;
        Ok((path.into_path_buf(), policy(&self.overwrite)))
    }

    /// Validates the input file for commands that carry one alongside the
    /// output spec. Centralized so every such command uses the same rules.
    #[allow(dead_code)]
    pub(crate) fn input(raw: &str) -> Result<PathBuf, PdfError> {
        Ok(crate::paths::input_file(raw)?.into_path_buf())
    }
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thumbnail {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub app_version: String,
    pub core_version: String,
    pub platform: String,
    pub name: String,
}

// ---------------------------------------------------------------------------
// System commands
// ---------------------------------------------------------------------------

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn app_info() -> AppInfo {
    AppInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        core_version: pdfcore::VERSION.to_string(),
        platform: std::env::consts::OS.to_string(),
        name: "OmniOffice".to_string(),
    }
}

/// Probes the local engines. The probe runs `tesseract --version` (a process
/// spawn, tens to hundreds of milliseconds on a cold disk), so it happens on the
/// blocking pool instead of a command thread (E2.3); a failed probe reports
/// "everything missing" rather than a blank panel.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn engine_status() -> EngineStatus {
    tauri::async_runtime::spawn_blocking(engines::engine_status).await.unwrap_or_else(|_| EngineStatus::missing())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ocr_languages() -> Vec<OcrLanguage> {
    engines::ocr_languages()
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn cancel_job(registry: State<'_, JobRegistry>, job_id: String) {
    registry.cancel(&job_id);
}

// ---------------------------------------------------------------------------
// Inspection
// ---------------------------------------------------------------------------

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_info(path: String, password: Option<String>) -> Result<pdfcore::info::PdfInfo, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || match password {
        None => crate::worker::run_json_decoded(&crate::worker::Job::PdfInfo { path }),
        Some(pw) => pdfcore::info::pdf_info(&path, Some(&pw)),
    })
    .await
}

pub(crate) fn render_page_image_sync(
    path: &std::path::Path,
    password: Option<&str>,
    page: u32,
    max_width: u32,
    dpi: f32,
    jpeg_quality: Option<u8>,
) -> Result<Thumbnail, PdfError> {
    let options = pdfcore::render::RenderOptions { dpi, max_width: Some(max_width), max_height: None };
    let rendered = pdfcore::render::render_page(path, password, page, &options)?;
    let format = jpeg_quality.map(|_| "jpeg");
    preview_data_url(&rendered, format, jpeg_quality)
}

fn run_worker_page_image(
    path: PathBuf,
    password: Option<String>,
    page: u32,
    max_width: u32,
    dpi: u32,
    jpeg_quality: Option<u8>,
) -> Result<Thumbnail, PdfError> {
    if let Some(pw) = password {
        return render_page_image_sync(&path, Some(&pw), page, max_width, dpi as f32, jpeg_quality);
    }
    crate::worker::run_json_decoded(&crate::worker::Job::PdfPageImage { path, page, max_width, dpi, jpeg_quality })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn page_thumbnail(
    path: String,
    page: u32,
    max_width: Option<u32>,
    password: Option<String>,
) -> Result<Thumbnail, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || {
        let max_width = max_width.unwrap_or(220).clamp(60, 3000);
        run_worker_page_image(path, password, page, max_width, 96, Some(82))
    })
    .await
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn page_preview(
    path: String,
    page: u32,
    max_width: Option<u32>,
    password: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
) -> Result<Thumbnail, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || {
        let max_width = max_width.unwrap_or(1100).clamp(200, 4000);
        // Render at 600 dpi and let `max_width` cap the raster width (prevents
        // blurry zoom on Android where 96 dpi downscaled before webview zoom).
        let jpeg_quality = match format.as_deref() {
            Some("jpeg") | Some("jpg") => Some(quality.unwrap_or(86)),
            _ => None,
        };
        run_worker_page_image(path, password, page, max_width, 600, jpeg_quality)
    })
    .await
}

/// Encodes a preview or tile as a data URL. Reading mode requests JPEG (much
/// smaller for large pages); the thumbnail/preview default stays lossless PNG.
pub(crate) fn preview_data_url(
    rendered: &pdfcore::render::RenderedPage,
    format: Option<&str>,
    quality: Option<u8>,
) -> Result<Thumbnail, PdfError> {
    let (bytes, mime) = match format {
        Some("jpeg") | Some("jpg") => (
            pdfcore::images::encode_image(rendered, pdfcore::images::ImageFormat::Jpeg, quality.unwrap_or(86), false)?,
            "image/jpeg",
        ),
        _ => (pdfcore::images::encode_image(rendered, pdfcore::images::ImageFormat::Png, 90, false)?, "image/png"),
    };
    let data_url = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    Ok(Thumbnail { data_url, width: rendered.width, height: rendered.height })
}

/// Largest tile edge `page_tile` renders, in pixels.
const MAX_TILE_EDGE: u32 = 1024;

/// Highest tile scale in output pixels per PDF point: the reader's 400 % zoom
/// (96/72 CSS px per point at 100 %) at its 3 device pixel ratio cap.
const MAX_TILE_SCALE: f32 = 4.0 * (96.0 / 72.0) * 3.0;

/// Safety cap for whole-document reads in the certificate commands.
const MAX_DOCUMENT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Renders one tile of a page for the reader's high-zoom overlay: the region
/// `x, y, width, height` (output pixels) of the page as if it were rendered
/// whole at `scale` pixels per point. Past the full-page preview's raster cap
/// the reader keeps that preview as a base layer and lays these tiles over the
/// part of the page on screen. The open document is reused between tiles.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn page_tile(
    path: String,
    page: u32,
    scale: f32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    password: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
) -> Result<Thumbnail, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    // Unlike the preview width, a tile's scale and position are not clamped:
    // a clamped tile would no longer line up with the page underneath it. The
    // small slack absorbs the frontend computing the same bound in f64.
    if !scale.is_finite() || scale <= 0.0 || scale > MAX_TILE_SCALE * 1.001 {
        return Err(PdfError::InvalidInput(format!("tile scale out of range: {scale}")));
    }
    if width == 0 || height == 0 || width > MAX_TILE_EDGE || height > MAX_TILE_EDGE {
        return Err(PdfError::InvalidInput(format!(
            "tile must be 1-{MAX_TILE_EDGE} px per side, got {width}x{height}"
        )));
    }
    run_blocking(move || {
        if password.is_none() {
            let jpeg_quality = match format.as_deref() {
                Some("jpeg") | Some("jpg") => Some(quality.unwrap_or(86)),
                _ => None,
            };
            return crate::worker::run_json_decoded(&crate::worker::Job::PdfPageTile {
                path,
                page,
                scale_bits: scale.to_bits(),
                x,
                y,
                width,
                height,
                jpeg_quality,
            });
        }
        let region = pdfcore::render::PixelRegion { x, y, width, height };
        let rendered = pdfcore::render::render_page_region(&path, password.as_deref(), page, scale, region)?;
        preview_data_url(&rendered, format.as_deref(), quality)
    })
    .await
}

/// Extracts the text layer of a single page (reading mode: "copy page text").
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn page_text(path: String, page: u32, password: Option<String>) -> Result<String, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || match password {
        None => crate::worker::run_json_decoded(&crate::worker::Job::PdfPageText { path, page }),
        Some(pw) => pdfcore::render::extract_page_text(&path, Some(&pw), page),
    })
    .await
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub matches: Vec<pdfcore::render::TextMatch>,
    pub pages_with_matches: u32,
    pub total_matches: u32,
    pub truncated: bool,
}

/// Full-text search over the document's text layer (reading mode).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn search_document(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    path: String,
    query: String,
    match_case: Option<bool>,
    max_results: Option<u32>,
    password: Option<String>,
    job_id: Option<String>,
) -> Result<SearchResponse, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    operation_with_progress(app, registry, job_id, move |progress, cancel| {
        let result = pdfcore::render::search_document(
            &path,
            password.as_deref(),
            &query,
            match_case.unwrap_or(false),
            max_results.unwrap_or(200).clamp(1, 2000),
            cancel,
            &|current, total| {
                progress(pdfcore::progress::ProgressEvent::new("search.page", current as u64, total as u64));
            },
        )?;
        Ok(SearchResponse {
            matches: result.matches,
            pages_with_matches: result.pages_with_matches,
            total_matches: result.total_matches,
            truncated: result.truncated,
        })
    })
    .await
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn check_password(path: String, password: String) -> Result<bool, PdfError> {
    let path = crate::paths::input_file(&path)?.into_path_buf();
    run_blocking(move || pdfcore::security::check_password(&path, &password)).await
}

// ---------------------------------------------------------------------------
// Merge
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRequest {
    pub inputs: Vec<String>,
    pub output: OutputSpec,
    #[serde(default = "default_true")]
    pub preserve_metadata: bool,
    #[serde(default)]
    pub generate_toc: bool,
    #[serde(default)]
    pub toc_title: Option<String>,
    #[serde(default)]
    pub add_bookmarks: bool,
    pub job_id: Option<String>,
}

fn default_true() -> bool {
    true
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn merge_pdfs(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: MergeRequest,
) -> Result<OpResult, PdfError> {
    let job_id = request.job_id.clone().unwrap_or_else(|| "merge".into());
    let (cancel, mut job_guard) = registry.register_managed(&job_id);
    let app_for_progress = app.clone();
    let job_for_progress = job_id.clone();
    let result = run_blocking(move || {
        let progress = move |event: pdfcore::progress::ProgressEvent| {
            emit_progress(&app_for_progress, &job_for_progress, &event);
        };
        let (output, policy) = request.output.resolve()?;
        let inputs: Vec<PathBuf> = request
            .inputs
            .iter()
            .map(|input| crate::paths::input_file(input).map(|path| path.into_path_buf()))
            .collect::<Result<_, _>>()?;
        if inputs.len() < 2 {
            return Err(PdfError::InvalidInput("select at least two PDF files".into()));
        }
        let (path, pages) = pdfcore::merge::merge_files(
            &inputs,
            &output,
            &pdfcore::merge::MergeOptions {
                preserve_metadata: request.preserve_metadata,
                generate_toc: request.generate_toc,
                toc_title: request.toc_title,
                add_bookmarks: request.add_bookmarks,
            },
            policy,
            &progress,
            &cancel,
        )?;
        // D7: the merged PDF records which documents it was made from.
        crate::provenance::attach_pdf_manifest(&path, "merge", &inputs);
        Ok(OpResult {
            path: path.display().to_string(),
            page_count: Some(pages),
            original_bytes: inputs
                .iter()
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .reduce(|a, b| a + b),
            output_bytes: std::fs::metadata(&path).ok().map(|m| m.len()),
            reduction: None,
            message: None,
        })
    })
    .await;
    if result.is_ok() {
        job_guard.succeed();
    }
    result
}

// ---------------------------------------------------------------------------
// Helpers for the async command wrappers
// ---------------------------------------------------------------------------

fn emit_progress_simple(progress: &pdfcore::progress::ProgressCallback, stage: &str, current: u64, total: u64) {
    progress(pdfcore::progress::ProgressEvent::new(stage, current, total));
}

/// Runs a pdfcore operation on the blocking pool with progress + cancel wired
/// to the job registry.
pub(crate) async fn operation_with_progress<T, F>(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    job_id: Option<String>,
    work: F,
) -> Result<T, PdfError>
where
    T: Send + 'static,
    F: FnOnce(&pdfcore::progress::ProgressCallback, &CancelToken) -> Result<T, PdfError> + Send + 'static,
{
    let job_id = job_id.unwrap_or_else(|| format!("job-{}", uuid::Uuid::new_v4()));
    let (cancel, mut job_guard) = registry.register_managed(&job_id);
    let app_for_progress = app.clone();
    let job_for_progress = job_id.clone();
    let result = run_blocking(move || {
        let progress = move |event: pdfcore::progress::ProgressEvent| {
            emit_progress(&app_for_progress, &job_for_progress, &event);
        };
        work(&progress, &cancel)
    })
    .await;
    if result.is_ok() {
        job_guard.succeed();
    }
    result
}

#[path = "commands_pages.rs"]
mod commands_pages;
pub use commands_pages::*;

#[path = "commands_annotate.rs"]
mod commands_annotate;
pub use commands_annotate::*;

#[path = "commands_settings.rs"]
mod commands_settings;
pub use commands_settings::*;

#[cfg(test)]
#[path = "commands_tests.rs"]
mod commands_tests;
