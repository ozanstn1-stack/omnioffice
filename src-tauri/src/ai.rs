//! AI assistant commands backed by the DeepSeek API.
//!
//! Privacy model (important):
//! * This is the only part of the application that uses the network.
//! * Nothing is sent unless the user explicitly runs an AI action.
//! * Only the extracted document text is transmitted - never the file itself,
//!   never passwords, never metadata beyond what the prompt needs.
//! * The API key is stored with DPAPI on Windows and is never logged.
//!
//! Every action emits `ai:progress` events and streams the answer through
//! `ai:chunk` events so the UI can render text while it is generated.

use crate::jobs::JobRegistry;
use aicore::{AiError, DeepSeekClient};
use pdfcore::error::{ErrorCode, PdfError};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Safety cap for pathological documents; the real limit is the configured
/// context budget (up to 1M tokens).
const MAX_PAGES_FOR_CONTEXT: u32 = 2_000;
const MIN_TEXT_CHARS: usize = 20;
/// Upper bound on the text held in memory for one AI request. A pathological
/// document cannot make extraction allocate without limit.
const MAX_TOTAL_CHARS: usize = 4_000_000;

fn ai_error(error: AiError) -> PdfError {
    let code = match error {
        AiError::MissingApiKey => ErrorCode::AiNotConfigured,
        AiError::InvalidApiKey(_) => ErrorCode::AiInvalidKey,
        AiError::RateLimited(..) => ErrorCode::AiRateLimited,
        AiError::InsufficientBalance(_) => ErrorCode::AiInsufficientBalance,
        AiError::Network(_) => ErrorCode::AiNetwork,
        AiError::Cancelled => ErrorCode::Cancelled,
        AiError::NoText => ErrorCode::AiNoText,
        AiError::TooLarge => ErrorCode::AiTooLarge,
        AiError::Server(_, _) => ErrorCode::AiServerError,
        AiError::InvalidResponse(_) | AiError::Truncated(_) => ErrorCode::AiInvalidResponse,
        AiError::ProviderUnreachable(_) => ErrorCode::AiNetwork,
        AiError::InvalidBaseUrl(_) => ErrorCode::InvalidInput,
        AiError::Unsupported(_) => ErrorCode::Unsupported,
    };
    PdfError::coded(code, error.to_string())
}

// ---------------------------------------------------------------------------
// Shared plumbing
// ---------------------------------------------------------------------------

fn emit_progress(app: &AppHandle, job_id: &str, stage: &str, current: u64, total: u64) {
    let _ = app.emit(
        "ai:progress",
        serde_json::json!({ "jobId": job_id, "stage": stage, "current": current, "total": total }),
    );
}

fn emit_chunk(app: &AppHandle, job_id: &str, delta: &str) {
    let _ = app.emit("ai:chunk", serde_json::json!({ "jobId": job_id, "delta": delta, "kind": "content" }));
}

/// Thinking-mode deltas are streamed separately so the UI can show them as a
/// dimmed trace instead of mixing them into the answer.
fn emit_reasoning(app: &AppHandle, job_id: &str, delta: &str) {
    let _ = app.emit("ai:chunk", serde_json::json!({ "jobId": job_id, "delta": delta, "kind": "reasoning" }));
}

/// Maps an office engine error to the app error type without losing the
/// engine's own user-facing message.
fn office_error(error: officecore::OfficeError) -> PdfError {
    let code = match error.code.as_str() {
        "unsupported_format" | "unsupported_feature" => ErrorCode::Unsupported,
        "not_found" => ErrorCode::NotFound,
        "permission_denied" => ErrorCode::PermissionDenied,
        "too_large" => ErrorCode::AiTooLarge,
        "cancelled" => ErrorCode::Cancelled,
        "corrupt_document" | "zip_bomb" | "encoding_error" => ErrorCode::CorruptPdf,
        "invalid_argument" | "invalid_path" => ErrorCode::InvalidInput,
        _ => ErrorCode::Internal,
    };
    PdfError::coded(code, error.message)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_cancel(registry: State<'_, JobRegistry>, job_id: String) {
    registry.cancel(&job_id);
}

/// Saves an AI result as a text/Markdown file (with the usual overwrite rules).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_save_output(path: String, text: String, overwrite: Option<String>) -> Result<String, PdfError> {
    let policy = match overwrite.as_deref() {
        Some("replace") => pdfcore::docutil::OverwritePolicy::Replace,
        Some("unique_name") => pdfcore::docutil::OverwritePolicy::UniqueName,
        _ => pdfcore::docutil::OverwritePolicy::Error,
    };
    let path = crate::paths::output_file(&path)?;
    let target = pdfcore::docutil::resolve_output_path(path.as_path(), policy)?;
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(PdfError::from_io)?;
        }
    }
    pdfcore::docutil::write_bytes_atomic(&target, text.as_bytes())?;
    Ok(target.display().to_string())
}

/// Model ids offered in the settings dropdown (id + human label).
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelOption {
    pub id: String,
    pub label: String,
    pub recommended: bool,
}

/// Static fallback list (used before a provider answers, or when discovery is
/// unavailable). The live list comes from [`ai_discover_models`].
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_models(provider: Option<String>) -> Vec<AiModelOption> {
    let kind = provider.as_deref().map(provider_kind).unwrap_or_default();
    let default_model = match kind {
        aicore::ProviderKind::Anthropic => aicore::ANTHROPIC_DEFAULT_MODEL,
        _ => aicore::DEFAULT_MODEL,
    };
    aicore::suggested_models(kind)
        .iter()
        .map(|(id, label)| AiModelOption {
            id: (*id).to_string(),
            label: (*label).to_string(),
            recommended: *id == default_model,
        })
        .collect()
}

/// Result of a live model lookup. `models` is empty when the provider does not
/// expose a listing (the UI then keeps its fallback list). `message` explains
/// what happened without ever containing a key.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiDiscoveredModels {
    pub models: Vec<AiModelOption>,
    pub discovered: bool,
    pub message: String,
}

/// Asks the configured provider which models it currently serves. Best-effort:
/// a provider that does not answer returns `discovered: false` with an empty
/// list and the settings screen keeps its static suggestions. This removes the
/// hard-coded assumption that only the models in `SUGGESTED_MODELS` exist.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_discover_models(app: AppHandle) -> Result<AiDiscoveredModels, PdfError> {
    let config = build_config(&app)?;
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    match client.discover_models().await {
        Ok(models) if !models.is_empty() => Ok(AiDiscoveredModels {
            models: models
                .into_iter()
                .map(|model| AiModelOption { recommended: false, id: model.id, label: model.label.unwrap_or_default() })
                .collect(),
            discovered: true,
            message: String::new(),
        }),
        Ok(_) => Ok(AiDiscoveredModels {
            models: Vec::new(),
            discovered: false,
            message: "The provider did not list any models; using the built-in suggestions.".to_string(),
        }),
        Err(error) => {
            Ok(AiDiscoveredModels { models: Vec::new(), discovered: false, message: ai_error(error).to_string() })
        }
    }
}

/// Also referenced by the UI to know if AI features are worth showing.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiExamplePrompts {
    pub summarize: Vec<String>,
    pub ask: Vec<String>,
    pub translate_targets: Vec<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_example_prompts() -> AiExamplePrompts {
    AiExamplePrompts {
        summarize: vec![
            "Summarize this document".into(),
            "List the action items and deadlines".into(),
            "Extract all amounts and dates".into(),
        ],
        ask: vec![
            "What is the total amount?".into(),
            "Who signed this document?".into(),
            "What are the payment terms?".into(),
        ],
        translate_targets: vec![
            "tr".into(),
            "en".into(),
            "de".into(),
            "fr".into(),
            "es".into(),
            "ar".into(),
            "ru".into(),
        ],
    }
}

pub mod edit;

pub mod batch;
pub mod chat;
pub mod extract;
pub mod settings;

pub use batch::*;
pub use chat::*;
pub use extract::*;
pub use settings::*;

#[cfg(test)]
mod tests;
