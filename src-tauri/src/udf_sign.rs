//! UYAP `.udf` archive electronic signature verification (`sign.sgn` covering `content.xml`).

use base64::Engine;
use officecore::zip::ZipReader;
use pdfcore::sign::SignatureReport;
use std::path::Path;

/// True when `path` ends with `.udf` (case-insensitive) or the raw payload is a ZIP archive.
pub fn is_udf_path_or_zip(path: &Path, bytes: &[u8]) -> bool {
    let ext_is_udf = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("udf"));
    ext_is_udf || (!bytes.starts_with(b"%PDF-") && bytes.starts_with(b"PK\x03\x04"))
}

fn decode_cms_bytes(raw: &[u8]) -> Vec<u8> {
    if raw.first() == Some(&0x30) {
        return raw.to_vec();
    }
    let text = String::from_utf8_lossy(raw);
    let cleaned: String = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("-----"))
        .collect::<String>()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD.decode(cleaned.as_bytes()).unwrap_or_else(|_| raw.to_vec())
}

fn find_entry_bytes(zip: &ZipReader, exact_name: &str) -> Option<Vec<u8>> {
    let lower = exact_name.to_ascii_lowercase();
    for name in zip.names() {
        let base = name.rsplit('/').next().unwrap_or(name);
        if base.eq_ignore_ascii_case(&lower) {
            if let Ok(bytes) = zip.read(name) {
                return Some(bytes);
            }
        }
    }
    None
}

fn find_signature_entry(zip: &ZipReader) -> Option<(String, Vec<u8>)> {
    if let Some(bytes) = find_entry_bytes(zip, "sign.sgn") {
        return Some(("sign.sgn".to_string(), bytes));
    }
    for name in zip.names() {
        if name.to_ascii_lowercase().ends_with(".sgn") {
            if let Ok(bytes) = zip.read(name) {
                return Some((name.to_string(), bytes));
            }
        }
    }
    None
}

/// Verifies a UYAP `.udf` package's `sign.sgn` CMS/PKCS#7 signature against `content.xml`.
pub fn verify_udf_bytes(udf_bytes: &[u8], trust_roots: &[Vec<u8>]) -> SignatureReport {
    let Ok(zip) = ZipReader::open(udf_bytes.to_vec()) else {
        return SignatureReport { signatures: vec![], warnings: vec!["Could not open UYAP UDF archive.".into()] };
    };
    let Some(content_xml) = find_entry_bytes(&zip, "content.xml") else {
        return SignatureReport {
            signatures: vec![],
            warnings: vec!["UYAP UDF archive is missing content.xml.".into()],
        };
    };
    let Some((sig_name, sig_raw)) = find_signature_entry(&zip) else {
        return SignatureReport { signatures: vec![], warnings: vec![] };
    };
    let cms_der = decode_cms_bytes(&sig_raw);
    let info = pdfcore::cms_verify::verify_cms_signature(
        &content_xml,
        &cms_der,
        &format!("UYAP {sig_name}"),
        "UYAP.CAdES",
        trust_roots,
    );
    SignatureReport { signatures: vec![info], warnings: vec![] }
}

/// Re-evaluates a verified `.udf` report against the OS + custom trust store.
pub fn enrich_udf_report_trust(app: Option<&tauri::AppHandle>, path: &Path, report: &mut SignatureReport) {
    if report.signatures.is_empty() {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let roots = crate::trust_store::load_combined_roots(app);
    *report = verify_udf_bytes(&bytes, &roots);
}

#[cfg(test)]
mod tests {
    use super::*;
    use officecore::zip::ZipWriter;

    fn make_udf(content: &[u8], sig: Option<&[u8]>) -> Vec<u8> {
        let mut zw = ZipWriter::new();
        zw.add("content.xml", content);
        if let Some(s) = sig {
            zw.add("sign.sgn", s);
        }
        zw.finish()
    }

    #[test]
    fn unsigned_udf_reports_not_signed() {
        let bytes = make_udf(b"<template><elements/></template>", None);
        assert!(is_udf_path_or_zip(Path::new("dilekce.udf"), &bytes));
        let report = verify_udf_bytes(&bytes, &[]);
        assert!(report.warnings.is_empty());
        assert!(report.signatures.is_empty());
    }

    #[test]
    fn signed_udf_with_invalid_cms_reports_unverified_signature() {
        let bytes = make_udf(b"<template><elements/></template>", Some(b"not-a-valid-cms"));
        let report = verify_udf_bytes(&bytes, &[]);
        assert!(report.warnings.is_empty());
        assert_eq!(report.signatures.len(), 1);
        assert!(!report.signatures[0].digest_matches);
        assert!(!report.signatures[0].signature_valid);
        assert!(!report.signatures[0].modified_after_signing);
    }

    #[test]
    fn tampered_udf_missing_content_xml_reports_unreadable() {
        let mut zw = ZipWriter::new();
        zw.add("other.xml", b"<x/>");
        let report = verify_udf_bytes(&zw.finish(), &[]);
        assert!(!report.warnings.is_empty());
        assert!(report.signatures.is_empty());
    }
}
