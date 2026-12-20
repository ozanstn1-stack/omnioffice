//! Local Trust Store manager for custom root CAs (e.g. KamuSM / corporate CA)
//! combined with OS root stores during PDF signature verification.

use pdfcore::error::{PdfError, PdfResult};
use pdfcore::sign::{self, SignatureReport};
use pdfcore::trust;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TrustedRootInfo {
    pub fingerprint: String,
    pub subject: String,
    pub issuer: String,
    pub not_after: String,
    pub source: String,
}

fn roots_dir(app: &AppHandle) -> PdfResult<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| PdfError::Internal(format!("could not locate config dir: {e}")))?
        .join("trusted-roots");
    std::fs::create_dir_all(&dir)
        .map_err(|e| PdfError::Internal(format!("could not create trusted-roots dir: {e}")))?;
    Ok(dir)
}

fn fingerprint_file_stem(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn info_from_der(der: &[u8], source: &str) -> Option<TrustedRootInfo> {
    let (fingerprint, subject, issuer, not_after) = trust::describe_cert_der(der)?;
    Some(TrustedRootInfo { fingerprint, subject, issuer, not_after, source: source.to_string() })
}

pub(crate) fn add_root_at_dir(dir: &Path, cert_bytes: &[u8]) -> PdfResult<TrustedRootInfo> {
    std::fs::create_dir_all(dir).map_err(|e| PdfError::Internal(format!("could not create trusted-roots dir: {e}")))?;
    let ders = trust::parse_cert_ders_from_bytes(cert_bytes)?;
    let der = &ders[0];
    let stem = fingerprint_file_stem(der);
    let target = dir.join(format!("{stem}.der"));
    std::fs::write(&target, der).map_err(|e| PdfError::Internal(format!("could not save root cert: {e}")))?;
    info_from_der(der, "custom").ok_or_else(|| PdfError::Internal("failed to summarize saved root cert".into()))
}

pub(crate) fn list_roots_at_dir(dir: &Path) -> Vec<TrustedRootInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("der") {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(info) = info_from_der(&bytes, "custom") {
                out.push(info);
            }
        }
    }
    out.sort_by(|a, b| a.subject.cmp(&b.subject));
    out
}

pub(crate) fn remove_root_at_dir(dir: &Path, fingerprint: &str) -> bool {
    let target = fingerprint.trim().to_ascii_uppercase();
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("der") {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if sign::certificate_fingerprint(&bytes).is_ok_and(|fp| fp == target) {
                return std::fs::remove_file(&path).is_ok();
            }
        }
    }
    false
}

fn load_os_roots() -> Vec<Vec<u8>> {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Cryptography::{
            CertCloseStore, CertEnumCertificatesInStore, CertOpenSystemStoreW, CERT_CONTEXT,
        };
        let mut out = Vec::new();
        for store_name in ["ROOT\0", "CA\0"] {
            let wide: Vec<u16> = store_name.encode_utf16().collect();
            unsafe {
                if let Ok(store) = CertOpenSystemStoreW(None, windows::core::PCWSTR(wide.as_ptr())) {
                    let mut prev: Option<*const CERT_CONTEXT> = None;
                    loop {
                        let ctx = CertEnumCertificatesInStore(store, prev);
                        if ctx.is_null() {
                            break;
                        }
                        let der = std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize);
                        out.push(der.to_vec());
                        prev = Some(ctx);
                    }
                    let _ = CertCloseStore(Some(store), 0);
                }
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        let mut out = Vec::new();
        for bundle in ["/etc/ssl/certs/ca-certificates.crt", "/etc/ssl/cert.pem"] {
            if let Ok(bytes) = std::fs::read(bundle) {
                if let Ok(ders) = trust::parse_cert_ders_from_bytes(&bytes) {
                    out.extend(ders);
                    break;
                }
            }
        }
        out
    }
}

pub(crate) fn load_combined_roots(app: Option<&AppHandle>) -> Vec<Vec<u8>> {
    let mut roots = load_os_roots();
    if let Some(app) = app {
        if let Ok(dir) = roots_dir(app) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("der") {
                        if let Ok(bytes) = std::fs::read(&path) {
                            roots.push(bytes);
                        }
                    }
                }
            }
        }
    }
    roots
}

pub(crate) fn enrich_report_trust(app: Option<&AppHandle>, pdf_path: &Path, report: &mut SignatureReport) {
    let roots = load_combined_roots(app);
    if roots.is_empty() {
        return;
    }
    if let Ok(pdf_bytes) = std::fs::read(pdf_path) {
        trust::apply_trust_to_report(&pdf_bytes, report, &roots);
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn trust_store_list(app: AppHandle) -> Result<Vec<TrustedRootInfo>, PdfError> {
    let dir = roots_dir(&app)?;
    Ok(list_roots_at_dir(&dir))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn trust_store_add(app: AppHandle, path: String) -> Result<TrustedRootInfo, PdfError> {
    let bytes = crate::paths::read_input_file(&path, 5 * 1024 * 1024)?;
    let dir = roots_dir(&app)?;
    add_root_at_dir(&dir, &bytes)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn trust_store_remove(app: AppHandle, fingerprint: String) -> Result<bool, PdfError> {
    let dir = roots_dir(&app)?;
    Ok(remove_root_at_dir(&dir, &fingerprint))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_root_rejects_invalid_bytes_and_lists_empty_dir() {
        let dir = std::env::temp_dir().join(format!("omni-trust-{}", uuid::Uuid::new_v4().simple()));
        assert!(list_roots_at_dir(&dir).is_empty());
        assert!(add_root_at_dir(&dir, b"not a certificate").is_err());
        assert!(!remove_root_at_dir(&dir, "00:11"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprint_stem_is_lowercase_sha256_hex() {
        let stem = fingerprint_file_stem(b"abc");
        assert_eq!(stem.len(), 64);
        assert!(stem.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}
