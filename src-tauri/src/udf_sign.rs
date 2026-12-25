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

/// Verifies a UYAP `.udf` package's `sign.sgn` CMS/PKCS#7 signature against
/// `content.xml` and performs online OCSP/CRL revocation checking within `budget`.
pub fn verify_udf_bytes_online(
    udf_bytes: &[u8],
    trust_roots: &[Vec<u8>],
    fetch: &pdfcore::revocation::RevocationFetcher<'_>,
    now: u64,
    budget: pdfcore::revocation::FetchBudget,
) -> SignatureReport {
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
    let info = pdfcore::cms_verify::verify_cms_signature_online_with_budget(
        &content_xml,
        &cms_der,
        &format!("UYAP {sig_name}"),
        "UYAP.CAdES",
        trust_roots,
        fetch,
        now,
        budget,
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

/// Extracts `content.xml` from a UYAP `.udf` ZIP archive for detached signing.
pub fn extract_udf_content_xml(udf_bytes: &[u8]) -> Result<Vec<u8>, pdfcore::error::PdfError> {
    let zip = ZipReader::open(udf_bytes.to_vec())
        .map_err(|e| pdfcore::error::PdfError::InvalidInput(format!("Could not open UYAP UDF archive: {e}")))?;
    find_entry_bytes(&zip, "content.xml")
        .ok_or_else(|| pdfcore::error::PdfError::InvalidInput("UYAP UDF archive is missing content.xml.".into()))
}

/// Rewrites a UYAP `.udf` ZIP archive replacing any prior `.sgn` entry with a
/// fresh detached CMS/PKCS#7 `sign.sgn`.
pub fn embed_udf_signature(udf_bytes: &[u8], cms_der: &[u8]) -> Result<Vec<u8>, pdfcore::error::PdfError> {
    let zip = ZipReader::open(udf_bytes.to_vec())
        .map_err(|e| pdfcore::error::PdfError::InvalidInput(format!("Could not open UYAP UDF archive: {e}")))?;
    let mut writer = officecore::zip::ZipWriter::new();
    let names: Vec<String> = zip.names().map(str::to_string).collect();
    for name in names {
        if name.to_ascii_lowercase().ends_with(".sgn") {
            continue;
        }
        let data = zip
            .read(&name)
            .map_err(|e| pdfcore::error::PdfError::InvalidInput(format!("Could not read UDF entry {name}: {e}")))?;
        writer.add(&name, &data);
    }
    writer.add("sign.sgn", cms_der);
    Ok(writer.finish())
}

/// Signs a UYAP `.udf` archive's `content.xml` with a PKCS#8 private key and
/// embeds the resulting detached CMS/PKCS#7 signature as `sign.sgn`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn sign_udf_with_key(
    udf_bytes: &[u8],
    cert_der: &[u8],
    key_pkcs8_der: &[u8],
    chain_der: &[Vec<u8>],
    timestamp: Option<&pdfcore::sign::TimestampProvider<'_>>,
) -> Result<Vec<u8>, pdfcore::error::PdfError> {
    let content_xml = extract_udf_content_xml(udf_bytes)?;
    let cms_der = pdfcore::sign::sign_detached_cms(&content_xml, cert_der, key_pkcs8_der, chain_der, timestamp)?;
    embed_udf_signature(udf_bytes, &cms_der)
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

    #[test]
    fn sign_udf_with_key_produces_verifiable_sign_sgn_and_detects_tampering() {
        let mut ca_params = rcgen::CertificateParams::new(vec!["ca.test".into()]).expect("ca params");
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let ca_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("ca key");
        let ca_cert = ca_params.self_signed(&ca_kp).expect("ca cert");

        let leaf_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("leaf key");
        let leaf_params = rcgen::CertificateParams::new(vec!["avukat.test".into()]).expect("leaf params");
        let leaf_cert = leaf_params.signed_by(&leaf_kp, &ca_cert, &ca_kp).expect("leaf cert");

        let ca_der = ca_cert.der().to_vec();
        let leaf_der = leaf_cert.der().to_vec();
        let key_der = leaf_kp.serialize_der();

        let original = make_udf(b"<template><elements><paragraph>Dilekce</paragraph></elements></template>", None);
        let signed =
            sign_udf_with_key(&original, &leaf_der, &key_der, std::slice::from_ref(&ca_der), None).expect("sign udf");
        let report = verify_udf_bytes(&signed, std::slice::from_ref(&ca_der));
        assert_eq!(report.signatures.len(), 1);
        assert!(report.signatures[0].signature_valid);
        assert!(report.signatures[0].digest_matches);
        assert_eq!(report.signatures[0].trust, "trusted");

        let zip = ZipReader::open(signed).expect("open signed");
        let sig = find_entry_bytes(&zip, "sign.sgn").expect("sign.sgn present");
        let tampered =
            make_udf(b"<template><elements><paragraph>Degisti</paragraph></elements></template>", Some(&sig));
        let tampered_report = verify_udf_bytes(&tampered, &[ca_der]);
        assert_eq!(tampered_report.signatures.len(), 1);
        assert!(!tampered_report.signatures[0].digest_matches);
        assert!(tampered_report.signatures[0].modified_after_signing);
    }

    #[test]
    fn verify_udf_bytes_online_checks_budget_and_missing_issuer() {
        let mut ca_params = rcgen::CertificateParams::new(vec!["ca.test".into()]).expect("ca params");
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let ca_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("ca key");
        let ca_cert = ca_params.self_signed(&ca_kp).expect("ca cert");
        let leaf_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("leaf key");
        let leaf_cert = rcgen::CertificateParams::new(vec!["avukat.test".into()])
            .expect("leaf params")
            .signed_by(&leaf_kp, &ca_cert, &ca_kp)
            .expect("leaf cert");
        let original = make_udf(b"<template><elements><paragraph>Online</paragraph></elements></template>", None);
        let signed =
            sign_udf_with_key(&original, leaf_cert.der(), &leaf_kp.serialize_der(), &[ca_cert.der().to_vec()], None)
                .expect("sign udf");
        let fetch = |_req: pdfcore::revocation::RevocationFetch<'_>| {
            Err(pdfcore::error::PdfError::ProcessingFailed("offline".into()))
        };
        let report = verify_udf_bytes_online(
            &signed,
            &[ca_cert.der().to_vec()],
            &fetch,
            pdfcore::revocation::unix_now(),
            pdfcore::revocation::FetchBudget::standard(std::time::Instant::now()),
        );
        assert_eq!(report.signatures.len(), 1);
        assert!(report.signatures[0].signature_valid);
        assert!(report.warnings.is_empty());
        assert_eq!(report.signatures[0].revocation.status, pdfcore::revocation::RevocationStatus::Unknown);
    }
}
