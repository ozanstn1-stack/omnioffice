//! Detached and attached CMS/PKCS#7 verification helper for non-PDF containers
//! such as UYAP `.udf` (`sign.sgn` covering `content.xml`).

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::SignedData;
use der::asn1::{GeneralizedTime, OctetString, UtcTime};
use der::{Decode, Encode, Tag, Tagged};
use x509_cert::Certificate;

use std::time::Instant;

use crate::revocation::{
    check_online, FetchBudget, LimitedFetcher, RevocationFetcher, RevocationInfo, RevocationSubject,
};
use crate::sign::{
    certificate_info, certificate_is_self_signed, certificate_issued_by, chain_is_linked, digest_name, fingerprint_hex,
    hash_with_oid, order_chain, select_signer_certificate, signature_algorithm_name, verify_signed_data,
    CertificateInfo, SignatureInfo, OID_ATTR_MESSAGE_DIGEST, OID_ATTR_SIGNING_TIME, OID_SHA1, OID_SHA1_WITH_RSA,
};

type InspectedCms = (SignatureInfo, Option<Vec<u8>>, Option<Vec<u8>>, bool, Option<u64>);

fn inspect_cms_signature(
    content_bytes: &[u8],
    cms_der: &[u8],
    field_name: &str,
    sub_filter: &str,
    trust_roots: &[Vec<u8>],
) -> InspectedCms {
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
    let mut signer_der_out: Option<Vec<u8>> = None;
    let mut issuer_der_out: Option<Vec<u8>> = None;
    let mut signer_self_signed = false;
    let mut claimed_time_out: Option<u64> = None;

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
                claimed_time_out = claimed_time;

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
                    signer_self_signed = certificate_is_self_signed(&signer_cert);
                    issuer_der_out = embedded
                        .iter()
                        .find(|(der, cert)| *der != signer_der && certificate_issued_by(&signer_cert, cert))
                        .map(|(der, _)| der.clone())
                        .or_else(|| {
                            trust_roots.iter().find_map(|root_der| {
                                if root_der == &signer_der {
                                    return None;
                                }
                                let root_cert = Certificate::from_der(root_der).ok()?;
                                certificate_issued_by(&signer_cert, &root_cert).then(|| root_der.clone())
                            })
                        });
                    signer_der_out = Some(signer_der.clone());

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

    let info = SignatureInfo {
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
    };
    (info, signer_der_out, issuer_der_out, signer_self_signed, claimed_time_out)
}

/// Verifies a CMS/PKCS#7 `SignedData` signature over `content_bytes` and
/// optionally validates the signer and RFC 3161 TSA chains against `trust_roots`.
pub fn verify_cms_signature(
    content_bytes: &[u8],
    cms_der: &[u8],
    field_name: &str,
    sub_filter: &str,
    trust_roots: &[Vec<u8>],
) -> SignatureInfo {
    inspect_cms_signature(content_bytes, cms_der, field_name, sub_filter, trust_roots).0
}

/// Verifies a CMS/PKCS#7 `SignedData` signature and checks signer certificate
/// revocation online (OCSP, then CRL) using `fetch` within `budget`.
#[allow(clippy::too_many_arguments)]
pub fn verify_cms_signature_online_with_budget(
    content_bytes: &[u8],
    cms_der: &[u8],
    field_name: &str,
    sub_filter: &str,
    trust_roots: &[Vec<u8>],
    fetch: &RevocationFetcher<'_>,
    now: u64,
    budget: FetchBudget,
) -> SignatureInfo {
    let (mut info, signer_der, issuer_der, signer_self_signed, claimed_time) =
        inspect_cms_signature(content_bytes, cms_der, field_name, sub_filter, trust_roots);
    let limited = LimitedFetcher::new(fetch, budget);
    let limited_fetch = |request: crate::revocation::RevocationFetch<'_>| limited.fetch(request);
    info.revocation = match (signer_der, issuer_der) {
        (None, _) => RevocationInfo::unknown(
            "the signer certificate is not embedded, so its revocation status cannot be checked",
            now,
        ),
        (Some(_), None) if signer_self_signed => RevocationInfo::unknown(
            "the signer certificate is self-signed: no certificate authority publishes its revocation status",
            now,
        ),
        (Some(_), None) => RevocationInfo::unknown(
            "the certificate of the CA that issued the signer certificate is not embedded, so an OCSP or CRL \
             answer could not be verified",
            now,
        ),
        (Some(signer), Some(issuer)) => match limited.budget().exhausted(Instant::now()) {
            Some(reason) => RevocationInfo::unknown(
                format!("{}, so this signer certificate was not checked", reason.describe()),
                now,
            ),
            None => match RevocationSubject::new(&signer, &issuer) {
                Ok(subject) => check_online(&subject, &limited_fetch, now).qualified_by_signing_time(claimed_time),
                Err(error) => RevocationInfo::error(error.to_string(), now),
            },
        },
    };
    info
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

    #[test]
    fn cms_online_revocation_handles_self_signed_missing_issuer_and_exhausted_budget() {
        let (ca_der, leaf_der, leaf_key_der) = test_ca_and_leaf();
        let content = b"<template>online</template>";
        let cms_with_ca =
            crate::sign::sign_detached_cms(content, &leaf_der, &leaf_key_der, std::slice::from_ref(&ca_der), None)
                .expect("sign with ca");
        let fetch = |_req: crate::revocation::RevocationFetch<'_>| {
            Err(crate::error::PdfError::ProcessingFailed("no network in test".into()))
        };
        let now = crate::revocation::unix_now();

        let no_urls = verify_cms_signature_online_with_budget(
            content,
            &cms_with_ca,
            "UYAP sign.sgn",
            "UYAP.CAdES",
            std::slice::from_ref(&ca_der),
            &fetch,
            now,
            FetchBudget::standard(Instant::now()),
        );
        assert_eq!(no_urls.revocation.status, crate::revocation::RevocationStatus::Unknown);
        assert!(no_urls.signature_valid);

        let exhausted = verify_cms_signature_online_with_budget(
            content,
            &cms_with_ca,
            "UYAP sign.sgn",
            "UYAP.CAdES",
            std::slice::from_ref(&ca_der),
            &fetch,
            now,
            FetchBudget::new(0, Instant::now(), std::time::Duration::from_secs(10)),
        );
        assert_eq!(exhausted.revocation.status, crate::revocation::RevocationStatus::Unknown);

        let cms_without_ca =
            crate::sign::sign_detached_cms(content, &leaf_der, &leaf_key_der, &[], None).expect("sign without ca");
        let missing_ca = verify_cms_signature_online_with_budget(
            content,
            &cms_without_ca,
            "UYAP sign.sgn",
            "UYAP.CAdES",
            &[],
            &fetch,
            now,
            FetchBudget::standard(Instant::now()),
        );
        assert_eq!(missing_ca.revocation.status, crate::revocation::RevocationStatus::Unknown);
        assert!(missing_ca.revocation.detail.as_deref().unwrap_or("").contains("not embedded"));

        // Self-signed signer
        let ss_kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let ss_cert = rcgen::CertificateParams::new(vec!["self.example".into()]).unwrap().self_signed(&ss_kp).unwrap();
        let ss_cms =
            crate::sign::sign_detached_cms(content, ss_cert.der(), &ss_kp.serialize_der(), &[], None).expect("ss");
        let ss_info = verify_cms_signature_online_with_budget(
            content,
            &ss_cms,
            "UYAP sign.sgn",
            "UYAP.CAdES",
            &[],
            &fetch,
            now,
            FetchBudget::standard(Instant::now()),
        );
        assert!(ss_info.revocation.detail.as_deref().unwrap_or("").contains("self-signed"));
    }
}
