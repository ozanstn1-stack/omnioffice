//! Optional OCR fallback for scanned PDFs during Vault indexing.
//!
//! When `VaultConfig::ocr_scanned_pdfs` is enabled and a PDF yields no text
//! layer, this helper runs the bundled Tesseract pipeline into a temporary
//! plain-text file (bounded to `MAX_VAULT_OCR_PAGES`). If Tesseract or Pdfium
//! is unavailable, it records a warning and returns empty text so indexing
//! never fails.

use pdfcore::docutil::OverwritePolicy;
use pdfcore::ocr::{self, OcrOptions};
use pdfcore::progress::CancelToken;
use std::path::Path;

/// Upper bound on pages OCR'd per scanned PDF during background vault scans.
pub(crate) const MAX_VAULT_OCR_PAGES: u32 = 25;

/// Splits plain-text OCR output (separated by form-feed `\x0c` or page markers)
/// into 1-indexed `(page, text)` pairs.
pub(crate) fn split_ocr_pages(raw: &str) -> Vec<(u32, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut pages = Vec::new();
    for (idx, chunk) in raw.split('\u{000c}').enumerate() {
        let text = chunk.trim();
        if !text.is_empty() {
            pages.push(((idx + 1) as u32, text.to_string()));
        }
    }
    if pages.is_empty() {
        pages.push((1, trimmed.to_string()));
    }
    pages
}

/// Attempts OCR extraction for a scanned PDF when enabled and available.
pub(crate) fn extract_scanned_pdf(path: &Path, ocr_enabled: bool, warnings: &mut Vec<String>) -> Vec<(u32, String)> {
    if !ocr_enabled {
        return Vec::new();
    }
    if !ocr::tesseract_available() || !pdfcore::render::is_available() {
        warnings.push(format!("{}: scanned PDF skipped because OCR engines are not available.", path.display()));
        return Vec::new();
    }
    let page_count = match pdfcore::render::page_geometries(path, None) {
        Ok(geos) => geos.len() as u32,
        Err(error) => {
            warnings.push(format!("{}: could not inspect pages for OCR ({error}).", path.display()));
            return Vec::new();
        }
    };
    if page_count == 0 {
        return Vec::new();
    }
    let limit = page_count.min(MAX_VAULT_OCR_PAGES);
    let pages: Vec<u32> = (1..=limit).collect();
    if page_count > MAX_VAULT_OCR_PAGES {
        warnings.push(format!(
            "{}: OCR indexing capped at first {MAX_VAULT_OCR_PAGES} of {page_count} pages.",
            path.display()
        ));
    }
    let out_dir = std::env::temp_dir().join("omnioffice-vault-ocr");
    let _ = std::fs::create_dir_all(&out_dir);
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let out_path = out_dir.join(format!("vault-{nonce}.txt"));
    let options = OcrOptions {
        languages: vec!["tur".to_string(), "eng".to_string()],
        dpi: 200,
        output_mode: "text".to_string(),
        pages,
        skip_text_pages: true,
        ..OcrOptions::default()
    };
    let cancel = CancelToken::new();
    let result = ocr::ocr_pdf(path, &out_path, &options, OverwritePolicy::Replace, None, &|_| {}, &cancel);
    let text = match result {
        Ok(_) => std::fs::read_to_string(&out_path).unwrap_or_default(),
        Err(error) => {
            warnings.push(format!("{}: OCR indexing failed ({error}).", path.display()));
            String::new()
        }
    };
    let _ = std::fs::remove_file(&out_path);
    split_ocr_pages(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_ocr_returns_empty_without_warning() {
        let mut warnings = Vec::new();
        let out = extract_scanned_pdf(Path::new("/nonexistent/scan.pdf"), false, &mut warnings);
        assert!(out.is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn split_ocr_pages_handles_form_feed_and_empty() {
        assert!(split_ocr_pages("   \n\t ").is_empty());
        let pages = split_ocr_pages("First page\u{000c}\n  \u{000c}Third page");
        assert_eq!(pages, vec![(1, "First page".to_string()), (3, "Third page".to_string())]);
    }

    #[test]
    fn vault_config_missing_ocr_field_defaults_false() {
        let json = r#"{"folders":["/docs"],"includePdf":true,"includeOffice":true,"maxFileMb":25,"updatedAt":""}"#;
        let cfg: crate::vault::VaultConfig = serde_json::from_str(json).expect("deserialize legacy VaultConfig");
        assert!(!cfg.ocr_scanned_pdfs);
        assert_eq!(cfg.max_file_mb, 25);
    }
}
