//! AI settings, provider selection, and OS-protected key storage.

use super::ai_error;
use crate::secret;
use aicore::{AiConfig, AiError, DeepSeekClient};
use pdfcore::error::PdfError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

// ---------------------------------------------------------------------------
// Settings & key storage
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsFile {
    #[serde(default = "default_base_url", alias = "base_url")]
    pub base_url: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_max_tokens", alias = "max_tokens")]
    pub max_tokens: u32,
    /// DeepSeek V4 thinking mode (only sent for deepseek-v4-* models).
    #[serde(default = "default_thinking", alias = "thinking")]
    pub thinking: bool,
    /// "low" | "high" | "max"
    #[serde(default = "default_reasoning_effort", alias = "reasoning_effort")]
    pub reasoning_effort: String,
    /// Input budget in tokens (DeepSeek V4 allows 1M).
    #[serde(default = "default_context_tokens", alias = "context_tokens")]
    pub context_tokens: u32,
    /// Provider id: "deepseek", "open_ai_compatible", "ollama", "gemini", "custom".
    #[serde(default = "default_provider")]
    pub provider: String,
    /// Optional embedding model (providers with embedding capability).
    #[serde(default, alias = "embedding_model")]
    pub embedding_model: Option<String>,
}

fn default_provider() -> String {
    "deepseek".to_string()
}

fn default_context_tokens() -> u32 {
    aicore::default_context_tokens()
}

fn default_thinking() -> bool {
    true
}

fn default_reasoning_effort() -> String {
    "high".to_string()
}

fn default_base_url() -> String {
    aicore::DEFAULT_BASE_URL.to_string()
}
fn default_model() -> String {
    aicore::DEFAULT_MODEL.to_string()
}
fn default_temperature() -> f32 {
    0.2
}
fn default_max_tokens() -> u32 {
    4096
}

impl Default for AiSettingsFile {
    fn default() -> Self {
        Self {
            base_url: aicore::DEFAULT_BASE_URL.to_string(),
            model: aicore::DEFAULT_MODEL.to_string(),
            temperature: default_temperature(),
            max_tokens: default_max_tokens(),
            thinking: default_thinking(),
            reasoning_effort: default_reasoning_effort(),
            context_tokens: default_context_tokens(),
            provider: default_provider(),
            embedding_model: None,
        }
    }
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    pub configured: bool,
    /// "dpapi" (encrypted), "plain" (no OS encryption available) or "none".
    pub key_storage: String,
    pub masked_key: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub thinking: bool,
    pub reasoning_effort: String,
    pub context_tokens: u32,
    /// Maximum output tokens accepted by the API (384K).
    pub max_output_tokens: u32,
    /// Provider id and its honest one-line privacy note.
    pub provider: String,
    pub provider_label: String,
    pub provider_note: String,
    pub capabilities: aicore::ProviderCapabilities,
    pub embedding_model: Option<String>,
    /// Key state of every provider (keys are stored per provider), so the
    /// settings can show the right one when another provider is selected.
    pub provider_keys: std::collections::BTreeMap<String, AiKeyState>,
}

/// Whether a key is stored for one provider, never the key itself.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiKeyState {
    pub configured: bool,
    pub masked_key: String,
    /// "dpapi" | "keystore" | "plain" | "none".
    pub key_storage: String,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsInput {
    #[serde(default)]
    pub api_key: Option<String>,
    pub base_url: String,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
    #[serde(default)]
    pub thinking: Option<bool>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub context_tokens: Option<u32>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub embedding_model: Option<String>,
}

pub(crate) fn config_dir(app: &AppHandle) -> Result<PathBuf, PdfError> {
    let dir =
        app.path().app_config_dir().map_err(|error| PdfError::Internal(format!("config dir unavailable: {error}")))?;
    std::fs::create_dir_all(&dir).map_err(PdfError::from_io)?;
    Ok(dir)
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, PdfError> {
    Ok(config_dir(app)?.join("ai.json"))
}

/// Key file of the single-key versions; moved to the saved provider's file on
/// first use.
pub(super) const LEGACY_KEY_FILE: &str = "ai-key.bin";

pub(super) const ALL_PROVIDERS: [aicore::ProviderKind; 6] = [
    aicore::ProviderKind::DeepSeek,
    aicore::ProviderKind::OpenAiCompatible,
    aicore::ProviderKind::Ollama,
    aicore::ProviderKind::Gemini,
    aicore::ProviderKind::Anthropic,
    aicore::ProviderKind::Custom,
];

/// Every provider has its own key file, so a key typed for one provider is
/// never sent to another: `ai-key-<provider>.bin`.
pub(super) fn provider_key_path_in(dir: &Path, kind: aicore::ProviderKind) -> PathBuf {
    dir.join(format!("ai-key-{}.bin", kind.as_str()))
}

/// Moves the legacy `ai-key.bin` to `saved`'s file (the provider the old key
/// was used with). A rename keeps the stored blob byte for byte, so DPAPI /
/// Keystore protection carries over and the key is never lost: an existing
/// per-provider file is not overwritten (the legacy file stays).
pub(super) fn migrate_legacy_key_in(dir: &Path, saved: aicore::ProviderKind) -> Result<(), PdfError> {
    let legacy = dir.join(LEGACY_KEY_FILE);
    if !legacy.exists() {
        return Ok(());
    }
    let target = provider_key_path_in(dir, saved);
    if target.exists() {
        return Ok(());
    }
    match std::fs::rename(&legacy, &target) {
        Ok(()) => Ok(()),
        // Another command migrated it first.
        Err(_) if !legacy.exists() => Ok(()),
        Err(error) => Err(PdfError::from_io(error)),
    }
}

fn migrate_legacy_key(app: &AppHandle) -> Result<(), PdfError> {
    migrate_legacy_key_in(&config_dir(app)?, provider_kind(&load_settings_file(app).provider))
}

/// Key file for a provider (after migrating the legacy single key).
fn key_path(app: &AppHandle, kind: aicore::ProviderKind) -> Result<PathBuf, PdfError> {
    migrate_legacy_key(app)?;
    Ok(provider_key_path_in(&config_dir(app)?, kind))
}

pub(super) fn key_state(path: &Path, kind: aicore::ProviderKind) -> AiKeyState {
    let key = secret::load_api_key(path).unwrap_or_default();
    AiKeyState {
        // A local Ollama server needs no API key, so it counts as configured.
        configured: !key.trim().is_empty() || kind == aicore::ProviderKind::Ollama,
        masked_key: mask_key(&key),
        key_storage: secret::storage_kind(path).to_string(),
    }
}

/// The base URL to store: the entered one, or the selected provider's own
/// default (never another provider's) when the field is empty.
pub(super) fn resolve_base_url(kind: aicore::ProviderKind, entered: &str) -> Result<String, AiError> {
    let trimmed = entered.trim();
    aicore::normalize_base_url(if trimmed.is_empty() { kind.default_base_url() } else { trimmed })
}

pub(super) fn load_settings_file(app: &AppHandle) -> AiSettingsFile {
    settings_path(app)
        .ok()
        .filter(|path| path.exists())
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| {
            // Tolerate a UTF-8 BOM (hand-edited configuration files).
            let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes)).to_string();
            text
        })
        .and_then(|text| serde_json::from_str::<AiSettingsFile>(&text).ok())
        .unwrap_or_default()
}

pub(super) fn mask_key(key: &str) -> String {
    let trimmed = key.trim();
    let count = trimmed.chars().count();
    if count <= 8 {
        return if count == 0 { String::new() } else { "••••".into() };
    }
    let prefix: String = trimmed.chars().take(4).collect();
    let suffix: String = trimmed.chars().skip(count - 4).collect();
    format!("{prefix}••••{suffix}")
}

fn view(app: &AppHandle) -> AiSettingsView {
    let settings = load_settings_file(app);
    let provider = provider_kind(&settings.provider);
    let provider_keys: std::collections::BTreeMap<String, AiKeyState> = ALL_PROVIDERS
        .iter()
        .map(|kind| {
            let state = match key_path(app, *kind) {
                Ok(path) => key_state(&path, *kind),
                Err(_) => AiKeyState {
                    configured: *kind == aicore::ProviderKind::Ollama,
                    masked_key: String::new(),
                    key_storage: "none".to_string(),
                },
            };
            (kind.as_str().to_string(), state)
        })
        .collect();
    let current = provider_keys.get(provider.as_str()).cloned().unwrap_or(AiKeyState {
        configured: false,
        masked_key: String::new(),
        key_storage: "none".to_string(),
    });
    AiSettingsView {
        configured: current.configured,
        key_storage: current.key_storage,
        masked_key: current.masked_key,
        provider_keys,
        base_url: settings.base_url,
        model: settings.model,
        temperature: settings.temperature,
        max_tokens: settings.max_tokens,
        thinking: settings.thinking,
        reasoning_effort: settings.reasoning_effort,
        context_tokens: settings.context_tokens.clamp(8_000, aicore::MAX_CONTEXT_TOKENS),
        max_output_tokens: aicore::MAX_OUTPUT_TOKENS,
        provider: settings.provider.clone(),
        provider_label: provider_kind(&settings.provider).label().to_string(),
        provider_note: aicore::provider_notes(provider_kind(&settings.provider)).to_string(),
        capabilities: aicore::ProviderCapabilities::for_kind(provider_kind(&settings.provider)),
        embedding_model: settings.embedding_model.clone(),
    }
}

pub(super) fn provider_kind(value: &str) -> aicore::ProviderKind {
    aicore::ProviderKind::parse(value).unwrap_or_default()
}

pub(crate) fn build_config(app: &AppHandle) -> Result<AiConfig, PdfError> {
    let settings = load_settings_file(app);
    let kind = provider_kind(&settings.provider);
    // A stored key that cannot be decrypted (lost Keystore key) is reported as
    // such instead of as a missing key, so the user knows to enter it again.
    let (key, key_error) = match key_path(app, kind).and_then(|path| secret::load_api_key(&path)) {
        Ok(key) => (key, None),
        Err(error) => (String::new(), Some(error)),
    };
    let config = AiConfig {
        api_key: key,
        base_url: settings.base_url,
        model: settings.model,
        temperature: settings.temperature,
        max_tokens: aicore::clamp_output_tokens(settings.max_tokens),
        thinking: settings.thinking,
        reasoning_effort: settings.reasoning_effort,
        context_tokens: settings.context_tokens.clamp(8_000, aicore::MAX_CONTEXT_TOKENS),
        provider: kind,
        embedding_model: settings.embedding_model.clone(),
    };
    if !config.is_configured() {
        return Err(key_error.unwrap_or_else(|| ai_error(AiError::MissingApiKey)));
    }
    Ok(config)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_get_settings(app: AppHandle) -> AiSettingsView {
    view(&app)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_save_settings(app: AppHandle, input: AiSettingsInput) -> Result<AiSettingsView, PdfError> {
    // The legacy single key belongs to the provider saved so far, so it moves
    // before the settings (and with them the provider) change.
    migrate_legacy_key(&app)?;
    let kind = input.provider.as_deref().map(provider_kind).unwrap_or_default();
    let file = AiSettingsFile {
        base_url: resolve_base_url(kind, &input.base_url).map_err(ai_error)?,
        model: if input.model.trim().is_empty() {
            kind.default_model().unwrap_or(aicore::DEFAULT_MODEL).to_string()
        } else {
            input.model.trim().to_string()
        },
        temperature: input.temperature.clamp(0.0, 1.5),
        max_tokens: aicore::clamp_output_tokens(input.max_tokens),
        thinking: input.thinking.unwrap_or_else(default_thinking),
        reasoning_effort: input
            .reasoning_effort
            .map(|value| match value.trim().to_lowercase().as_str() {
                "low" => "low".to_string(),
                "medium" => "medium".to_string(),
                "xhigh" => "xhigh".to_string(),
                "max" => "max".to_string(),
                _ => "high".to_string(),
            })
            .unwrap_or_else(default_reasoning_effort),
        context_tokens: input
            .context_tokens
            .unwrap_or_else(default_context_tokens)
            .clamp(8_000, aicore::MAX_CONTEXT_TOKENS),
        provider: kind.as_str().to_string(),
        embedding_model: input.embedding_model.filter(|value| !value.trim().is_empty()),
    };
    let text = serde_json::to_string_pretty(&file)
        .map_err(|error| PdfError::Internal(format!("settings serialize failed: {error}")))?;
    crate::commands::write_atomic(&settings_path(&app)?, text.as_bytes())?;
    if let Some(key) = input.api_key {
        if !key.trim().is_empty() {
            secret::save_api_key(&key_path(&app, kind)?, &key)?;
        }
    }
    Ok(view(&app))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_clear_key(app: AppHandle, provider: Option<String>) -> Result<AiSettingsView, PdfError> {
    // Clears the key of the provider the settings screen shows (the saved one
    // when none is named), never another provider's.
    let kind = match provider {
        Some(value) => provider_kind(&value),
        None => provider_kind(&load_settings_file(&app).provider),
    };
    secret::delete_api_key(&key_path(&app, kind)?)?;
    Ok(view(&app))
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiTestResult {
    pub ok: bool,
    pub message: String,
    pub model: String,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn ai_test_connection(app: AppHandle) -> Result<AiTestResult, PdfError> {
    let config = build_config(&app)?;
    let model = config.model.clone();
    let client = DeepSeekClient::new(config).map_err(ai_error)?;
    match client.test_connection().await {
        Ok(reply) => Ok(AiTestResult { ok: true, message: reply, model }),
        Err(error) => Ok(AiTestResult { ok: false, message: ai_error(error).to_string(), model }),
    }
}
