//! PDF signature inspection and offline/online verification.

use super::*;

// ---------------------------------------------------------------------------
// PDF signature verification
// ---------------------------------------------------------------------------

/// Maps signature dictionary object ids to their field names.
fn collect_signature_field_names(doc: &Document) -> std::collections::HashMap<lopdf::ObjectId, String> {
    let mut names = std::collections::HashMap::new();
    for (id, object) in &doc.objects {
        let dict = match object.as_dict() {
            Ok(dict) => dict,
            Err(_) => continue,
        };
        let is_signature_field =
            dict.get(b"FT").ok().and_then(|value| value.as_name().ok()).map(|name| name == b"Sig").unwrap_or(false);
        if !is_signature_field {
            continue;
        }
        let field_name = dict
            .get(b"T")
            .ok()
            .and_then(crate::docutil::pdf_text_value)
            .unwrap_or_else(|| format!("Signature{}", id.0));
        if let Ok(value_id) = dict.get(b"V").and_then(Object::as_reference) {
            names.insert(value_id, field_name);
        }
    }
    names
}

/// Computes the covered ranges and the total number of signed bytes.
fn byte_range_pairs(values: &[Object]) -> Option<Vec<(usize, usize)>> {
    if values.len() < 2 || !values.len().is_multiple_of(2) {
        return None;
    }
    let mut pairs = Vec::with_capacity(values.len() / 2);
    for chunk in values.as_chunks::<2>().0 {
        let start = crate::docutil::object_to_f64(&chunk[0])?;
        let length = crate::docutil::object_to_f64(&chunk[1])?;
        if start < 0.0 || length < 0.0 {
            return None;
        }
        // Float to int casts saturate, but the *sum* of a crafted pair can
        // still overflow: the release build would wrap silently and slice a
        // bogus window out of the file.
        let start = start as usize;
        let length = length as usize;
        start.checked_add(length)?;
        pairs.push((start, length));
    }
    Some(pairs)
}

/// One inspected signature plus the certificate material an online
/// revocation check needs (none of it is serialized).
struct InspectedSignature {
    info: SignatureInfo,
    signer_der: Option<Vec<u8>>,
    /// The embedded certificate that issued the signer certificate.
    issuer_der: Option<Vec<u8>>,
    signer_self_signed: bool,
    /// Timestamp `genTime`, else the `signingTime` attribute (Unix seconds).
    claimed_time: Option<u64>,
}

/// Inspects one signature dictionary. `pdf` is the complete raw file.
fn inspect_signature(pdf: &[u8], dict: &Dictionary, field_name: String) -> InspectedSignature {
    let mut notes: Vec<String> = Vec::new();
    let sub_filter = dict
        .get(b"SubFilter")
        .ok()
        .and_then(|value| value.as_name().ok())
        .map(|name| String::from_utf8_lossy(name).to_string())
        .unwrap_or_default();

    let contents: Vec<u8> = match dict.get(b"Contents") {
        Ok(Object::String(bytes, _)) => bytes.clone(),
        _ => Vec::new(),
    };
    let ranges =
        dict.get(b"ByteRange").ok().and_then(|value| value.as_array().ok()).and_then(|values| byte_range_pairs(values));

    let mut covers_whole_document = false;
    let mut superseded_by_later_revision = false;
    let mut unsigned_gap_inside_revision = false;
    let mut digest_matches = false;

    // The CMS occupies a prefix of /Contents; zero padding follows it. Decode
    // exactly the DER TLV and keep the rest for the coverage check.
    let cms_slice = der_exact_slice(&contents);
    let padding_ok = match cms_slice {
        Some(slice) => contents[slice.len()..].iter().all(|byte| *byte == 0),
        None => false,
    };
    if cms_slice.is_some() && !padding_ok {
        notes.push("the /Contents padding contains non-zero bytes".into());
    }

    // Coverage: every byte except the `<...>` (or `(...)`) token of /Contents
    // must be signed. Hex tokens are 2 characters per byte plus the delimiters.
    if let Some(ranges) = &ranges {
        let covered: usize = ranges.iter().fold(0usize, |total, (_, length)| total.saturating_add(*length));
        let mut intervals: Vec<(usize, usize)> =
            ranges.iter().map(|(start, length)| (*start, start.saturating_add(*length))).collect();
        intervals.sort();
        let mut gaps: Vec<(usize, usize)> = Vec::new();
        let mut cursor = 0usize;
        for (start, end) in &intervals {
            if *start > cursor {
                gaps.push((cursor, *start));
            }
            cursor = cursor.max(*end);
        }
        if cursor < pdf.len() {
            gaps.push((cursor, pdf.len()));
        }
        let token_length = contents.len() * 2 + 2;
        let starts_at_zero = intervals.first().map(|(start, _)| *start == 0).unwrap_or(false);
        let contents_gap =
            |gap: &(usize, usize)| gap.1 - gap.0 == token_length || gap.1 - gap.0 == token_length.saturating_sub(1);
        let whole =
            ranges.len() >= 2 && starts_at_zero && cursor == pdf.len() && gaps.len() == 1 && contents_gap(&gaps[0]);
        covers_whole_document = whole;
        // A gap that is neither the /Contents placeholder nor the tail of the
        // file means the signed revision itself contains unsigned bytes.
        unsigned_gap_inside_revision = gaps.iter().any(|gap| gap.1 < pdf.len() && !contents_gap(gap));
        // The revision signed here is intact, and the file simply continues:
        // that is a counter-signature or an appended validation block, not a
        // modification of this signature.
        superseded_by_later_revision = starts_at_zero && cursor < pdf.len() && !covers_whole_document;
        if covered > pdf.len() {
            notes.push("the byte range extends beyond the end of the file".into());
        }
    } else {
        notes.push("the signature has no usable /ByteRange".into());
    }

    // CMS parsing and cryptographic verification.
    let mut signer = CertificateInfo::default();
    let mut chain: Vec<CertificateInfo> = Vec::new();
    let mut chain_linked = false;
    let mut self_signed_chain = false;
    let mut signature_valid = false;
    let mut signing_time: Option<String> = None;
    let mut timestamp: Option<String> = None;
    let mut algorithm = String::from("unknown");
    let mut signer_der_out: Option<Vec<u8>> = None;
    let mut issuer_der: Option<Vec<u8>> = None;
    let mut signer_self_signed = false;
    let mut claimed_time: Option<u64> = None;

    match cms_slice.and_then(|slice| cms::content_info::ContentInfo::from_der(slice).ok()) {
        Some(content) => match content.content.decode_as::<cms::signed_data::SignedData>() {
            Ok(signed_data) => {
                let signer_info = signed_data.signer_infos.0.iter().next();
                match signer_info {
                    Some(info) => {
                        algorithm = format!(
                            "{} / {}",
                            signature_algorithm_name(info.signature_algorithm.oid),
                            digest_name(info.digest_alg.oid)
                        );
                        // SHA-1 is still accepted (old signatures must stay
                        // verifiable) but it must never be presented as equal
                        // to a modern digest.
                        if info.digest_alg.oid == OID_SHA1 || info.signature_algorithm.oid == OID_SHA1_WITH_RSA {
                            notes.push(
                                "This signature uses SHA-1, which is no longer considered collision resistant: treat it as weak even when every check passes."
                                    .into(),
                            );
                        }
                        // The signed bytes must hash to the messageDigest
                        // attribute.
                        let mut covered_bytes: Vec<u8> = Vec::new();
                        if let Some(ranges) = &ranges {
                            for (start, length) in ranges {
                                let end = start.saturating_add(*length).min(pdf.len());
                                if *start <= end {
                                    covered_bytes.extend_from_slice(&pdf[*start..end]);
                                }
                            }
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
                                    .and_then(|value| value.decode_as::<OctetString>().ok())
                                    .map(|octets| octets.as_bytes().to_vec())
                            })
                        });
                        if let (Some(expected), Some(computed)) =
                            (expected_digest, hash_with_oid(info.digest_alg.oid, &covered_bytes))
                        {
                            digest_matches = expected == computed;
                        }
                        let signed_at = info.signed_attrs.as_ref().and_then(|attrs| {
                            attrs.iter().find_map(|attribute| {
                                if attribute.oid != OID_ATTR_SIGNING_TIME {
                                    return None;
                                }
                                attribute.values.iter().next().and_then(|value| {
                                    // Time is a CHOICE; pick the branch by tag
                                    // (x509-cert's Time type does not implement
                                    // DecodeValue for `decode_as`).
                                    match value.tag() {
                                        der::Tag::UtcTime => value.decode_as::<UtcTime>().ok().map(|time| {
                                            (time.to_date_time().to_string(), time.to_unix_duration().as_secs())
                                        }),
                                        der::Tag::GeneralizedTime => {
                                            value.decode_as::<GeneralizedTime>().ok().map(|time| {
                                                (time.to_date_time().to_string(), time.to_unix_duration().as_secs())
                                            })
                                        }
                                        _ => None,
                                    }
                                })
                            })
                        });
                        signing_time = signed_at.as_ref().map(|(text, _)| text.clone());
                        // RFC 3161 timestamp token as an unsigned attribute.
                        timestamp = info.unsigned_attrs.as_ref().and_then(|attrs| {
                            attrs.iter().find_map(|attribute| {
                                if attribute.oid != crate::timestamp::OID_ATTR_TIMESTAMP_TOKEN {
                                    return None;
                                }
                                attribute
                                    .values
                                    .iter()
                                    .next()
                                    .and_then(|value| value.to_der().ok())
                                    .and_then(|der| crate::timestamp::parse_token_time(&der))
                            })
                        });
                        // The time an online revocation answer is compared
                        // with: the timestamp when there is one.
                        let timestamp_unix = timestamp.as_ref().and_then(|text| {
                            GeneralizedTime::from_der(&der_tlv(0x18, text.as_bytes()))
                                .ok()
                                .map(|time| time.to_unix_duration().as_secs())
                        });
                        claimed_time = timestamp_unix.or(signed_at.map(|(_, unix)| unix));

                        // Embedded certificates, ordered as a path starting at
                        // the signer.
                        let mut embedded: Vec<(Vec<u8>, Certificate)> = Vec::new();
                        if let Some(certificates) = &signed_data.certificates {
                            for choice in certificates.0.iter() {
                                if let cms::cert::CertificateChoices::Certificate(cert) = choice {
                                    if let Ok(der) = cert.to_der() {
                                        embedded.push((der, cert.clone()));
                                    }
                                }
                            }
                        }
                        let signer_cert = signer_info.and_then(|info| select_signer_certificate(&embedded, &info.sid));
                        if let Some((signer_der, signer_cert)) = signer_cert {
                            signer = certificate_info(&signer_cert, &signer_der);
                            // Verify the signature over the signed attributes.
                            if let (Some(attrs), Ok(spki)) = (
                                info.signed_attrs.as_ref(),
                                signer_cert.tbs_certificate.subject_public_key_info.to_der(),
                            ) {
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
                            // Build the chain: signer first, then any issuer
                            // links, then the remaining certificates.
                            chain = order_chain(&embedded, &signer_der, &signer_cert);
                            chain_linked = chain_is_linked(&embedded, &chain);
                            // The chain is "self signed" when it links all the
                            // way to a self-signed root certificate.
                            self_signed_chain = chain_linked
                                && chain
                                    .last()
                                    .and_then(|last| {
                                        embedded.iter().find(|(der, _)| last.sha256_fingerprint == fingerprint_hex(der))
                                    })
                                    .map(|(_, cert)| certificate_is_self_signed(cert))
                                    .unwrap_or(false);
                            signer_self_signed = certificate_is_self_signed(&signer_cert);
                            issuer_der = embedded
                                .iter()
                                .find(|(der, cert)| *der != signer_der && certificate_issued_by(&signer_cert, cert))
                                .map(|(der, _)| der.clone());
                            signer_der_out = Some(signer_der);
                        } else {
                            notes.push("the signer certificate is not embedded in the signature".into());
                        }
                    }
                    None => notes.push("the CMS contains no signer information".into()),
                }
            }
            Err(err) => notes.push(format!("the CMS SignedData could not be decoded: {err}")),
        },
        None => notes.push("the /Contents value is not a parseable CMS object".into()),
    }

    // Some signers omit the signingTime attribute; the /M dictionary entry is
    // then the only available timestamp.
    if signing_time.is_none() {
        signing_time =
            dict.get(b"M").ok().and_then(crate::docutil::pdf_text_value).filter(|text| !text.trim().is_empty());
    }

    // Only a digest mismatch (or unsigned bytes inside the signed range) counts
    // as a modification. Appending a revision used to set this flag too, which
    // painted every countersigned or timestamped document as tampered.
    let modified_after_signing = !digest_matches || unsigned_gap_inside_revision;
    superseded_by_later_revision = superseded_by_later_revision && digest_matches && signature_valid;

    let info = SignatureInfo {
        field_name,
        sub_filter,
        covers_whole_document,
        superseded_by_later_revision,
        modified_after_signing,
        digest_matches,
        signature_valid,
        chain,
        chain_linked,
        self_signed_chain,
        signer,
        signing_time,
        timestamp,
        algorithm,
        trust: "unknown".to_string(),
        tsa_trusted: None,
        notes,
        revocation: RevocationInfo::default(),
    };
    InspectedSignature { info, signer_der: signer_der_out, issuer_der, signer_self_signed, claimed_time }
}

/// Finds the certificate referenced by the SignerInfo identifier.
pub(crate) fn select_signer_certificate(
    embedded: &[(Vec<u8>, Certificate)],
    sid: &cms::signed_data::SignerIdentifier,
) -> Option<(Vec<u8>, Certificate)> {
    match sid {
        cms::signed_data::SignerIdentifier::IssuerAndSerialNumber(identifier) => {
            for (der, cert) in embedded {
                if cert.tbs_certificate.serial_number == identifier.serial_number
                    && cert.tbs_certificate.issuer == identifier.issuer
                {
                    return Some((der.clone(), cert.clone()));
                }
            }
            None
        }
        cms::signed_data::SignerIdentifier::SubjectKeyIdentifier(ski) => {
            for (der, cert) in embedded {
                let matches = cert
                    .tbs_certificate
                    .extensions
                    .as_ref()
                    .map(|extensions| {
                        extensions.iter().any(|extension| {
                            extension.extn_id == const_oid::db::rfc5280::ID_CE_SUBJECT_KEY_IDENTIFIER
                                && extension.extn_value.as_bytes() == ski.0.as_bytes()
                        })
                    })
                    .unwrap_or(false);
                if matches {
                    return Some((der.clone(), cert.clone()));
                }
            }
            None
        }
    }
}

/// Orders the embedded certificates as a path: signer, then each issuer, then
/// whatever is left.
pub(crate) fn order_chain(
    embedded: &[(Vec<u8>, Certificate)],
    signer_der: &[u8],
    signer_cert: &Certificate,
) -> Vec<CertificateInfo> {
    let mut ordered: Vec<CertificateInfo> = vec![certificate_info(signer_cert, signer_der)];
    let mut current = signer_cert.clone();
    let mut used: HashSet<Vec<u8>> = HashSet::new();
    used.insert(signer_der.to_vec());
    loop {
        let next = embedded.iter().find(|(der, cert)| !used.contains(der) && certificate_issued_by(&current, cert));
        match next {
            Some((der, cert)) => {
                ordered.push(certificate_info(cert, der));
                used.insert(der.clone());
                current = cert.clone();
            }
            None => break,
        }
    }
    // Append anything that did not fit the path (unrelated or out of order).
    for (der, cert) in embedded {
        if !used.contains(der) {
            ordered.push(certificate_info(cert, der));
        }
    }
    ordered
}

/// Every adjacent pair in `chain` must link (issuer name plus a valid
/// certificate signature).
pub(crate) fn chain_is_linked(embedded: &[(Vec<u8>, Certificate)], chain: &[CertificateInfo]) -> bool {
    if chain.len() < 2 {
        return true;
    }
    for window in chain.windows(2) {
        let child = embedded
            .iter()
            .find(|(_, cert)| fingerprint_hex(&cert.to_der().unwrap_or_default()) == window[0].sha256_fingerprint);
        let parent = embedded
            .iter()
            .find(|(_, cert)| fingerprint_hex(&cert.to_der().unwrap_or_default()) == window[1].sha256_fingerprint);
        match (child, parent) {
            (Some((_, child)), Some((_, parent))) => {
                if !certificate_issued_by(child, parent) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// Inspects every signature embedded in `pdf`; the second value carries the
/// document-level warnings.
fn inspect_signatures(pdf: &[u8]) -> (Vec<InspectedSignature>, Vec<String>) {
    let mut signatures = Vec::new();
    let doc = match Document::load_mem(pdf) {
        Ok(doc) => doc,
        Err(error) => {
            let warning =
                format!("The file could not be parsed as a PDF ({error}), so signatures could not be checked.");
            return (signatures, vec![warning]);
        }
    };
    let field_names = collect_signature_field_names(&doc);
    for (id, object) in &doc.objects {
        let dict = match object.as_dict() {
            Ok(dict) => dict,
            Err(_) => continue,
        };
        // A signature dictionary always carries /Contents and /ByteRange.
        let looks_like_signature = dict.get(b"ByteRange").is_ok() && dict.get(b"Contents").is_ok();
        if !looks_like_signature {
            continue;
        }
        let field_name = dict
            .get(b"T")
            .ok()
            .and_then(crate::docutil::pdf_text_value)
            .or_else(|| field_names.get(id).cloned())
            .unwrap_or_else(|| format!("Signature{}", id.0));
        signatures.push(inspect_signature(pdf, dict, field_name));
    }
    (signatures, Vec::new())
}

/// Verifies every signature embedded in `pdf`. Returns an empty list when the
/// bytes are not a parseable PDF. Never touches the network: every
/// `revocation` is `not_checked`.
pub fn verify_signatures(pdf: &[u8]) -> SignatureReport {
    let (inspected, warnings) = inspect_signatures(pdf);
    SignatureReport { signatures: inspected.into_iter().map(|entry| entry.info).collect(), warnings }
}

/// [`verify_signatures`] plus an online revocation check of each signer
/// certificate (OCSP, then the CRL) through `fetch`, which performs the HTTP
/// exchanges. The app calls this only when the user turned the check on.
pub fn verify_signatures_online(pdf: &[u8], fetch: &RevocationFetcher<'_>) -> SignatureReport {
    verify_signatures_online_at(pdf, fetch, crate::revocation::unix_now())
}

/// [`verify_signatures_online`] evaluated at Unix time `now`.
pub fn verify_signatures_online_at(pdf: &[u8], fetch: &RevocationFetcher<'_>, now: u64) -> SignatureReport {
    verify_signatures_online_with_budget(pdf, fetch, now, FetchBudget::standard(Instant::now()))
}

/// The key under which a network revocation answer is cached: the signer
/// certificate and the CA certificate it is checked against. The time a
/// signature claims to have been made is deliberately not part of it - it is
/// unverified signer input, so a PDF could otherwise multiply the requests by
/// forging many signing times. That time only qualifies the cached answer
/// afterwards ([`RevocationInfo::qualified_by_signing_time`]).
fn revocation_cache_key(signer_der: &[u8], issuer_der: &[u8]) -> (Vec<u8>, Vec<u8>) {
    (signer_der.to_vec(), issuer_der.to_vec())
}

/// [`verify_signatures_online_at`] with explicit limits: every request counts
/// against `budget` and identical requests are made once. Signers still
/// waiting when it runs out are reported as `unknown` with the reason.
pub fn verify_signatures_online_with_budget(
    pdf: &[u8],
    fetch: &RevocationFetcher<'_>,
    now: u64,
    budget: FetchBudget,
) -> SignatureReport {
    let (inspected, warnings) = inspect_signatures(pdf);
    let limited = LimitedFetcher::new(fetch, budget);
    let limited_fetch = |request: RevocationFetch<'_>| limited.fetch(request);
    // Several signatures by one signer ask the CA once.
    let mut answers: std::collections::HashMap<(Vec<u8>, Vec<u8>), RevocationInfo> = std::collections::HashMap::new();
    let mut signatures = Vec::with_capacity(inspected.len());
    for entry in inspected {
        let mut info = entry.info;
        info.revocation = match (entry.signer_der, entry.issuer_der) {
            (None, _) => RevocationInfo::unknown(
                "the signer certificate is not embedded, so its revocation status cannot be checked",
                now,
            ),
            (Some(_), None) if entry.signer_self_signed => RevocationInfo::unknown(
                "the signer certificate is self-signed: no certificate authority publishes its revocation status",
                now,
            ),
            (Some(_), None) => RevocationInfo::unknown(
                "the certificate of the CA that issued the signer certificate is not embedded, so an OCSP or CRL \
                 answer could not be verified",
                now,
            ),
            (Some(signer), Some(issuer)) => {
                let key = revocation_cache_key(&signer, &issuer);
                let answer = match answers.get(&key) {
                    Some(cached) => cached.clone(),
                    None => {
                        let fresh = match limited.budget().exhausted(Instant::now()) {
                            Some(reason) => RevocationInfo::unknown(
                                format!("{}, so this signer certificate was not checked", reason.describe()),
                                now,
                            ),
                            None => match RevocationSubject::new(&signer, &issuer) {
                                Ok(subject) => check_online(&subject, &limited_fetch, now),
                                Err(error) => RevocationInfo::error(error.to_string(), now),
                            },
                        };
                        answers.insert(key, fresh.clone());
                        fresh
                    }
                };
                answer.qualified_by_signing_time(entry.claimed_time)
            }
        };
        signatures.push(info);
    }
    SignatureReport { signatures, warnings }
}

// ---------------------------------------------------------------------------
// Tests for the private helpers live next to the public tests in
// tests/signature_test.rs; nothing below this line.
// ---------------------------------------------------------------------------
