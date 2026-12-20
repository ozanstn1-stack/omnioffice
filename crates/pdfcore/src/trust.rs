//! Offline X.509 trust-chain evaluation for PDF signatures and RFC 3161 TSA tokens.
//!
//! Honest trust semantics:
//! * `"unknown"` — no trust roots were supplied by the caller.
//! * `"trusted"` — a valid cryptographic path (verified signatures, CA basic
//!   constraints, validity window) links the signer to a supplied trusted root.
//! * `"untrusted"` — trust roots were supplied, but no valid anchored path exists.

use crate::sign::{certificate_is_ca, certificate_issued_by, der_exact_slice, SignatureReport};
use der::{Decode, Encode};
use std::collections::HashSet;
use x509_cert::Certificate;

const MAX_CHAIN_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustOutcome {
    pub status: &'static str,
    pub notes: Vec<String>,
}

fn cert_valid_at(cert: &Certificate, unix_secs: u64) -> bool {
    let nb = cert.tbs_certificate.validity.not_before.to_unix_duration().as_secs();
    let na = cert.tbs_certificate.validity.not_after.to_unix_duration().as_secs();
    unix_secs >= nb && unix_secs <= na
}

fn der_key(cert: &Certificate) -> Vec<u8> {
    cert.to_der().unwrap_or_default()
}

fn path_reaches_root(
    current: &Certificate,
    intermediates: &[Certificate],
    roots: &[Certificate],
    root_set: &HashSet<Vec<u8>>,
    visited: &mut HashSet<Vec<u8>>,
    at_unix_secs: u64,
    depth: usize,
) -> bool {
    if depth > MAX_CHAIN_DEPTH {
        return false;
    }
    let current_der = der_key(current);
    if !current_der.is_empty() && root_set.contains(&current_der) {
        return cert_valid_at(current, at_unix_secs);
    }
    if !cert_valid_at(current, at_unix_secs) {
        return false;
    }
    for root in roots {
        if certificate_issued_by(current, root) && cert_valid_at(root, at_unix_secs) {
            return true;
        }
    }
    for inter in intermediates {
        let key = der_key(inter);
        if key.is_empty() || visited.contains(&key) || !certificate_is_ca(inter) {
            continue;
        }
        if certificate_issued_by(current, inter) {
            visited.insert(key.clone());
            if path_reaches_root(inter, intermediates, roots, root_set, visited, at_unix_secs, depth + 1) {
                return true;
            }
            visited.remove(&key);
        }
    }
    false
}

/// Evaluates whether `signer_der` chains to any certificate in `trusted_roots_der`.
pub fn evaluate_trust(
    signer_der: &[u8],
    embedded_chain_der: &[Vec<u8>],
    trusted_roots_der: &[Vec<u8>],
    at_unix_secs: Option<u64>,
) -> TrustOutcome {
    if trusted_roots_der.is_empty() {
        return TrustOutcome { status: "unknown", notes: Vec::new() };
    }
    let Ok(signer) = Certificate::from_der(signer_der) else {
        return TrustOutcome {
            status: "untrusted",
            notes: vec!["signer certificate could not be parsed as X.509 DER".to_string()],
        };
    };
    let now = at_unix_secs.unwrap_or_else(crate::revocation::unix_now);
    if !cert_valid_at(&signer, now) {
        return TrustOutcome {
            status: "untrusted",
            notes: vec!["signer certificate is outside its validity period".to_string()],
        };
    }
    let roots: Vec<Certificate> = trusted_roots_der.iter().filter_map(|der| Certificate::from_der(der).ok()).collect();
    if roots.is_empty() {
        return TrustOutcome { status: "unknown", notes: Vec::new() };
    }
    let root_set: HashSet<Vec<u8>> = roots.iter().map(der_key).filter(|d| !d.is_empty()).collect();
    let intermediates: Vec<Certificate> =
        embedded_chain_der.iter().filter_map(|der| Certificate::from_der(der).ok()).collect();
    let mut visited = HashSet::new();
    visited.insert(der_key(&signer));

    if path_reaches_root(&signer, &intermediates, &roots, &root_set, &mut visited, now, 0) {
        TrustOutcome { status: "trusted", notes: Vec::new() }
    } else {
        TrustOutcome {
            status: "untrusted",
            notes: vec!["certificate chain does not anchor to a trusted root CA".to_string()],
        }
    }
}

/// Evaluates whether an embedded RFC 3161 TSA CMS token chains to `trusted_roots_der`.
pub fn evaluate_tsa_trust(tsa_cms_der: &[u8], trusted_roots_der: &[Vec<u8>]) -> Option<bool> {
    if trusted_roots_der.is_empty() {
        return None;
    }
    let slice = der_exact_slice(tsa_cms_der)?;
    let ci = cms::content_info::ContentInfo::from_der(slice).ok()?;
    let content_der = ci.content.to_der().ok()?;
    let sd = cms::signed_data::SignedData::from_der(&content_der).ok()?;
    let certs = sd.certificates.as_ref()?;
    let ders: Vec<Vec<u8>> = certs
        .0
        .iter()
        .filter_map(|choice| match choice {
            cms::cert::CertificateChoices::Certificate(cert) => cert.to_der().ok(),
            _ => None,
        })
        .collect();
    if ders.is_empty() {
        return Some(false);
    }
    let any_trusted = ders.iter().any(|der| evaluate_trust(der, &ders, trusted_roots_der, None).status == "trusted");
    Some(any_trusted)
}

/// Extracts CMS embedded certificates from a signature report's raw PDF bytes
/// and updates `trust` and `tsa_trusted` honestly against `trusted_roots_der`.
pub fn apply_trust_to_report(pdf: &[u8], report: &mut SignatureReport, trusted_roots_der: &[Vec<u8>]) {
    if trusted_roots_der.is_empty() {
        return;
    }
    let Ok(doc) = lopdf::Document::load_mem(pdf) else { return };
    for sig_info in &mut report.signatures {
        let Some((signer_der, chain_ders, tsa_der)) = extract_cms_certs(&doc, &sig_info.signer.sha256_fingerprint)
        else {
            sig_info.trust = "untrusted".to_string();
            continue;
        };
        let outcome = evaluate_trust(&signer_der, &chain_ders, trusted_roots_der, None);
        sig_info.trust = outcome.status.to_string();
        for note in outcome.notes {
            if !sig_info.notes.contains(&note) {
                sig_info.notes.push(note);
            }
        }
        if let Some(tsa) = tsa_der {
            sig_info.tsa_trusted = evaluate_tsa_trust(&tsa, trusted_roots_der);
        }
    }
}

fn extract_cms_certs(doc: &lopdf::Document, target_fp: &str) -> Option<(Vec<u8>, Vec<Vec<u8>>, Option<Vec<u8>>)> {
    for obj in doc.objects.values() {
        let Ok(dict) = obj.as_dict() else { continue };
        let is_sig = dict.get(b"Type").ok().and_then(|v| v.as_name().ok()).is_some_and(|n| n == b"Sig");
        if !is_sig {
            continue;
        }
        let Ok(lopdf::Object::String(bytes, _)) = dict.get(b"Contents") else { continue };
        let Some(slice) = der_exact_slice(bytes) else { continue };
        let Ok(ci) = cms::content_info::ContentInfo::from_der(slice) else { continue };
        let Ok(content_der) = ci.content.to_der() else { continue };
        let Ok(sd) = cms::signed_data::SignedData::from_der(&content_der) else { continue };
        let Some(certs) = sd.certificates.as_ref() else { continue };
        let ders: Vec<Vec<u8>> = certs
            .0
            .iter()
            .filter_map(|choice| match choice {
                cms::cert::CertificateChoices::Certificate(cert) => cert.to_der().ok(),
                _ => None,
            })
            .collect();
        let signer_match =
            ders.iter().find(|der| crate::sign::certificate_fingerprint(der).is_ok_and(|fp| fp == target_fp));
        if let Some(signer_der) = signer_match {
            let tsa_der = sd.signer_infos.0.iter().find_map(|si| {
                si.unsigned_attrs.as_ref()?.iter().find_map(|attr| {
                    if attr.oid != crate::timestamp::OID_ATTR_TIMESTAMP_TOKEN {
                        return None;
                    }
                    attr.values.iter().next().and_then(|v| v.to_der().ok())
                })
            });
            return Some((signer_der.clone(), ders, tsa_der));
        }
    }
    None
}

/// Verifies every signature in `pdf` and evaluates trust chains against `trusted_roots_der`.
pub fn verify_signatures_with_trust(pdf: &[u8], trusted_roots_der: &[Vec<u8>]) -> SignatureReport {
    let mut report = crate::sign::verify_signatures(pdf);
    apply_trust_to_report(pdf, &mut report, trusted_roots_der);
    report
}

fn decode_base64_pem(input: &str) -> Option<Vec<u8>> {
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Parses one or more X.509 certificates from PEM (`CERTIFICATE` blocks) or raw DER.
pub fn parse_cert_ders_from_bytes(bytes: &[u8]) -> crate::error::PdfResult<Vec<Vec<u8>>> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        let mut ders = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
            let after_start = &rest[start + "-----BEGIN CERTIFICATE-----".len()..];
            let Some(end) = after_start.find("-----END CERTIFICATE-----") else { break };
            let body = &after_start[..end];
            if let Some(raw) = decode_base64_pem(body) {
                if let Ok(cert) = Certificate::from_der(&raw) {
                    if let Ok(der) = cert.to_der() {
                        ders.push(der);
                    }
                }
            }
            rest = &after_start[end + "-----END CERTIFICATE-----".len()..];
        }
        if !ders.is_empty() {
            return Ok(ders);
        }
    }
    let cert = Certificate::from_der(bytes).map_err(|e| {
        crate::error::PdfError::InvalidInput(format!("file is not a valid DER/PEM X.509 certificate: {e}"))
    })?;
    let der = cert.to_der().map_err(|e| crate::error::PdfError::Internal(e.to_string()))?;
    Ok(vec![der])
}

/// Returns `(fingerprint, subject, issuer, not_after)` for a valid X.509 DER certificate.
pub fn describe_cert_der(der: &[u8]) -> Option<(String, String, String, String)> {
    let cert = Certificate::from_der(der).ok()?;
    let fingerprint = crate::sign::certificate_fingerprint(der).ok()?;
    Some((
        fingerprint,
        cert.tbs_certificate.subject.to_string(),
        cert.tbs_certificate.issuer.to_string(),
        cert.tbs_certificate.validity.not_after.to_string(),
    ))
}

/// Returns `true` when the certificate's SPKI uses EC public key (`1.2.840.10045.2.1`).
pub fn is_ecdsa_cert_der(der: &[u8]) -> crate::error::PdfResult<bool> {
    let cert = Certificate::from_der(der)
        .map_err(|e| crate::error::PdfError::InvalidInput(format!("invalid certificate DER: {e}")))?;
    Ok(cert.tbs_certificate.subject_public_key_info.algorithm.oid.to_string() == "1.2.840.10045.2.1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};

    fn make_ca_and_leaf(leaf_expired: bool) -> (Vec<u8>, Vec<u8>) {
        let mut ca_params = CertificateParams::new(vec!["Test Root CA".into()]).expect("ca params");
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca_key = KeyPair::generate().expect("ca key");
        let ca_cert = ca_params.self_signed(&ca_key).expect("ca cert");

        let mut leaf_params = CertificateParams::new(vec!["signer.example".into()]).expect("leaf params");
        if leaf_expired {
            leaf_params.not_before = time::OffsetDateTime::from_unix_timestamp(1_000_000).expect("nb");
            leaf_params.not_after = time::OffsetDateTime::from_unix_timestamp(2_000_000).expect("na");
        }
        let leaf_key = KeyPair::generate().expect("leaf key");
        let leaf_cert = leaf_params.signed_by(&leaf_key, &ca_cert, &ca_key).expect("leaf cert");
        (ca_cert.der().to_vec(), leaf_cert.der().to_vec())
    }

    #[test]
    fn empty_trust_store_reports_unknown() {
        let (_, leaf) = make_ca_and_leaf(false);
        assert_eq!(evaluate_trust(&leaf, &[], &[], None).status, "unknown");
    }

    #[test]
    fn ca_signed_leaf_is_trusted_only_when_ca_is_in_store() {
        let (ca, leaf) = make_ca_and_leaf(false);
        let (other_ca, _) = make_ca_and_leaf(false);
        assert_eq!(evaluate_trust(&leaf, &[], &[ca], None).status, "trusted");
        assert_eq!(evaluate_trust(&leaf, &[], &[other_ca], None).status, "untrusted");
    }

    #[test]
    fn expired_leaf_is_untrusted() {
        let (ca, expired_leaf) = make_ca_and_leaf(true);
        assert_eq!(evaluate_trust(&expired_leaf, &[], &[ca], None).status, "untrusted");
    }

    #[test]
    fn self_signed_cert_is_untrusted_unless_explicitly_pinned() {
        let (self_ca, _) = make_ca_and_leaf(false);
        let (other_ca, _) = make_ca_and_leaf(false);
        assert_eq!(evaluate_trust(&self_ca, &[], &[other_ca], None).status, "untrusted");
        assert_eq!(evaluate_trust(&self_ca, &[], std::slice::from_ref(&self_ca), None).status, "trusted");
    }

    #[test]
    fn cert_helpers_parse_pem_and_detect_ecdsa() {
        let mut params = CertificateParams::new(vec!["ec.example".into()]).expect("params");
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(rcgen::DnType::CommonName, "ec.example");
        let key = KeyPair::generate().expect("ec key");
        let cert = params.self_signed(&key).expect("cert");
        let ders = parse_cert_ders_from_bytes(cert.pem().as_bytes()).expect("parse pem");
        assert_eq!(ders.len(), 1);
        assert!(is_ecdsa_cert_der(&ders[0]).expect("is ecdsa"));
        let (fp, subj, _, _) = describe_cert_der(&ders[0]).expect("describe");
        assert!(!fp.is_empty());
        assert!(subj.contains("ec.example"));
    }
}
