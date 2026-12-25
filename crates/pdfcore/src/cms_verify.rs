//! Detached and attached CMS/PKCS#7 verification helper for non-PDF containers
//! such as UYAP `.udf` (`sign.sgn` covering `content.xml`).

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::SignedData;
use der::asn1::{GeneralizedTime, OctetString, UtcTime};
use der::{Decode, Encode, Tag, Tagged};
use x509_cert::Certificate;

use crate::revocation::RevocationInfo;
use crate::sign::{
    certificate_info, certificate_is_self_signed, chain_is_linked, digest_name, fingerprint_hex, hash_with_oid,
    order_chain, select_signer_certificate, signature_algorithm_name, verify_signed_data, CertificateInfo,
    SignatureInfo, OID_ATTR_MESSAGE_DIGEST, OID_ATTR_SIGNING_TIME, OID_SHA1, OID_SHA1_WITH_RSA,
};

/// Verifies a CMS/PKCS#7 `SignedData` signature over `content_bytes` and
/// optionally validates the signer and RFC 3161 TSA chains against `trust_roots`.
pub fn verify_cms_signature(
    content_bytes: &[u8],
    cms_der: &[u8],
    field_name: &str,
    sub_filter: &str,
    trust_roots: &[Vec<u8>],
) -> SignatureInfo {
    let mut notes = Vec::new();
    let mut parseable_cms = false;
    let mut digest_matches = false;
    let mut signature_valid = false;
    let mut signing_time: Option<String> = None;
    let mut timestamp: Option<String> = None;
    let mut tsa_token_der: Option<Vec<u8>> = None;
    let mut algorithm = String::from("unknown");
    let mut signer = CertificateInfo::default();
    let mut chain: Vec<CertificateInfo> = Vec::new();
    let mut chain_linked = false;
    let mut self_signed_chain = false;
    let mut trust = String::from("unknown");
    let mut tsa_trusted: Option<bool> = None;

    match ContentInfo::from_der(cms_der).ok().and_then(|ci| ci.content.decode_as::<SignedData>().ok()) {
        Some(signed_data) => {
            parseable_cms = true;
            let mut attached_mismatch = false;
            if let Some(econtent) = &signed_data.encap_content_info.econtent {
                if let Ok(octets) = econtent.decode_as::<OctetString>() {
                    if octets.as_bytes() != content_bytes {
                        attached_mismatch = true;
                        notes.push("attached CMS content does not match content.xml".into());
                    }
                }
            }
            if let Some(info) = signed_data.signer_infos.0.iter().next() {
                algorithm = format!(
                    "{} / {}",
                    signature_algorithm_name(info.signature_algorithm.oid),
                    digest_name(info.digest_alg.oid)
                );
                if info.digest_alg.oid == OID_SHA1 || info.signature_algorithm.oid == OID_SHA1_WITH_RSA {
                    notes.push(
                        "This signature uses SHA-1, which is no longer considered collision resistant: treat it as weak even when every check passes."
                            .into(),
                    );
                }
                let expected_digest = info.signed_attrs.as_ref().and_then(|attrs| {
                    attrs.iter().find_map(|attribute| {
                        if attribute.oid != OID_ATTR_MESSAGE_DIGEST {
                            return None;
                        }
                        attribute
                            .values
                            .iter()
                            .next()
                            .and_then(|v| v.decode_as::<OctetString>().ok())
                            .map(|o| o.as_bytes().to_vec())
                    })
                });
                if let (Some(expected), Some(computed)) =
                    (expected_digest, hash_with_oid(info.digest_alg.oid, content_bytes))
                {
                    digest_matches = !attached_mismatch && expected == computed;
                }
                let signed_at = info.signed_attrs.as_ref().and_then(|attrs| {
                    attrs.iter().find_map(|attribute| {
                        if attribute.oid != OID_ATTR_SIGNING_TIME {
                            return None;
                        }
                        attribute.values.iter().next().and_then(|value| match value.tag() {
                            Tag::UtcTime => value
                                .decode_as::<UtcTime>()
                                .ok()
                                .map(|t| (t.to_date_time().to_string(), t.to_unix_duration().as_secs())),
                            Tag::GeneralizedTime => value
                                .decode_as::<GeneralizedTime>()
                                .ok()
                                .map(|t| (t.to_date_time().to_string(), t.to_unix_duration().as_secs())),
                            _ => None,
                        })
                    })
                });
                signing_time = signed_at.as_ref().map(|(text, _)| text.clone());
                if let Some(unsigned) = &info.unsigned_attrs {
                    for attr in unsigned.iter() {
                        if attr.oid == crate::timestamp::OID_ATTR_TIMESTAMP_TOKEN {
                            if let Some(der) = attr.values.iter().next().and_then(|v| v.to_der().ok()) {
                                timestamp = crate::timestamp::parse_token_time(&der);
                                tsa_token_der = Some(der);
                                break;
                            }
                        }
                    }
                }
                let claimed_time = signed_at.map(|(_, unix)| unix);

                let mut embedded: Vec<(Vec<u8>, Certificate)> = Vec::new();
                if let Some(certificates) = &signed_data.certificates {
                    for choice in certificates.0.iter() {
                        if let CertificateChoices::Certificate(cert) = choice {
                            if let Ok(der) = cert.to_der() {
                                embedded.push((der, cert.clone()));
                            }
                        }
                    }
                }
                if let Some((signer_der, signer_cert)) = select_signer_certificate(&embedded, &info.sid) {
                    signer = certificate_info(&signer_cert, &signer_der);
                    if let (Some(attrs), Ok(spki)) =
                        (info.signed_attrs.as_ref(), signer_cert.tbs_certificate.subject_public_key_info.to_der())
                    {
                        if let Ok(attrs_der) = attrs.to_der() {
                            signature_valid = verify_signed_data(
                                info.signature_algorithm.oid,
                                info.digest_alg.oid,
                                &spki,
                                &attrs_der,
                                info.signature.as_bytes(),
                            );
                        }
                    }
                    chain = order_chain(&embedded, &signer_der, &signer_cert);
                    chain_linked = chain_is_linked(&embedded, &chain);
                    self_signed_chain = chain_linked
                        && chain
                            .last()
                            .and_then(|last| {
                                embedded.iter().find(|(der, _)| last.sha256_fingerprint == fingerprint_hex(der))
                            })
                            .map(|(_, cert)| certificate_is_self_signed(cert))
                            .unwrap_or(false);

                    let embedded_ders: Vec<Vec<u8>> = embedded.iter().map(|(d, _)| d.clone()).collect();
                    let outcome = crate::trust::evaluate_trust(&signer_der, &embedded_ders, trust_roots, claimed_time);
                    trust = outcome.status.to_string();
                    notes.extend(outcome.notes);
                    if let Some(tok_der) = &tsa_token_der {
                        tsa_trusted = crate::trust::evaluate_tsa_trust(tok_der, trust_roots);
                    }
                } else {
                    notes.push("the signer certificate is not embedded in the signature".into());
                }
            } else {
                notes.push("the CMS contains no signer information".into());
            }
        }
        None => notes.push("the signature payload is not a parseable CMS SignedData object".into()),
    }

    SignatureInfo {
        field_name: field_name.to_string(),
        sub_filter: sub_filter.to_string(),
        digest_matches,
        signature_valid,
        covers_whole_document: true,
        modified_after_signing: parseable_cms && !digest_matches,
        superseded_by_later_revision: false,
        signing_time,
        timestamp,
        algorithm,
        trust,
        tsa_trusted,
        notes,
        signer,
        chain,
        chain_linked,
        self_signed_chain,
        revocation: RevocationInfo::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sign::{build_detached_cms, parse_signing_key, signing_moment_now, SignerBackend};
    use sha2::{Digest, Sha256};

    fn test_ca_and_leaf() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut ca_params = rcgen::CertificateParams::new(vec!["ca.example".into()]).unwrap();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let ca_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let ca_cert = ca_params.self_signed(&ca_kp).unwrap();

        let leaf_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let leaf_params = rcgen::CertificateParams::new(vec!["signer.example".into()]).unwrap();
        let leaf_cert = leaf_params.signed_by(&leaf_kp, &ca_cert, &ca_kp).unwrap();
        (ca_cert.der().to_vec(), leaf_cert.der().to_vec(), leaf_kp.serialize_der())
    }

    #[test]
    fn detached_cms_verifies_valid_signature_and_trust_chain() {
        let (ca_der, leaf_der, leaf_key_der) = test_ca_and_leaf();
        let content = b"<template><elements><paragraph>Merhaba UYAP</paragraph></elements></template>";
        let digest = Sha256::digest(content).to_vec();
        let km = parse_signing_key(&leaf_key_der).expect("parse leaf key");
        let leaf_cert = Certificate::from_der(&leaf_der).expect("parse leaf cert");
        let moment = signing_moment_now().expect("signing moment");
        let cms = build_detached_cms(
            &digest,
            &moment,
            &leaf_der,
            &leaf_cert,
            std::slice::from_ref(&ca_der),
            &SignerBackend::Key(&km),
            None,
        )
        .expect("build detached cms");

        let trusted = verify_cms_signature(content, &cms, "UYAP sign.sgn", "UYAP.CAdES", &[ca_der]);
        assert!(trusted.digest_matches);
        assert!(trusted.signature_valid);
        assert!(!trusted.modified_after_signing);
        assert_eq!(trusted.trust, "trusted");

        let unknown = verify_cms_signature(content, &cms, "UYAP sign.sgn", "UYAP.CAdES", &[]);
        assert_eq!(unknown.trust, "unknown");
    }

    #[test]
    fn detached_cms_detects_tampered_content() {
        let (ca_der, leaf_der, leaf_key_der) = test_ca_and_leaf();
        let content = b"<template>original</template>";
        let digest = Sha256::digest(content).to_vec();
        let km = parse_signing_key(&leaf_key_der).expect("parse leaf key");
        let leaf_cert = Certificate::from_der(&leaf_der).expect("parse leaf cert");
        let moment = signing_moment_now().expect("signing moment");
        let cms = build_detached_cms(
            &digest,
            &moment,
            &leaf_der,
            &leaf_cert,
            std::slice::from_ref(&ca_der),
            &SignerBackend::Key(&km),
            None,
        )
        .expect("build detached cms");

        let info =
            verify_cms_signature(b"<template>tampered</template>", &cms, "UYAP sign.sgn", "UYAP.CAdES", &[ca_der]);
        assert!(!info.digest_matches);
        assert!(info.modified_after_signing);
    }

    #[test]
    fn sign_detached_cms_public_api_roundtrips_and_detects_tampering() {
        let (ca_der, leaf_der, leaf_key_der) = test_ca_and_leaf();
        let content = b"<template><elements><paragraph>Imza Testi</paragraph></elements></template>";
        let cms =
            crate::sign::sign_detached_cms(content, &leaf_der, &leaf_key_der, std::slice::from_ref(&ca_der), None)
                .expect("sign detached cms");
        let verified =
            verify_cms_signature(content, &cms, "UYAP sign.sgn", "UYAP.CAdES", std::slice::from_ref(&ca_der));
        assert!(verified.digest_matches);
        assert!(verified.signature_valid);
        assert_eq!(verified.trust, "trusted");

        let tampered =
            verify_cms_signature(b"<template>changed</template>", &cms, "UYAP sign.sgn", "UYAP.CAdES", &[ca_der]);
        assert!(!tampered.digest_matches);
        assert!(tampered.modified_after_signing);
    }
}
