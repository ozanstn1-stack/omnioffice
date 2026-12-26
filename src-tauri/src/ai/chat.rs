//! AI summarize, translate, ask, multi-turn chat, and saved thread storage.

use super::extract::{extract_pages, join_text, AiTextResult};
use super::settings::{build_config, config_dir};
use super::{ai_error, emit_chunk, emit_progress, emit_reasoning};
use crate::jobs::JobRegistry;
use aicore::prompts::{self, SummaryOptions, TranslateOptions};
use aicore::{AiError, ChatOptions, DeepSeekClient};
use pdfcore::error::PdfError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, State};

// ---------------------------------------------------------------------------
// Summarize
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSummarizeRequest {
    pub path: String,
    pub options: SummaryOptions,
    pub pages: Option<Vec<u32>>,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

/// Manual `Debug`: the derived one would print the document password into any
/// log line or error context that formats the request.
impl std::fmt::Debug for AiSummarizeRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiSummarizeRequest")
            .field("path", &self.path)
            .field("options", &self.options)
            .field("pages", &self.pages)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_summarize(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiSummarizeRequest,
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
    let plan = prompts::summarize_prompt_with_budget(&text, &request.options, client.config().chunk_chars());

    emit_progress(&app, &request.job_id, "generate", 0, 1);
    let mut on_delta = |delta: &str| emit_chunk(&app, &request.job_id, delta);
    let mut on_reasoning = |delta: &str| emit_reasoning(&app, &request.job_id, delta);
    let mut on_progress = |stage: &str, current: usize, total: usize| {
        emit_progress(&app, &request.job_id, stage, current as u64, total as u64)
    };
    let result = aicore::run_plan(&client, &plan, &cancel, &mut on_progress, &mut on_delta, &mut on_reasoning).await;
    let summary = result.map_err(ai_error)?;
    job_guard.succeed();

    Ok(AiTextResult {
        text: summary,
        pages: extracted.len() as u32,
        characters: text.len() as u64,
        model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------------------------------------------------------------------------
// Translate
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiTranslateRequest {
    pub path: String,
    pub options: TranslateOptions,
    pub pages: Option<Vec<u32>>,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

/// Manual `Debug`; see [`AiSummarizeRequest`] for why the password is redacted.
impl std::fmt::Debug for AiTranslateRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiTranslateRequest")
            .field("path", &self.path)
            .field("options", &self.options)
            .field("pages", &self.pages)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_translate(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiTranslateRequest,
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
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    let total = extracted.len();
    let mut output = String::new();
    let mut characters = 0u64;

    for (index, (page, text)) in extracted.iter().enumerate() {
        if cancel.is_cancelled() {
            // The guard marks the (already Cancelled) record terminal on drop.
            return Err(ai_error(AiError::Cancelled));
        }
        emit_progress(&app, &request.job_id, "translate", index as u64, total as u64);
        let header = format!("## Page {page}\n\n");
        if !output.is_empty() {
            output.push_str("\n\n");
        }
        output.push_str(&header);
        let messages = prompts::translate_page_prompt(&format!("Page {page}"), text, &request.options);
        let mut on_delta = |delta: &str| emit_chunk(&app, &request.job_id, delta);
        let mut on_reasoning = |delta: &str| emit_reasoning(&app, &request.job_id, delta);
        let translated = client
            .chat_stream(&messages, ChatOptions::default(), &cancel, &mut on_delta, &mut on_reasoning)
            .await
            .map_err(ai_error)?;
        output.push_str(translated.trim());
        characters += translated.chars().count() as u64;
    }
    emit_progress(&app, &request.job_id, "translate", total as u64, total as u64);
    job_guard.succeed();
    Ok(AiTextResult {
        text: output,
        pages: total as u32,
        characters,
        model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------------------------------------------------------------------------
// Ask the document / cleanup / metadata
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiAskRequest {
    pub path: String,
    pub question: String,
    pub password: Option<String>,
    pub job_id: String,
    #[serde(default)]
    pub consent: bool,
}

/// Manual `Debug`; see [`AiSummarizeRequest`] for why the password is redacted.
impl std::fmt::Debug for AiAskRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiAskRequest")
            .field("path", &self.path)
            .field("question", &self.question)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_ask(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiAskRequest,
) -> Result<AiTextResult, PdfError> {
    let started = std::time::Instant::now();
    // Register first so the guard marks a validation failure terminal too.
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    if request.question.trim().is_empty() {
        return Err(PdfError::InvalidInput("Enter a question.".into()));
    }
    require_consent(request.consent, "sending document text to the provider")?;
    let config = build_config(&app)?;
    let model = config.model.clone();
    let path = crate::paths::input_file(&request.path)?;
    let extracted = extract_pages(&app, &request.job_id, path.as_path(), request.password.as_deref(), None, &cancel)?;
    let selected = prompts::select_relevant_pages(&extracted, &request.question, config.chunk_chars());
    let context = selected.iter().map(|(page, text)| format!("[page {page}]\n{text}")).collect::<Vec<_>>().join("\n\n");
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    let messages = prompts::ask_prompt(&context, &request.question);
    emit_progress(&app, &request.job_id, "generate", 0, 1);
    let mut on_delta = |delta: &str| emit_chunk(&app, &request.job_id, delta);
    let mut on_reasoning = |delta: &str| emit_reasoning(&app, &request.job_id, delta);
    let answer = client
        .chat_stream(&messages, ChatOptions::default(), &cancel, &mut on_delta, &mut on_reasoning)
        .await
        .map_err(ai_error)?;
    job_guard.succeed();
    Ok(AiTextResult {
        text: answer,
        pages: selected.len() as u32,
        characters: context.len() as u64,
        model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------------------------------------------------------------------------
// Document Chat with Citations & Multi-Turn History
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatRequest {
    pub path: Option<String>,
    pub question: String,
    #[serde(default)]
    pub history: Vec<prompts::DocChatMessage>,
    #[serde(default = "default_chat_scope")]
    pub scope: String, // "document" | "page" | "selection" | "vault"
    pub page: Option<u32>,
    pub selection: Option<String>,
    #[serde(default)]
    pub send_image: bool,
    pub password: Option<String>,
    pub job_id: String,
    /// The user accepted that the document text leaves the app. The backend
    /// refuses to run without it, so the consent is enforced on both sides.
    #[serde(default)]
    pub consent: bool,
    /// The user accepted the vault scope (all library documents are queried).
    #[serde(default)]
    pub vault_consent: bool,
    /// The user accepted that text is embedded (a third-party embedding model).
    #[serde(default)]
    pub embedding_consent: bool,
    /// The user accepted that a rendered page image is sent.
    #[serde(default)]
    pub image_consent: bool,
}

/// The backend half of the consent gate: the frontend already disables the
/// action, and this makes the refusal authoritative.
pub(super) fn require_consent(value: bool, what: &str) -> Result<(), PdfError> {
    if value {
        Ok(())
    } else {
        Err(PdfError::InvalidInput(format!("Consent is required before {what}.")))
    }
}

fn default_chat_scope() -> String {
    "document".to_string()
}

impl std::fmt::Debug for AiChatRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiChatRequest")
            .field("path", &self.path)
            .field("question", &self.question)
            .field("history_len", &self.history.len())
            .field("scope", &self.scope)
            .field("page", &self.page)
            .field("send_image", &self.send_image)
            .field("password", &self.password.as_ref().map(|_| "**REDACTED**"))
            .field("job_id", &self.job_id)
            .finish()
    }
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AiCitation {
    pub page: u32,
    pub snippet: String,
    pub score: f32,
    pub cited: bool,
    /// The page was retrieved **and** the model's quote matches its text.
    #[serde(default)]
    pub verified: bool,
    /// The short quote the model attached to this citation.
    #[serde(default)]
    pub quote: String,
    /// The source document's path, so a click opens the right file (empty for
    /// an older saved thread).
    #[serde(default)]
    pub path: String,
    /// Where inside the document the source is: `page 3`, `paragraph 12`,
    /// `Sheet1!A1:B7`, `slide 4`.
    #[serde(default)]
    pub location: String,
}

/// The source behind one retrieved context block, aligned with
/// `retrieved_pages` so a citation can point at the right document.
#[derive(Clone, Default)]
struct CitationSource {
    path: String,
    location: String,
    page: u32,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResult {
    pub answer: String,
    pub citations: Vec<AiCitation>,
    pub retrieval_mode: String, // "hybrid" | "keyword"
    pub model: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
    /// Set when a requested page image could not be rendered, encoded or sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// Largest page-image width sent to a vision model.
const VISION_MAX_WIDTH: u32 = 1600;
/// Largest encoded page image (JPEG bytes) sent to a vision model.
const VISION_MAX_BYTES: usize = 4 * 1024 * 1024;

/// The page number inside a vault location label (`page 3` -> 3); 0 when the
/// location is not a page (a paragraph, a sheet range, a slide).
pub(super) fn page_from_location(location: &str) -> u32 {
    let lower = location.to_ascii_lowercase();
    lower
        .strip_prefix("page ")
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse::<u32>().ok())
        .unwrap_or(0)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_chat(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: AiChatRequest,
) -> Result<AiChatResult, PdfError> {
    let started = std::time::Instant::now();
    let (cancel, mut job_guard) = registry.register_ai_managed(&request.job_id);
    if request.question.trim().is_empty() {
        return Err(PdfError::InvalidInput("Enter a question.".into()));
    }
    // Consent is enforced here as well as in the UI.
    require_consent(request.consent, "sending document text to the provider")?;
    if request.scope == "vault" {
        require_consent(request.vault_consent, "querying the whole vault")?;
        require_consent(request.embedding_consent, "embedding document text")?;
    }
    if request.send_image {
        require_consent(request.image_consent, "sending a rendered page image")?;
    }
    let config = build_config(&app)?;
    let model = config.model.clone();
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    // A `system` role in the client history is never accepted, and the history
    // is trimmed to the context budget before it is sent.
    let history = aicore::prompts::sanitize_history(&request.history, aicore::prompts::HISTORY_BUDGET_CHARS);

    let mut citations = Vec::new();
    let mut retrieval_mode = "keyword".to_string();
    let mut vision_warning: Option<String> = None;
    let messages;
    let mut retrieved_pages: Vec<(u32, String)> = Vec::new();
    let mut sources: Vec<CitationSource> = Vec::new();

    match request.scope.as_str() {
        "page" => {
            let page_num = request.page.unwrap_or(1);
            if let Some(path_str) = &request.path {
                let path = crate::paths::input_file(path_str)?;
                let extracted = extract_pages(
                    &app,
                    &request.job_id,
                    path.as_path(),
                    request.password.as_deref(),
                    Some(&[page_num]),
                    &cancel,
                )?;
                retrieved_pages = extracted;
                sources = retrieved_pages
                    .iter()
                    .map(|(page, _)| CitationSource {
                        path: path.as_path().to_string_lossy().to_string(),
                        location: format!("page {page}"),
                        page: *page,
                    })
                    .collect();
                let mut wire_msgs = prompts::doc_chat_messages(&request.question, &retrieved_pages, &history);

                if request.send_image {
                    let extension = path.as_path().extension().map(|v| v.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if extension != "pdf" {
                        vision_warning = Some("Image input is only available for PDF pages.".to_string());
                    } else {
                        // Render at a bounded width and retry smaller when the
                        // encoded image would exceed the byte cap.
                        let mut attached = false;
                        for dpi in [150.0_f32, 110.0, 80.0] {
                            let render_opts = pdfcore::render::RenderOptions {
                                dpi,
                                max_width: Some(VISION_MAX_WIDTH),
                                max_height: None,
                            };
                            let rendered =
                                match pdfcore::render::render_page(path.as_path(), request.password.as_deref(), page_num, &render_opts)
                                {
                                    Ok(rendered) => rendered,
                                    Err(error) => {
                                        vision_warning = Some(format!("The page image could not be rendered: {error}"));
                                        break;
                                    }
                                };
                            let bytes =
                                match pdfcore::images::encode_image(&rendered, pdfcore::images::ImageFormat::Jpeg, 80, false) {
                                    Ok(bytes) => bytes,
                                    Err(error) => {
                                        vision_warning = Some(format!("The page image could not be encoded: {error}"));
                                        break;
                                    }
                                };
                            if bytes.len() > VISION_MAX_BYTES {
                                vision_warning = Some(format!(
                                    "The page image is larger than the {} MB limit.",
                                    VISION_MAX_BYTES / (1024 * 1024)
                                ));
                                continue;
                            }
                            use base64::Engine;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            if let Some(last_msg) = wire_msgs.last_mut() {
                                if last_msg.role == "user" {
                                    last_msg.image = Some(aicore::ImageAttachment {
                                        media_type: "image/jpeg".to_string(),
                                        base64_data: b64,
                                    });
                                    attached = true;
                                }
                            }
                            break;
                        }
                        if !attached && vision_warning.is_none() {
                            vision_warning = Some("The page image could not be attached to the request.".to_string());
                        }
                    }
                }
                messages = wire_msgs;
            } else {
                return Err(PdfError::InvalidInput("No document specified for page scope.".into()));
            }
        }
        "selection" => {
            let sel = request.selection.unwrap_or_default();
            let page_num = request.page.unwrap_or(1);
            retrieved_pages.push((page_num, sel));
            sources.push(CitationSource {
                path: request.path.clone().unwrap_or_default(),
                location: format!("page {page_num}"),
                page: page_num,
            });
            messages = prompts::doc_chat_messages(&request.question, &retrieved_pages, &history);
        }
        "vault" => {
            let root = config_dir(&app)?;
            let search_req = crate::vault::VaultSearchRequest {
                query: request.question.clone(),
                exact: false,
                fuzzy: true,
                phrase: false,
                extensions: Vec::new(),
                modified_after: None,
                modified_before: None,
                folder: None,
                limit: 5,
                offset: 0,
                embedding_consent: request.embedding_consent,
            };
            // Hybrid: BM25 over the persistent index plus the stored chunk
            // vectors, fused with RRF. The query vector is only computed when
            // the user consented and the provider supports embeddings.
            let embeddings = request.embedding_consent
                && (aicore::ProviderCapabilities::for_kind(client.config().provider).embeddings
                    || client.config().embedding_model.is_some());
            let model = client.config().embedding_model.clone().unwrap_or_else(|| "nomic-embed-text".to_string());
            let query_vector = if embeddings { client.embed(&request.question).await.ok() } else { None };
            let search_res = crate::vault::hybrid_search_at(&root, &search_req, &model, query_vector.as_deref());
            if let Some(mode) = &search_res.retrieval_mode {
                retrieval_mode = mode.clone();
            }
            for (idx, hit) in search_res.hits.iter().enumerate() {
                let pseudo_page = (idx + 1) as u32;
                retrieved_pages.push((pseudo_page, format!("{} ({}): {}", hit.file_name, hit.match_label, hit.snippet)));
                sources.push(CitationSource {
                    path: hit.path.clone(),
                    location: hit.match_label.clone(),
                    page: page_from_location(&hit.match_label),
                });
            }
            messages = prompts::doc_chat_messages(&request.question, &retrieved_pages, &history);
        }
        _ /* "document" or default */ => {
            if let Some(path_str) = &request.path {
                let path = crate::paths::input_file(path_str)?;
                let extracted = extract_pages(
                    &app,
                    &request.job_id,
                    path.as_path(),
                    request.password.as_deref(),
                    None,
                    &cancel,
                )?;
                if request.embedding_consent
                    && (aicore::ProviderCapabilities::for_kind(client.config().provider).embeddings
                        || client.config().embedding_model.is_some())
                {
                    // The question and every page excerpt go in one batch: one request per
                    // 64 texts on OpenAI-compatible providers instead of one per page.
                    let excerpts: Vec<String> = extracted.iter().map(|(_, text)| text.chars().take(600).collect()).collect();
                    let texts: Vec<&str> =
                        std::iter::once(request.question.as_str()).chain(excerpts.iter().map(String::as_str)).collect();
                    if let Ok(vectors) = client.embed_batch(&texts).await {
                        let query_vec = &vectors[0];
                        let mut scored: Vec<((u32, String), f32)> = extracted
                            .iter()
                            .zip(&vectors[1..])
                            .map(|((page_num, page_text), page_vec)| {
                                ((*page_num, page_text.clone()), aicore::cosine_similarity(query_vec, page_vec))
                            })
                            .collect();
                        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                        retrieved_pages = scored.into_iter().take(8).map(|(p, _)| p).collect();
                        retrieval_mode = "hybrid".to_string();
                    } else {
                        retrieved_pages = prompts::select_relevant_pages(&extracted, &request.question, client.config().chunk_chars())
                            .into_iter()
                            .map(|(p, t)| (p, t.to_string()))
                            .collect();
                    }
                } else {
                    retrieved_pages = prompts::select_relevant_pages(&extracted, &request.question, client.config().chunk_chars())
                        .into_iter()
                        .map(|(p, t)| (p, t.to_string()))
                        .collect();
                }

                sources = retrieved_pages
                    .iter()
                    .map(|(page, _)| CitationSource {
                        path: request.path.clone().unwrap_or_default(),
                        location: format!("page {page}"),
                        page: *page,
                    })
                    .collect();
                messages = prompts::doc_chat_messages(&request.question, &retrieved_pages, &history);
            } else {
                return Err(PdfError::InvalidInput("No document specified for chat.".into()));
            }
        }
    }

    emit_progress(&app, &request.job_id, "generate", 0, 1);
    let mut on_delta = |delta: &str| emit_chunk(&app, &request.job_id, delta);
    let mut on_reasoning = |delta: &str| emit_reasoning(&app, &request.job_id, delta);
    let answer = client
        .chat_stream(&messages, ChatOptions::default(), &cancel, &mut on_delta, &mut on_reasoning)
        .await
        .map_err(ai_error)?;

    let parsed_citations = aicore::citations::parse_citations(&answer);

    for (index, (page, text)) in retrieved_pages.iter().enumerate() {
        // A citation to a page that was not retrieved is simply not matched, so
        // a hallucinated page number never becomes a citation.
        let citation = parsed_citations.iter().find(|citation| citation.page == *page);
        let is_cited = citation.is_some();
        let quote = citation.map(|citation| citation.quote.clone()).unwrap_or_default();
        // Verified requires both a retrieved page and a quote that matches its
        // text; a marker without a quote stays unverified.
        let verified = is_cited && !quote.trim().is_empty() && aicore::citations::quote_matches(&quote, text);
        let snippet: String = text.chars().take(220).collect();
        let source = sources.get(index);
        let real_page = source.map(|source| source.page).unwrap_or(0);
        citations.push(AiCitation {
            // Prefer the document's real page over the context's pseudo-page.
            page: if real_page > 0 { real_page } else { *page },
            snippet,
            score: if verified {
                1.0
            } else if is_cited {
                0.6
            } else {
                0.5
            },
            cited: is_cited,
            verified,
            quote,
            path: source.map(|source| source.path.clone()).unwrap_or_default(),
            location: source.map(|source| source.location.clone()).unwrap_or_default(),
        });
    }
    citations.sort_by(|a, b| b.cited.cmp(&a.cited).then_with(|| a.page.cmp(&b.page)));

    job_guard.succeed();
    Ok(AiChatResult {
        answer,
        citations,
        retrieval_mode,
        model,
        elapsed_ms: started.elapsed().as_millis() as u64,
        warning: vision_warning,
    })
}

// ---------------------------------------------------------------------------
// Chat Persistence
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<AiCitation>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedChatThread {
    pub id: String,
    pub title: String,
    pub document_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<SavedChatMessage>,
}

fn chats_dir(app: &AppHandle) -> Result<PathBuf, PdfError> {
    let dir = config_dir(app)?.join("ai-chats");
    std::fs::create_dir_all(&dir).map_err(PdfError::from_io)?;
    Ok(dir)
}

pub(super) fn sanitize_thread_id(id: &str) -> String {
    id.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').take(64).collect()
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_chat_save(app: AppHandle, thread: SavedChatThread) -> Result<(), PdfError> {
    let dir = chats_dir(&app)?;
    let safe_id = sanitize_thread_id(&thread.id);
    if safe_id.is_empty() {
        return Err(PdfError::InvalidInput("Invalid thread id".into()));
    }
    let file_path = dir.join(format!("{safe_id}.json"));
    let json =
        serde_json::to_string_pretty(&thread).map_err(|e| PdfError::Internal(format!("serialize chat thread: {e}")))?;
    crate::commands::write_atomic(&file_path, json.as_bytes())?;
    Ok(())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_chat_list(app: AppHandle) -> Result<Vec<SavedChatThread>, PdfError> {
    let dir = chats_dir(&app)?;
    let mut threads = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(thread) = serde_json::from_slice::<SavedChatThread>(&bytes) {
                        threads.push(thread);
                    }
                }
            }
        }
    }
    threads.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(threads)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_chat_load(app: AppHandle, id: String) -> Result<SavedChatThread, PdfError> {
    let dir = chats_dir(&app)?;
    let safe_id = sanitize_thread_id(&id);
    let file_path = dir.join(format!("{safe_id}.json"));
    if !file_path.exists() {
        return Err(PdfError::NotFound(format!("chat thread {id}")));
    }
    let bytes = std::fs::read(&file_path).map_err(PdfError::from_io)?;
    serde_json::from_slice(&bytes).map_err(|e| PdfError::Internal(format!("deserialize thread: {e}")))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_chat_delete(app: AppHandle, id: String) -> Result<(), PdfError> {
    let dir = chats_dir(&app)?;
    let safe_id = sanitize_thread_id(&id);
    let file_path = dir.join(format!("{safe_id}.json"));
    if file_path.exists() {
        let _ = std::fs::remove_file(file_path);
    }
    Ok(())
}

/// True when a saved thread is older than the retention cutoff. `updated_at`
/// and `cutoff` are RFC 3339 strings, which compare correctly as text.
pub(super) fn thread_is_expired(updated_at: &str, cutoff: &str) -> bool {
    !updated_at.is_empty() && updated_at < cutoff
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiClearReport {
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub chats_deleted: usize,
    pub index_deleted: bool,
}

/// Deletes AI data. With `older_than_days` the saved chats older than that are
/// pruned (retention); without it every chat is deleted. The derived vault
/// index (embeddings) is always removed so it is rebuilt on demand.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_clear_data(app: AppHandle, older_than_days: Option<u32>) -> Result<AiClearReport, PdfError> {
    let root = config_dir(&app)?;
    let dir = chats_dir(&app)?;
    let cutoff = older_than_days.map(|days| {
        let now = time::OffsetDateTime::now_utc();
        (now - time::Duration::days(days as i64))
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default()
    });
    let mut chats_deleted = 0usize;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let keep = match &cutoff {
                None => false,
                Some(cutoff) => std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<SavedChatThread>(&bytes).ok())
                    .map(|thread| !thread_is_expired(&thread.updated_at, cutoff))
                    .unwrap_or(false),
            };
            if !keep && std::fs::remove_file(&path).is_ok() {
                chats_deleted += 1;
            }
        }
    }
    let index = crate::vault_index::VaultSearchIndex::directory(&root);
    let index_deleted = index.exists() && std::fs::remove_dir_all(&index).is_ok();
    Ok(AiClearReport { chats_deleted, index_deleted })
}
