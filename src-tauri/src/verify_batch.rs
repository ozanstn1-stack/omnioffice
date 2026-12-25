//! Batch offline signature audit for PDF and UYAP `.udf` documents.

use pdfcore::error::PdfError;
use pdfcore::sign::SignatureReport;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_BATCH_VERIFY_FILES: usize = 200;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BatchVerifyEntry {
    pub path: String,
    pub file_name: String,
    pub format: String,
    pub verdict: String,
    pub signature_count: u32,
    pub valid_count: u32,
    pub trusted_count: u32,
    pub signer_summary: String,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

fn summarize_report(report: &SignatureReport) -> (&'static str, u32, u32, u32, String) {
    let total = report.signatures.len() as u32;
    if total == 0 {
        let unreadable = report.warnings.iter().any(|w| {
            let lower = w.to_ascii_lowercase();
            lower.contains("could not") || lower.contains("missing content.xml") || lower.contains("unparseable")
        });
        let verdict = if unreadable { "unreadable" } else { "unsigned" };
        return (verdict, 0, 0, 0, String::new());
    }
    let mut valid_count = 0u32;
    let mut trusted_count = 0u32;
    let mut has_invalid = false;
    let mut has_modified = false;
    let mut signers = Vec::new();
    for sig in &report.signatures {
        if !sig.signer.subject.trim().is_empty() && signers.len() < 3 {
            signers.push(sig.signer.subject.trim().to_string());
        }
        if !sig.signature_valid {
            has_invalid = true;
        } else if !sig.digest_matches || sig.modified_after_signing {
            has_modified = true;
        } else {
            valid_count += 1;
            if sig.trust == "trusted" {
                trusted_count += 1;
            }
        }
    }
    let verdict = if has_invalid {
        "invalid"
    } else if has_modified {
        "modified"
    } else {
        "valid"
    };
    (verdict, total, valid_count, trusted_count, signers.join("; "))
}

fn entry_from_error(display_path: &str, path: &Path, message: String) -> BatchVerifyEntry {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let format = if ext == "udf" { "udf" } else { "pdf" };
    BatchVerifyEntry {
        path: display_path.to_string(),
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        format: format.to_string(),
        verdict: "unreadable".to_string(),
        signature_count: 0,
        valid_count: 0,
        trusted_count: 0,
        signer_summary: String::new(),
        warnings: vec![],
        error: Some(message),
    }
}

fn verify_one_path(display_path: &str, path: &Path, roots: &[Vec<u8>]) -> BatchVerifyEntry {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) => return entry_from_error(display_path, path, err.to_string()),
    };
    if !meta.is_file() {
        return entry_from_error(display_path, path, "not a regular file".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return entry_from_error(display_path, path, "file exceeds 512 MB batch verification limit".into());
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => return entry_from_error(display_path, path, err.to_string()),
    };
    let is_udf = crate::udf_sign::is_udf_path_or_zip(path, &bytes);
    let report = if is_udf {
        crate::udf_sign::verify_udf_bytes(&bytes, roots)
    } else {
        pdfcore::trust::verify_signatures_with_trust(&bytes, roots)
    };
    let (verdict, signature_count, valid_count, trusted_count, signer_summary) = summarize_report(&report);
    BatchVerifyEntry {
        path: display_path.to_string(),
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        format: if is_udf { "udf".into() } else { "pdf".into() },
        verdict: verdict.to_string(),
        signature_count,
        valid_count,
        trusted_count,
        signer_summary,
        warnings: report.warnings,
        error: None,
    }
}

/// Verifies up to [`MAX_BATCH_VERIFY_FILES`] PDF or UYAP `.udf` paths offline.
pub fn verify_paths_batch(paths: &[PathBuf], roots: &[Vec<u8>]) -> Vec<BatchVerifyEntry> {
    paths
        .iter()
        .take(MAX_BATCH_VERIFY_FILES)
        .map(|path| verify_one_path(&path.to_string_lossy(), path, roots))
        .collect()
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// Formats batch signature audit entries as RFC 4180 CSV.
#[allow(dead_code)]
pub fn format_batch_verify_csv(entries: &[BatchVerifyEntry]) -> String {
    let mut out = String::from("fileName,format,verdict,signatureCount,validCount,trustedCount,signerSummary,error\n");
    for entry in entries {
        let fields = [
            csv_escape(&entry.file_name),
            csv_escape(&entry.format),
            csv_escape(&entry.verdict),
            entry.signature_count.to_string(),
            entry.valid_count.to_string(),
            entry.trusted_count.to_string(),
            csv_escape(&entry.signer_summary),
            csv_escape(entry.error.as_deref().unwrap_or("")),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    out
}

/// Formats batch signature audit entries as a GFM Markdown table.
#[allow(dead_code)]
pub fn format_batch_verify_markdown(entries: &[BatchVerifyEntry]) -> String {
    let mut out = String::from(
        "| File | Format | Verdict | Signatures | Valid | Trusted | Signer | Error |\n\
         | --- | --- | --- | ---: | ---: | ---: | --- | --- |\n",
    );
    for entry in entries {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('|', "\\|").replace(['\r', '\n'], " ");
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            esc(&entry.file_name),
            esc(&entry.format),
            esc(&entry.verdict),
            entry.signature_count,
            entry.valid_count,
            entry.trusted_count,
            esc(&entry.signer_summary),
            esc(entry.error.as_deref().unwrap_or("")),
        ));
    }
    out
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_verify_batch(app: tauri::AppHandle, paths: Vec<String>) -> Result<Vec<BatchVerifyEntry>, PdfError> {
    if paths.is_empty() {
        return Err(PdfError::InvalidInput("select at least one PDF or UDF file".into()));
    }
    if paths.len() > MAX_BATCH_VERIFY_FILES {
        return Err(PdfError::InvalidInput(format!("batch verify supports at most {MAX_BATCH_VERIFY_FILES} files")));
    }
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let roots = crate::trust_store::load_combined_roots(Some(&app));
        let mut out = Vec::with_capacity(paths.len());
        for raw in paths {
            match crate::paths::input_file(&raw) {
                Ok(validated) => out.push(verify_one_path(&raw, validated.as_path(), &roots)),
                Err(err) => out.push(entry_from_error(&raw, Path::new(&raw), err.to_string())),
            }
        }
        Ok(out)
    })
    .await
    .map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;
    use officecore::zip::ZipWriter;

    fn write_unsigned_pdf(path: &Path) {
        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let content = doc.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), b"BT ET".to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            "Contents" => content,
        });
        doc.objects.insert(
            pages_id,
            lopdf::Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page.into()],
                "Count" => 1i64,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    fn write_udf(path: &Path, content: &[u8], cms: &[u8]) {
        let mut zw = ZipWriter::new();
        zw.add("content.xml", content);
        zw.add("sign.sgn", cms);
        std::fs::write(path, zw.finish()).unwrap();
    }

    #[test]
    fn batch_verify_reports_unsigned_valid_tampered_and_missing_entries() {
        let dir = tempfile::tempdir().unwrap();
        let pdf_path = dir.path().join("unsigned.pdf");
        write_unsigned_pdf(&pdf_path);

        let kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let cert = rcgen::CertificateParams::new(vec!["signer.example".into()]).unwrap().self_signed(&kp).unwrap();
        let content = b"<template>ok</template>";
        let cms = pdfcore::sign::sign_detached_cms(content, cert.der(), &kp.serialize_der(), &[], None).unwrap();

        let valid_udf = dir.path().join("valid.udf");
        write_udf(&valid_udf, content, &cms);

        let tampered_udf = dir.path().join("tampered.udf");
        write_udf(&tampered_udf, b"<template>changed</template>", &cms);

        let missing = dir.path().join("missing.pdf");

        let entries = verify_paths_batch(&[pdf_path, valid_udf, tampered_udf, missing], &[cert.der().to_vec()]);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].verdict, "unsigned");
        assert_eq!(entries[1].verdict, "valid");
        assert_eq!(entries[1].trusted_count, 1);
        assert_eq!(entries[2].verdict, "modified");
        assert_eq!(entries[3].verdict, "unreadable");
        assert!(entries[3].error.is_some());

        let csv = format_batch_verify_csv(&entries);
        assert!(csv.starts_with("fileName,format,verdict,"));
        assert!(csv.contains("tampered.udf,udf,modified"));

        let md = format_batch_verify_markdown(&entries);
        assert!(md.contains("| valid.udf | udf | valid |"));
    }
}
