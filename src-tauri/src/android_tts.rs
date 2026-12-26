//! Android offline Text-to-Speech bridge (`TtsPlugin.kt`).
//!
//! Desktop builds return `PdfError::Unsupported` / empty lists and use the
//! Web Speech API from `src/lib/tts.ts`.

use pdfcore::error::PdfError;
use serde::Serialize;

#[cfg(any(target_os = "android", test))]
pub const MAX_TTS_CHARS: usize = 60_000;

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsVoice {
    pub name: String,
    pub locale: String,
    pub offline: bool,
}

#[cfg(any(target_os = "android", test))]
pub fn sanitize_tts_text(raw: &str) -> Result<String, PdfError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PdfError::InvalidInput("Text to read aloud is empty.".to_string()));
    }
    let capped: String = trimmed.chars().take(MAX_TTS_CHARS).collect();
    Ok(capped)
}

#[cfg(any(target_os = "android", test))]
pub fn clamp_tts_rate(rate: Option<f64>) -> f32 {
    let val = rate.unwrap_or(1.0);
    if !val.is_finite() {
        return 1.0;
    }
    val.clamp(0.5, 2.0) as f32
}

#[cfg(any(target_os = "android", test))]
pub fn normalize_tts_lang(lang: Option<&str>) -> String {
    let clean = lang.unwrap_or("").trim().replace('_', "-");
    match clean.to_ascii_lowercase().as_str() {
        "" | "tr" => "tr-TR".to_string(),
        "en" => "en-US".to_string(),
        "de" => "de-DE".to_string(),
        "fr" => "fr-FR".to_string(),
        "es" => "es-ES".to_string(),
        _ => clean,
    }
}

#[cfg(target_os = "android")]
const PLUGIN_NAME: &str = "omnioffice-tts";
#[cfg(target_os = "android")]
const KOTLIN_PACKAGE: &str = "io.github.ozanstn1.pdfswissarmyknife";
#[cfg(target_os = "android")]
const KOTLIN_CLASS: &str = "TtsPlugin";

#[cfg(target_os = "android")]
static HANDLE: std::sync::OnceLock<tauri::plugin::PluginHandle<tauri::Wry>> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn init() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry>::new(PLUGIN_NAME)
        .setup(|_app, api| {
            match api.register_android_plugin(KOTLIN_PACKAGE, KOTLIN_CLASS) {
                Ok(handle) => {
                    let _ = HANDLE.set(handle);
                }
                Err(error) => eprintln!("could not register the Android TTS plugin: {error}"),
            }
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeakPayload {
    text: String,
    lang: String,
    rate: f32,
    pitch: f32,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct VoicesResponse {
    #[serde(default)]
    voices: Vec<VoiceDto>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct VoiceDto {
    name: String,
    locale: String,
    offline: bool,
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn tts_speak(text: String, lang: Option<String>, rate: Option<f64>) -> Result<(), PdfError> {
    let cleaned = sanitize_tts_text(&text)?;
    let handle = HANDLE.get().ok_or_else(|| PdfError::Internal("The Android TTS bridge is not ready.".into()))?;
    handle
        .run_mobile_plugin::<()>(
            "speak",
            SpeakPayload {
                text: cleaned,
                lang: normalize_tts_lang(lang.as_deref()),
                rate: clamp_tts_rate(rate),
                pitch: 1.0,
            },
        )
        .map_err(|e| PdfError::Internal(format!("Android TTS speak failed: {e}")))
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn tts_stop() -> Result<(), PdfError> {
    if let Some(handle) = HANDLE.get() {
        let _ = handle.run_mobile_plugin::<()>("stop", serde_json::json!({}));
    }
    Ok(())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn tts_voices() -> Result<Vec<TtsVoice>, PdfError> {
    let handle = HANDLE.get().ok_or_else(|| PdfError::Internal("The Android TTS bridge is not ready.".into()))?;
    let resp: VoicesResponse = handle
        .run_mobile_plugin("listVoices", serde_json::json!({}))
        .map_err(|e| PdfError::Internal(format!("Android TTS voice query failed: {e}")))?;
    Ok(resp.voices.into_iter().map(|v| TtsVoice { name: v.name, locale: v.locale, offline: v.offline }).collect())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn tts_speak(text: String, lang: Option<String>, rate: Option<f64>) -> Result<(), PdfError> {
    let _ = (text, lang, rate);
    Err(PdfError::Unsupported("Native offline TTS is only available on Android.".to_string()))
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn tts_stop() -> Result<(), PdfError> {
    Ok(())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn tts_voices() -> Result<Vec<TtsVoice>, PdfError> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_tts_text_rejects_empty_and_caps_length() {
        assert!(sanitize_tts_text("   \n\t  ").is_err());
        let big = "a".repeat(MAX_TTS_CHARS + 50);
        assert_eq!(sanitize_tts_text(&big).expect("capped").chars().count(), MAX_TTS_CHARS);
        assert_eq!(sanitize_tts_text("  Merhaba  ").expect("ok"), "Merhaba");
    }

    #[test]
    fn clamp_tts_rate_and_normalize_lang() {
        assert_eq!(clamp_tts_rate(None), 1.0);
        assert_eq!(clamp_tts_rate(Some(0.1)), 0.5);
        assert_eq!(clamp_tts_rate(Some(5.0)), 2.0);
        assert_eq!(clamp_tts_rate(Some(f64::NAN)), 1.0);
        assert_eq!(normalize_tts_lang(None), "tr-TR");
        assert_eq!(normalize_tts_lang(Some("en")), "en-US");
        assert_eq!(normalize_tts_lang(Some("tr_TR")), "tr-TR");
    }
}
