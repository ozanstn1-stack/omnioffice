//! Unit tests for `ai.rs` and its split submodules.

use super::*;
use crate::secret;
use aicore::prompts::{SummaryOptions, TranslateOptions};
use aicore::CancelToken;

#[test]
fn batch_cost_is_estimated_from_character_counts() {
    let (tokens, cost) = estimate_cost("deepseek-chat", 4000, 4000);
    assert_eq!(tokens, 2000);
    assert!(cost > 0.0, "a known model has a price");
    // An unknown model still reports tokens, but no cost.
    let (tokens, cost) = estimate_cost("mystery-model", 4000, 0);
    assert_eq!(tokens, 1000);
    assert_eq!(cost, 0.0);
}

#[test]
fn retry_delay_prefers_retry_after_and_backs_off() {
    assert_eq!(retry_delay(Some(7), 0), 7);
    assert_eq!(retry_delay(None, 0), 1);
    assert_eq!(retry_delay(None, 3), 8);
    assert_eq!(retry_delay(Some(9999), 0), 60, "the delay is capped at a minute");
}

#[test]
fn the_batch_concurrency_is_bounded() {
    // The roadmap asks for 2-3 concurrent items.
    assert!((2..=3).contains(&BATCH_CONCURRENCY), "concurrency {BATCH_CONCURRENCY}");
}

/// Every request type that carries a document password must redact it in
/// its `Debug` output; a derived `Debug` would print it into any log line
/// or error context.
#[test]
fn request_debug_redacts_document_passwords() {
    let password = "correct horse battery staple";
    let summarize = AiSummarizeRequest {
        path: "C:/docs/report.pdf".into(),
        options: SummaryOptions::default(),
        pages: Some(vec![1, 2]),
        password: Some(password.into()),
        job_id: "job-1".into(),
        consent: true,
    };
    let translate = AiTranslateRequest {
        path: "C:/docs/report.pdf".into(),
        options: TranslateOptions { target_language: "tr".into(), bilingual: true },
        pages: None,
        password: Some(password.into()),
        job_id: "job-2".into(),
        consent: true,
    };
    let ask = AiAskRequest {
        path: "C:/docs/report.pdf".into(),
        question: "total?".into(),
        password: Some(password.into()),
        job_id: "job-3".into(),
        consent: true,
    };
    let cleanup = AiCleanupRequest {
        path: "C:/docs/report.pdf".into(),
        pages: None,
        password: Some(password.into()),
        job_id: "job-4".into(),
        consent: true,
    };
    let metadata = AiMetadataRequest {
        path: "C:/docs/report.pdf".into(),
        password: Some(password.into()),
        job_id: "job-5".into(),
        consent: true,
    };
    let chat = AiChatRequest {
        path: Some("C:/docs/report.pdf".into()),
        question: "query".into(),
        history: Vec::new(),
        scope: "document".into(),
        page: None,
        selection: None,
        send_image: false,
        password: Some(password.into()),
        job_id: "job-chat".into(),
        consent: true,
        vault_consent: false,
        embedding_consent: false,
        image_consent: false,
    };
    let extract = AiExtractRequest {
        path: "C:/docs/report.pdf".into(),
        pages: None,
        extra_fields: Vec::new(),
        password: Some(password.into()),
        job_id: "job-extract".into(),
        consent: true,
    };

    for formatted in [
        format!("{summarize:?}"),
        format!("{translate:?}"),
        format!("{ask:?}"),
        format!("{cleanup:?}"),
        format!("{metadata:?}"),
        format!("{chat:?}"),
        format!("{extract:?}"),
    ] {
        assert!(!formatted.contains(password), "password leaked: {formatted}");
        assert!(formatted.contains("REDACTED"), "redaction marker missing: {formatted}");
    }
}

#[test]
fn request_debug_without_a_password_is_clean() {
    let request =
        AiMetadataRequest { path: "C:/docs/a.pdf".into(), password: None, job_id: "job-6".into(), consent: true };
    let formatted = format!("{request:?}");
    assert!(!formatted.contains("REDACTED"), "no marker when there is nothing to redact: {formatted}");
}

/// The AI assistant reads PDFs plus every office format the suite opens:
/// DOCX/ODT/RTF/legacy DOC as text chunks, XLSX/ODS/CSV as one unit per
/// sheet and PPTX/ODP/legacy PPT as one unit per slide.
#[test]
fn office_documents_are_extracted_for_the_assistant() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cancel = CancelToken::new();

    let mut document = officecore::model::TextDocument::new_blank("AI test");
    document.blocks = vec![officecore::model::Block::paragraph("Merhaba d�nya bu bir deneme metnidir.")];
    let docx = dir.path().join("ai.docx");
    officecore::docx::write_docx_file(&docx, &document).expect("write docx");
    let units = extract_office_pages(&docx, None, &cancel).expect("docx units");
    assert!(units.iter().any(|(_, text)| text.contains("Merhaba d�nya")), "{units:?}");

    let mut workbook = officecore::model::Workbook::new_blank("AI test");
    workbook.sheets[0].set(
        "A1",
        officecore::model::Cell { value: officecore::model::CellValue::Text("Gelir".into()), ..Default::default() },
    );
    workbook.sheets[0]
        .set("B1", officecore::model::Cell { value: officecore::model::CellValue::Number(42.0), ..Default::default() });
    workbook.sheets[0].set(
        "A2",
        officecore::model::Cell { value: officecore::model::CellValue::Text("Toplam".into()), ..Default::default() },
    );
    let xlsx = dir.path().join("ai.xlsx");
    officecore::xlsx::write_xlsx_file(&xlsx, &workbook).expect("write xlsx");
    let units = extract_office_pages(&xlsx, None, &cancel).expect("xlsx units");
    assert!(units[0].1.contains("Gelir") && units[0].1.contains("42"), "{units:?}");

    let mut deck = officecore::model::Deck::new_blank("AI test");
    let mut slide = officecore::model::Slide::default();
    let mut object = officecore::model::SlideObject::new("text", 10.0, 10.0, 200.0, 50.0);
    object.text = Some(officecore::model::TextFrame {
        paragraphs: vec![officecore::model::TextParagraph {
            text: "Sunum metni bu bir deneme slaytıdır.".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    slide.objects.push(object);
    deck.slides = vec![slide];
    let pptx = dir.path().join("ai.pptx");
    officecore::pptx::write_pptx_file(&pptx, &deck).expect("write pptx");
    let units = extract_office_pages(&pptx, None, &cancel).expect("pptx units");
    assert!(units.iter().any(|(_, text)| text.contains("Sunum metni")), "{units:?}");

    let unknown = dir.path().join("ai.zip");
    std::fs::write(&unknown, b"not a document").expect("write zip");
    assert!(extract_office_pages(&unknown, None, &cancel).is_err());
}
#[test]
fn every_provider_has_its_own_key_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut names: Vec<String> = ALL_PROVIDERS
        .iter()
        .map(|kind| provider_key_path_in(dir.path(), *kind).file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert!(names.contains(&"ai-key-anthropic.bin".to_string()), "{names:?}");
    assert!(names.contains(&"ai-key-deepseek.bin".to_string()), "{names:?}");
    names.sort();
    names.dedup();
    assert_eq!(names.len(), ALL_PROVIDERS.len());

    let anthropic = provider_key_path_in(dir.path(), aicore::ProviderKind::Anthropic);
    let deepseek = provider_key_path_in(dir.path(), aicore::ProviderKind::DeepSeek);
    secret::save_api_key(&anthropic, "sk-ant-one").expect("save anthropic");
    // Another provider never sees it.
    assert_eq!(secret::load_api_key(&deepseek).unwrap_or_default(), "");
    assert!(!key_state(&deepseek, aicore::ProviderKind::DeepSeek).configured);
    assert!(key_state(&anthropic, aicore::ProviderKind::Anthropic).configured);
    // Ollama needs no key.
    let ollama = provider_key_path_in(dir.path(), aicore::ProviderKind::Ollama);
    assert!(key_state(&ollama, aicore::ProviderKind::Ollama).configured);
    secret::save_api_key(&deepseek, "sk-ds-two").expect("save deepseek");
    assert_eq!(secret::load_api_key(&anthropic).unwrap(), "sk-ant-one");
    assert_eq!(secret::load_api_key(&deepseek).unwrap(), "sk-ds-two");
}

#[test]
fn the_legacy_key_moves_to_the_saved_provider_without_loss() {
    let dir = tempfile::tempdir().expect("tempdir");
    let legacy = dir.path().join(LEGACY_KEY_FILE);
    secret::save_api_key(&legacy, "sk-ant-legacy").expect("save legacy");
    let raw = std::fs::read(&legacy).unwrap();

    migrate_legacy_key_in(dir.path(), aicore::ProviderKind::Anthropic).expect("migrate");
    assert!(!legacy.exists());
    let anthropic = provider_key_path_in(dir.path(), aicore::ProviderKind::Anthropic);
    // The stored blob is moved byte for byte (DPAPI / Keystore stay valid).
    assert_eq!(std::fs::read(&anthropic).unwrap(), raw);
    assert_eq!(secret::load_api_key(&anthropic).unwrap(), "sk-ant-legacy");
    let deepseek = provider_key_path_in(dir.path(), aicore::ProviderKind::DeepSeek);
    assert!(!deepseek.exists());

    // Idempotent when nothing is left to migrate.
    migrate_legacy_key_in(dir.path(), aicore::ProviderKind::DeepSeek).expect("noop");
    assert!(!deepseek.exists());
}

#[test]
fn migration_never_overwrites_an_existing_provider_key() {
    let dir = tempfile::tempdir().expect("tempdir");
    let legacy = dir.path().join(LEGACY_KEY_FILE);
    let target = provider_key_path_in(dir.path(), aicore::ProviderKind::DeepSeek);
    secret::save_api_key(&legacy, "old").expect("save legacy");
    secret::save_api_key(&target, "new").expect("save target");
    migrate_legacy_key_in(dir.path(), aicore::ProviderKind::DeepSeek).expect("migrate");
    assert_eq!(secret::load_api_key(&target).unwrap(), "new");
    // The legacy value is kept rather than dropped.
    assert_eq!(secret::load_api_key(&legacy).unwrap(), "old");
}

#[test]
fn an_empty_base_url_falls_back_to_the_selected_providers_own_default() {
    use aicore::ProviderKind;
    assert_eq!(resolve_base_url(ProviderKind::Anthropic, "  ").unwrap(), aicore::ANTHROPIC_BASE_URL);
    assert_eq!(resolve_base_url(ProviderKind::DeepSeek, "").unwrap(), aicore::DEFAULT_BASE_URL);
    assert_eq!(resolve_base_url(ProviderKind::OpenAiCompatible, "").unwrap(), "https://api.openai.com/v1");
    assert_eq!(resolve_base_url(ProviderKind::Ollama, "").unwrap(), "http://localhost:11434");
    assert!(resolve_base_url(ProviderKind::Gemini, "").unwrap().contains("generativelanguage"));
    // A custom endpoint has no default: the empty value is an error, not DeepSeek.
    assert!(resolve_base_url(ProviderKind::Custom, "").is_err());
    assert_eq!(resolve_base_url(ProviderKind::Custom, " https://llm.example/v1/ ").unwrap(), "https://llm.example/v1");
}

#[cfg(test)]
mod privacy_tests {
    use super::*;

    #[test]
    fn consent_is_required_and_enforced() {
        assert!(require_consent(true, "sending text").is_ok());
        let error = require_consent(false, "sending text").unwrap_err();
        assert!(error.to_string().contains("Consent is required"), "{error}");
    }

    #[test]
    fn retention_expires_only_older_threads() {
        let cutoff = "2026-10-01T00:00:00Z";
        assert!(thread_is_expired("2026-09-30T12:00:00Z", cutoff));
        assert!(!thread_is_expired("2026-10-02T00:00:00Z", cutoff));
        // A thread with no timestamp is never treated as expired.
        assert!(!thread_is_expired("", cutoff));
    }
}
