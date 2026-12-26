//! AI table extraction, batch processing queue, text cleanup, and metadata suggestions.

use super::chat::require_consent;
use super::extract::{extract_pages, join_text, AiTextResult};
use super::settings::build_config;
use super::{ai_error, emit_chunk, emit_progress, emit_reasoning};
use crate::jobs::JobRegistry;
use aicore::prompts::{self, SummaryOptions, TranslateOptions};
use aicore::{AiError, CancelToken, ChatMessage, ChatOptions, DeepSeekClient};
use pdfcore::error::{ErrorCode, PdfError};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

// ---------------------------------------------------------------------------
// Structured Invoice & Table Extraction
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiExtractRequest {
    pub path: String,
    #[serde(default)]
    pub pages: Option<Vec<u32>>,
    #[serde(default)]
    pub extra_fields: Vec<String>,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

impl std::fmt::Debug for AiExtractRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiExtractRequest")
            .field("path", &self.path)
            .field("pages", &self.pages)
            .field("extra_fields", &self.extra_fields)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AiTableResult {
    pub rows: Vec<prompts::InvoiceTableRow>,
    pub columns: Vec<String>,
    pub pages: u32,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_extract_table(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiExtractRequest,
) -> Result<AiTableResult, PdfError> {
    let started = std::time::Instant::now();
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    require_consent(request.consent, "sending document text to the provider")?;
    let config = build_config(&app)?;
    let path = crate::paths::input_file(&request.path)?;
    let extracted = extract_pages(
        &app,
        &request.job_id,
        path.as_path(),
        request.password.as_deref(),
        request.pages.as_deref(),
        &cancel,
    )?;
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    let messages = prompts::invoice_extract_prompt(&extracted, &request.extra_fields);
    emit_progress(&app, &request.job_id, "extract_table", 0, 1);
    let mut on_delta = |delta: &str| emit_chunk(&app, &request.job_id, delta);
    let mut on_reasoning = |delta: &str| emit_reasoning(&app, &request.job_id, delta);
    let reply = client
        .chat_stream(&messages, ChatOptions::default(), &cancel, &mut on_delta, &mut on_reasoning)
        .await
        .map_err(ai_error)?;
    let rows = prompts::parse_invoice_extract_reply(&reply).map_err(|e| PdfError::Internal(e.to_string()))?;

    let mut columns = vec![
        "page".to_string(),
        "vendor".to_string(),
        "date".to_string(),
        "invoiceNumber".to_string(),
        "currency".to_string(),
        "subtotal".to_string(),
        "tax".to_string(),
        "total".to_string(),
        "lineItems".to_string(),
    ];
    for row in &rows {
        for key in row.custom_fields.keys() {
            if !columns.contains(key) {
                columns.push(key.clone());
            }
        }
    }
    job_guard.succeed();
    Ok(AiTableResult { rows, columns, pages: extracted.len() as u32, elapsed_ms: started.elapsed().as_millis() as u64 })
}

// ---------------------------------------------------------------------------
// Batch AI Processing Queue
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiBatchItemRequest {
    pub path: String,
    pub action: String, // "summarize" | "translate" | "classify" | "extract"
    pub target_lang: Option<String>,
    pub labels: Option<Vec<String>>,
    /// Password for this item's encrypted source document.
    #[serde(default)]
    pub password: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiBatchRequest {
    pub items: Vec<AiBatchItemRequest>,
    pub job_id: String,
    /// The user accepted that the queued documents are sent to the provider.
    #[serde(default)]
    pub consent: bool,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AiBatchItemResult {
    pub path: String,
    pub action: String,
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
    /// Approximate tokens used (input + output), from character counts.
    #[serde(default)]
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub estimated_tokens: u64,
    /// Approximate cost in USD; 0 when the model's price is unknown.
    #[serde(default)]
    pub estimated_cost_usd: f64,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AiBatchResult {
    pub results: Vec<AiBatchItemResult>,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub total_elapsed_ms: u64,
    /// "completed", "cancelled" or "failed": a run the user stopped, or one
    /// where every item failed, must not look like a completed batch.
    pub status: String,
}

/// How many batch items run at once; a small cap keeps the provider happy and
/// the progress readable.
pub(super) const BATCH_CONCURRENCY: usize = 3;
/// How many times a rate-limited call is retried before it fails.
const BATCH_MAX_RETRIES: u32 = 3;

/// Approximate price per 1M tokens (input, output) for the models we know.
fn price_per_million(model: &str) -> Option<(f64, f64)> {
    let model = model.to_lowercase();
    if model.contains("deepseek") {
        Some((0.27, 1.10))
    } else if model.contains("gpt-4o-mini") {
        Some((0.15, 0.60))
    } else if model.contains("gpt-4o") {
        Some((2.50, 10.0))
    } else if model.contains("claude") {
        Some((3.0, 15.0))
    } else {
        None
    }
}

/// Approximate tokens (chars / 4) and cost in USD. The cost is 0 when the
/// model's price is unknown, so the UI shows only the token estimate.
pub(super) fn estimate_cost(model: &str, input_chars: usize, output_chars: usize) -> (u64, f64) {
    let tokens = ((input_chars + output_chars) as f64 / 4.0).round() as u64;
    let cost = price_per_million(model)
        .map(|(input, output)| {
            (input_chars as f64 / 4.0) / 1_000_000.0 * input + (output_chars as f64 / 4.0) / 1_000_000.0 * output
        })
        .unwrap_or(0.0);
    (tokens, cost)
}

/// The delay before a rate-limited retry: the provider's `Retry-After` when it
/// gave one, otherwise an exponential backoff, capped at a minute.
pub(super) fn retry_delay(retry_after: Option<u64>, attempt: u32) -> u64 {
    retry_after.unwrap_or(2u64.pow(attempt)).min(60)
}

/// Runs a non-streaming completion, retrying a rate limit after the delay the
/// provider asked for (`Retry-After`) or an exponential backoff when it did
/// not say. The cancel token aborts an in-flight request.
async fn chat_with_retry(
    client: &DeepSeekClient,
    messages: &[ChatMessage],
    options: ChatOptions,
    cancel: &CancelToken,
) -> Result<String, AiError> {
    let mut attempt = 0u32;
    loop {
        match client.chat_cancellable(messages, options.clone(), cancel).await {
            Ok(text) => return Ok(text),
            Err(AiError::RateLimited(_, retry_after)) if attempt < BATCH_MAX_RETRIES => {
                tokio::time::sleep(std::time::Duration::from_secs(retry_delay(retry_after, attempt))).await;
                attempt += 1;
            }
            Err(other) => return Err(other),
        }
    }
}

/// Runs one batch item and returns its result.
async fn run_batch_item(
    client: Arc<DeepSeekClient>,
    app: AppHandle,
    job_id: String,
    item: AiBatchItemRequest,
    cancel: CancelToken,
) -> AiBatchItemResult {
    let item_start = std::time::Instant::now();
    let mut item_success = false;
    let mut item_output = None;
    let mut item_error = None;
    let mut input_chars = 0usize;
    let model = client.config().model.clone();

    match crate::paths::input_file(&item.path) {
        Err(error) => item_error = Some(error.to_string()),
        Ok(path) => {
            // The per-item password lets an encrypted source in the queue open.
            match extract_pages(&app, &job_id, path.as_path(), item.password.as_deref(), None, &cancel) {
                Err(error) => item_error = Some(error.to_string()),
                Ok(extracted) => {
                    let text = join_text(&extracted);
                    input_chars = text.chars().count();
                    match item.action.as_str() {
                        "summarize" => {
                            let plan = prompts::summarize_prompt_with_budget(
                                &text,
                                &SummaryOptions::default(),
                                client.config().chunk_chars(),
                            );
                            let mut dummy_p = |_: &str, _: usize, _: usize| {};
                            let mut dummy_d = |_: &str| {};
                            let mut dummy_r = |_: &str| {};
                            match aicore::run_plan(&client, &plan, &cancel, &mut dummy_p, &mut dummy_d, &mut dummy_r)
                                .await
                            {
                                Ok(summary) => {
                                    item_success = true;
                                    item_output = Some(summary);
                                }
                                Err(error) => item_error = Some(ai_error(error).to_string()),
                            }
                        }
                        "translate" => {
                            let target_lang = item.target_lang.clone().unwrap_or_else(|| "tr".into());
                            let opts = TranslateOptions { target_language: target_lang, bilingual: false };
                            let messages = prompts::translate_page_prompt("Document", &text, &opts);
                            match chat_with_retry(&client, &messages, ChatOptions::default(), &cancel).await {
                                Ok(translation) => {
                                    item_success = true;
                                    item_output = Some(translation);
                                }
                                Err(error) => item_error = Some(ai_error(error).to_string()),
                            }
                        }
                        "classify" => {
                            let default_labels = vec![
                                "Invoice".into(),
                                "Contract".into(),
                                "Report".into(),
                                "Form".into(),
                                "Letter".into(),
                                "Other".into(),
                            ];
                            let labels = item.labels.as_ref().unwrap_or(&default_labels);
                            let messages = prompts::classify_document_prompt(&text, labels);
                            match chat_with_retry(
                                &client,
                                &messages,
                                ChatOptions { temperature: Some(0.0), max_tokens: Some(256) },
                                &cancel,
                            )
                            .await
                            {
                                Ok(reply) => {
                                    let parsed = prompts::parse_classification_reply(&reply, "Other");
                                    item_success = true;
                                    item_output = Some(format!("{}: {}", parsed.label, parsed.reason));
                                }
                                Err(error) => item_error = Some(ai_error(error).to_string()),
                            }
                        }
                        "extract" => {
                            let messages = prompts::invoice_extract_prompt(&extracted, &[]);
                            match chat_with_retry(
                                &client,
                                &messages,
                                ChatOptions { temperature: Some(0.0), max_tokens: Some(2048) },
                                &cancel,
                            )
                            .await
                            {
                                Ok(reply) => match prompts::parse_invoice_extract_reply(&reply) {
                                    Ok(rows) => {
                                        item_success = true;
                                        item_output = Some(serde_json::to_string(&rows).unwrap_or(reply));
                                    }
                                    Err(parse_error) => item_error = Some(parse_error.to_string()),
                                },
                                Err(error) => item_error = Some(ai_error(error).to_string()),
                            }
                        }
                        "matrix" => {
                            let default_cols = vec![
                                "Party".into(),
                                "Effective Date".into(),
                                "Liability Cap".into(),
                                "Termination Notice".into(),
                            ];
                            let cols = item.labels.as_ref().filter(|v| !v.is_empty()).unwrap_or(&default_cols);
                            let cols_json = serde_json::to_string(cols).unwrap_or_else(|_| "[]".into());
                            let excerpt: String = text.chars().take(client.config().chunk_chars()).collect();
                            let messages = vec![
                                ChatMessage::system(
                                    "You extract structured comparison fields from a document. Reply ONLY with a valid JSON object whose keys exactly match the requested column names and whose values are concise strings (use \"—\" if not found).",
                                ),
                                ChatMessage::user(format!(
                                    "Columns: {cols_json}\n\nDocument text:\n{excerpt}"
                                )),
                            ];
                            match chat_with_retry(
                                &client,
                                &messages,
                                ChatOptions { temperature: Some(0.0), max_tokens: Some(1536) },
                                &cancel,
                            )
                            .await
                            {
                                Ok(reply) => {
                                    let trimmed = reply.trim();
                                    let stripped = trimmed
                                        .strip_prefix("```json")
                                        .or_else(|| trimmed.strip_prefix("```"))
                                        .map(|s| s.trim().strip_suffix("```").unwrap_or(s).trim())
                                        .unwrap_or(trimmed);
                                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(stripped) {
                                        item_success = true;
                                        item_output = Some(serde_json::to_string(&val).unwrap_or(reply));
                                    } else {
                                        item_success = true;
                                        item_output = Some(reply);
                                    }
                                }
                                Err(error) => item_error = Some(ai_error(error).to_string()),
                            }
                        }
                        other => item_error = Some(format!("Unknown batch action: {other}")),
                    }
                }
            }
        }
    }

    let output_chars = item_output.as_deref().map(|output| output.chars().count()).unwrap_or(0);
    let (estimated_tokens, estimated_cost_usd) = estimate_cost(&model, input_chars, output_chars);
    AiBatchItemResult {
        path: item.path,
        action: item.action,
        success: item_success,
        output: item_output,
        error: item_error,
        elapsed_ms: item_start.elapsed().as_millis() as u64,
        estimated_tokens,
        estimated_cost_usd,
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_batch_run(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiBatchRequest,
) -> Result<AiBatchResult, PdfError> {
    let started = std::time::Instant::now();
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    require_consent(request.consent, "sending document text to the provider")?;
    let config = build_config(&app)?;
    let client = Arc::new(DeepSeekClient::new(config).map_err(ai_error)?);
    let total_items = request.items.len();
    // A bounded pool: at most BATCH_CONCURRENCY items run at once.
    let semaphore = Arc::new(tokio::sync::Semaphore::new(BATCH_CONCURRENCY));
    let mut set = tokio::task::JoinSet::new();
    for (index, item) in request.items.iter().cloned().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let client = client.clone();
        let app_for_task = app.clone();
        let job_id = request.job_id.clone();
        let cancel_for_task = cancel.clone();
        let semaphore = semaphore.clone();
        let stage = format!("{}/{}: {}", index + 1, total_items, item.action);
        let path = item.path.clone();
        let action = item.action.clone();
        set.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok();
            emit_progress(&app_for_task, &job_id, &stage, index as u64, total_items as u64);
            let _ = app_for_task.emit(
                "ai:batch_progress",
                serde_json::json!({ "jobId": &job_id, "index": index, "total": total_items, "path": &path, "action": &action }),
            );
            (index, run_batch_item(client, app_for_task, job_id, item, cancel_for_task).await)
        });
    }
    let mut collected: Vec<(usize, AiBatchItemResult)> = Vec::with_capacity(total_items);
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(entry) => collected.push(entry),
            Err(error) => collected.push((
                usize::MAX,
                AiBatchItemResult {
                    path: String::new(),
                    action: String::new(),
                    success: false,
                    output: None,
                    error: Some(format!("batch task failed: {error}")),
                    elapsed_ms: 0,
                    estimated_tokens: 0,
                    estimated_cost_usd: 0.0,
                },
            )),
        }
    }
    // Completion order varies with the pool; report the original order.
    collected.sort_by_key(|(index, _)| *index);
    let results: Vec<AiBatchItemResult> = collected.into_iter().map(|(_, result)| result).collect();

    // A cancelled run or one where every item failed must not report
    // "completed": the guard only succeeds when the batch actually finished.
    let any_success = results.iter().any(|result| result.success);
    let status = if cancel.is_cancelled() {
        "cancelled"
    } else if !results.is_empty() && !any_success {
        "failed"
    } else {
        "completed"
    };
    if status == "completed" {
        emit_progress(&app, &request.job_id, "done", total_items as u64, total_items as u64);
        job_guard.succeed();
    } else {
        // Dropping the guard without succeed marks the job failed; a job that
        // was cancelled keeps its sticky Cancelled state.
        emit_progress(&app, &request.job_id, status, results.len() as u64, total_items as u64);
    }
    Ok(AiBatchResult { results, total_elapsed_ms: started.elapsed().as_millis() as u64, status: status.to_string() })
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCleanupRequest {
    pub path: String,
    pub pages: Option<Vec<u32>>,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

/// Manual `Debug`; see [`AiSummarizeRequest`] for why the password is redacted.
impl std::fmt::Debug for AiCleanupRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiCleanupRequest")
            .field("path", &self.path)
            .field("pages", &self.pages)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_cleanup_text(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiCleanupRequest,
) -> Result<AiTextResult, PdfError> {
    let started = std::time::Instant::now();
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    require_consent(request.consent, "sending document text to the provider")?;
    let config = build_config(&app)?;
    let model = config.model.clone();
    let path = crate::paths::input_file(&request.path)?;
    let extracted = extract_pages(
        &app,
        &request.job_id,
        path.as_path(),
        request.password.as_deref(),
        request.pages.as_deref(),
        &cancel,
    )?;
    let text = join_text(&extracted);
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    let chunks = prompts::chunk_text(&text, client.config().chunk_chars());
    let mut output = String::new();
    for (index, chunk) in chunks.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(ai_error(AiError::Cancelled));
        }
        emit_progress(&app, &request.job_id, "cleanup", index as u64, chunks.len() as u64);
        let messages = prompts::cleanup_prompt(chunk);
        let cleaned = client
            .chat(&messages, ChatOptions { temperature: Some(0.0), max_tokens: Some(4096) })
            .await
            .map_err(ai_error)?;
        if !output.is_empty() {
            output.push_str("\n\n");
        }
        output.push_str(cleaned.trim());
    }
    job_guard.succeed();
    Ok(AiTextResult {
        text: output.clone(),
        pages: extracted.len() as u32,
        characters: output.chars().count() as u64,
        model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMetadataRequest {
    pub path: String,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

/// Manual `Debug`; see [`AiSummarizeRequest`] for why the password is redacted.
impl std::fmt::Debug for AiMetadataRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiMetadataRequest")
            .field("path", &self.path)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_suggest_metadata(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiMetadataRequest,
) -> Result<prompts::MetadataSuggestion, PdfError> {
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    require_consent(request.consent, "sending document text to the provider")?;
    let config = build_config(&app)?;
    let path = crate::paths::input_file(&request.path)?;
    let extracted = extract_pages(&app, &request.job_id, path.as_path(), request.password.as_deref(), None, &cancel)?;
    let text = join_text(&extracted);
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    let messages: Vec<ChatMessage> = prompts::metadata_prompt(&text);
    emit_progress(&app, &request.job_id, "metadata", 0, 1);
    let reply = client
        .chat(&messages, ChatOptions { temperature: Some(0.0), max_tokens: Some(512) })
        .await
        .map_err(ai_error)?;
    let suggestion = prompts::parse_metadata_reply(&reply)
        .ok_or_else(|| PdfError::coded(ErrorCode::AiInvalidResponse, "The model did not return metadata."))?;
    job_guard.succeed();
    Ok(suggestion)
}
