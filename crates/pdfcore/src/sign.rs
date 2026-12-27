//! Real PDF digital signatures: CMS/PKCS#7 detached, X.509, SHA-256.
//!
//! Everything here is genuine cryptography - there is no placeholder, no
//! "demo signature" and no simulated verification anywhere in this module:
//!
//! * `sign_pdf` appends a real AcroForm signature field (with an optional
//!   visible appearance stream) to the document and embeds a detached CMS
//!   `SignedData` object whose signature covers the SHA-256 digest of the
//!   whole revision except the `/Contents` placeholder itself.
//! * `verify_signatures` parses the embedded CMS with the RustCrypto `cms`
//!   parser (an independent implementation from the hand written encoder),
//!   recomputes the byte-range digest and verifies the RSA/ECDSA signature
//!   with the signer certificate's public key.
//! * `parse_pkcs12` decrypts PKCS#12 (PFX) containers with pure Rust code so
//!   the exact same path works on Windows and on Android.
//!
//! Structure of the produced signature:
//!
//! ```text
//! /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached
//! /ByteRange [0 <contents-start> <contents-end> <file-end>]
//! /Contents <hex DER + zero padding>
//! ```
//!
//! The document is updated with a PDF incremental update (ISO 32000-1 7.5.6):
//! the original bytes are left untouched and only the new/updated objects, a
//! cross-reference section and a trailer are appended. The signature covers
//! the original bytes plus the appended revision, so the ByteRange digest is
//! stable and the original pages and content streams are preserved byte for
//! byte.
//!
//! Honest limitations (surfaced as `trust = "unknown"`):
//! * There is no system trust store and therefore no certificate path
//!   validation. A valid signature proves that the private key belonging to
//!   the embedded certificate signed these bytes - nothing more. Chain linkage
//!   is checked structurally (issuer/subject plus the certificate signature)
//!   but never reported as trusted.
//! * Revocation is checked only by `verify_signatures_online`, which the app
//!   calls when the user turned the online check on; the HTTP exchange is the
//!   app's, the request building and answer verification live in
//!   `crate::revocation`. A "not revoked" answer does not make a certificate
//!   trusted.
//! * Encrypted input PDFs are rejected; decrypt them first.
//! * PKCS#12 files protected with RC2/RC4 are rejected with a clear error
//!   (they are legacy-only); AES (PBES2) and 3DES (PKCS#12 PBE) are supported.

use crate::error::{PdfError, PdfResult};
use crate::revocation::{
    check_online, FetchBudget, LimitedFetcher, RevocationFetch, RevocationFetcher, RevocationInfo, RevocationSubject,
};
use const_oid::ObjectIdentifier;
use der::asn1::{Any, AnyRef, GeneralizedTime, ObjectIdentifier as DerObjectIdentifier, OctetString, UtcTime};
use der::{Decode, Encode, Tagged};
use hmac::{Hmac, Mac};
use lopdf::{dictionary, Dictionary, Document, IncrementalDocument, Object, Stream, StringFormat};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::{Signature as RsaSignature, SigningKey as RsaSigningKey, VerifyingKey as RsaVerifyingKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePublicKey};
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::collections::{BTreeSet, HashSet};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use x509_cert::Certificate;

// ---------------------------------------------------------------------------
// Object identifiers
// ---------------------------------------------------------------------------

/// `id-data` (RFC 5652): the content type of a detached signature payload.
const OID_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
/// `id-signedData` (RFC 5652).
const OID_SIGNED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
/// `id-encryptedData` (RFC 5652), used by encrypted PKCS#12 bags.
const OID_ENCRYPTED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.6");

const OID_ATTR_CONTENT_TYPE: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.3");
pub(crate) const OID_ATTR_MESSAGE_DIGEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
pub(crate) const OID_ATTR_SIGNING_TIME: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.5");

pub(crate) const OID_SHA1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.14.3.2.26");
const OID_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const OID_SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const OID_SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");

const OID_RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
pub(crate) const OID_SHA1_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.5");
const OID_SHA256_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
const OID_SHA384_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.12");
const OID_SHA512_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.13");

const OID_EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const OID_EC_P256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
const OID_ECDSA_WITH_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const OID_ECDSA_WITH_SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.3");
const OID_ECDSA_WITH_SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.4");

const OID_BASIC_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.19");
const OID_COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");

const OID_PBES2: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.5.13");
const OID_PKCS12_PBE_3DES_3KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.3");
const OID_PKCS12_PBE_3DES_2KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.4");
const OID_PKCS12_PBE_RC4_128: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.1");
const OID_PKCS12_PBE_RC4_40: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.2");
const OID_PKCS12_PBE_RC2_128: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.5");
const OID_PKCS12_PBE_RC2_40: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.6");

const OID_PKCS12_KEY_BAG: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.1");
const OID_PKCS12_SHROUDED_KEY_BAG: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.2");
const OID_PKCS12_CERT_BAG: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.3");
const OID_X509_CERTIFICATE: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.22.1");

// ---------------------------------------------------------------------------
// Options and reports (serde friendly for the Tauri layer)
// ---------------------------------------------------------------------------

/// Signature placement and metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignOptions {
    /// 1-based page number the signature widget is placed on.
    #[serde(default = "default_page")]
    pub page: u32,
    /// Widget rectangle in PDF points with the origin at the BOTTOM-LEFT of
    /// the unrotated page: `[x1, y1, x2, y2]`. `None` uses a 264x74 pt box in
    /// the bottom margin of the page (`[36, 36, 300, 110]`).
    #[serde(default)]
    pub rect: Option<[f32; 4]>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub contact: String,
    /// Draw a visible appearance (signer name, date, reason, location).
    #[serde(default = "default_true")]
    pub appearance: bool,
    /// Name written into `/Name` and the appearance. Falls back to the
    /// certificate common name when absent.
    #[serde(default)]
    pub signer_name: Option<String>,
    /// Draw a compact verification QR code inside the visible stamp when space allows.
    #[serde(default)]
    pub include_qr: bool,
}

fn default_page() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

impl Default for SignOptions {
    fn default() -> Self {
        Self {
            page: 1,
            rect: None,
            reason: String::new(),
            location: String::new(),
            contact: String::new(),
            appearance: true,
            signer_name: None,
            include_qr: false,
        }
    }
}

/// The default widget box: a small field in the bottom-left margin area of
/// the page (PDF points, bottom-left origin).
pub const DEFAULT_RECT: [f32; 4] = [36.0, 36.0, 300.0, 110.0];

/// Information about one X.509 certificate, extracted from the signature or
/// the PFX container. Never claims trust - see [`SignatureInfo::trust`].
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CertificateInfo {
    pub subject: String,
    pub issuer: String,
    pub serial_hex: String,
    pub not_before: String,
    pub not_after: String,
    pub expired: bool,
    pub is_ca: bool,
    /// SHA-256 fingerprint of the DER certificate, uppercase hex separated by
    /// colons (OpenSSL style).
    pub sha256_fingerprint: String,
}

/// Verification result for a single embedded signature.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInfo {
    pub field_name: String,
    pub sub_filter: String,
    /// The ByteRange covers the whole revision except the `/Contents` value.
    pub covers_whole_document: bool,
    /// Bytes were appended after this signature's own revision - a
    /// counter-signature, validation data (DSS) or any other incremental
    /// update. The signature is still valid for the revision it signed; it
    /// simply is not the last revision any more.
    #[serde(default)]
    pub superseded_by_later_revision: bool,
    /// The signed bytes no longer hash to the digest in the CMS, or the byte
    /// range leaves unsigned bytes *inside* the signed revision. An appended
    /// revision is not a modification and is reported separately above.
    pub modified_after_signing: bool,
    /// SHA-256 (or the declared digest) of the covered bytes matches the
    /// `messageDigest` signed attribute.
    pub digest_matches: bool,
    /// The RSA/ECDSA signature over the signed attributes verifies with the
    /// public key of the embedded signer certificate.
    pub signature_valid: bool,
    /// Signer certificate first, then the remaining embedded certificates in
    /// path order when the issuer links allow it.
    pub chain: Vec<CertificateInfo>,
    /// Every certificate in `chain` is issued (and signature-verified) by the
    /// next one.
    pub chain_linked: bool,
    /// The last certificate of the chain is self-signed.
    pub self_signed_chain: bool,
    pub signer: CertificateInfo,
    /// Signing time from the CMS `signingTime` attribute (RFC 3339, UTC).
    pub signing_time: Option<String>,
    /// RFC 3161 timestamp token time (`genTime`), when the signature carries
    /// one as an unsigned attribute. Present does not mean trusted: the TSA
    /// certificate chain and revocation status are not checked offline.
    #[serde(default)]
    pub timestamp: Option<String>,
    pub algorithm: String,
    /// `"trusted"`, `"untrusted"`, or `"unknown"` when no trust store was supplied.
    pub trust: String,
    /// Trust-chain status of the RFC 3161 TSA token when a trust store was supplied.
    #[serde(default)]
    pub tsa_trusted: Option<bool>,
    /// Human readable notes about anything that could not be checked.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Revocation status of the signer certificate. `not_checked` unless the
    /// signatures were verified with [`verify_signatures_online`].
    #[serde(default)]
    pub revocation: RevocationInfo,
}

/// Result of [`verify_signatures`].
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureReport {
    pub signatures: Vec<SignatureInfo>,
    /// Problems with the document itself rather than with one signature - for
    /// example a file that could not be parsed at all. Without this an empty
    /// signature list read exactly like "this PDF is unsigned".
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Decrypted PKCS#12 identity: the signer certificate, its private key in
/// PKCS#8 form and the remaining certificates of the container.
pub struct Pkcs12Identity {
    pub cert_der: Vec<u8>,
    pub key_pkcs8_der: Vec<u8>,
    pub chain_der: Vec<Vec<u8>>,
}

// ---------------------------------------------------------------------------
// Minimal DER writer
//
// The CMS structure is encoded by hand (with the `der`/`const-oid` types for
// object identifiers and times) so the exact bytes that are signed are under
// our control. Verification uses the independent RustCrypto `cms` parser.
// ---------------------------------------------------------------------------

pub(crate) fn der_length(out: &mut Vec<u8>, length: usize) {
    if length < 0x80 {
        out.push(length as u8);
    } else {
        let mut bytes = Vec::new();
        let mut value = length;
        while value > 0 {
            bytes.push((value & 0xFF) as u8);
            value >>= 8;
        }
        bytes.reverse();
        out.push(0x80 | bytes.len() as u8);
        out.extend_from_slice(&bytes);
    }
}

/// One DER TLV: tag, definite length, content.
pub(crate) fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + 6);
    out.push(tag);
    der_length(&mut out, content.len());
    out.extend_from_slice(content);
    out
}

pub(crate) fn der_sequence(parts: &[Vec<u8>]) -> Vec<u8> {
    let content: Vec<u8> = parts.concat();
    der_tlv(0x30, &content)
}

/// A `SET OF` value must be DER sorted (ascending by encoded bytes).
pub(crate) fn der_set_of(mut parts: Vec<Vec<u8>>) -> Vec<u8> {
    parts.sort();
    let content: Vec<u8> = parts.concat();
    der_tlv(0x31, &content)
}

pub(crate) fn der_oid(oid: ObjectIdentifier) -> Vec<u8> {
    der_tlv(0x06, oid.as_bytes())
}

pub(crate) fn der_octet_string(bytes: &[u8]) -> Vec<u8> {
    der_tlv(0x04, bytes)
}

pub(crate) fn der_integer_u64(value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut value = value;
    if value == 0 {
        bytes.push(0);
    }
    while value > 0 {
        bytes.push((value & 0xFF) as u8);
        value >>= 8;
    }
    bytes.reverse();
    if bytes[0] & 0x80 != 0 {
        bytes.insert(0, 0);
    }
    der_tlv(0x02, &bytes)
}

pub(crate) fn der_null() -> Vec<u8> {
    vec![0x05, 0x00]
}

/// Wraps `inner` (a complete TLV) in a context-specific constructed tag, which
/// covers both `[n] EXPLICIT` and `[n] IMPLICIT SET OF` (the content layout is
/// identical for constructed types).
pub(crate) fn der_context(tag_number: u8, inner: &[u8]) -> Vec<u8> {
    der_tlv(0xA0 | tag_number, inner)
}

// ---------------------------------------------------------------------------
// Hex helpers
// ---------------------------------------------------------------------------

pub(crate) fn to_hex_upper(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

pub(crate) fn fingerprint_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")
}

/// SHA-256 fingerprint of a DER certificate (OpenSSL style, colon separated).
pub fn certificate_fingerprint(cert_der: &[u8]) -> PdfResult<String> {
    let cert = Certificate::from_der(cert_der)
        .map_err(|err| PdfError::InvalidInput(format!("not a DER certificate: {err}")))?;
    Ok(fingerprint_hex(&cert.to_der().map_err(internal)?))
}

/// Returns the exact DER TLV at the start of `bytes` (ignoring any trailing
/// zero padding), or `None` when the length field is malformed.
pub(crate) fn der_exact_slice(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() < 2 {
        return None;
    }
    let first = bytes[1];
    let (header_len, length) = if first < 0x80 {
        (2usize, first as usize)
    } else {
        let count = (first & 0x7F) as usize;
        if count == 0 || count > 8 || bytes.len() < 2 + count {
            return None;
        }
        let mut length = 0usize;
        for byte in &bytes[2..2 + count] {
            length = length.checked_mul(256)?.checked_add(*byte as usize)?;
        }
        (2 + count, length)
    };
    let end = header_len.checked_add(length)?;
    if end > bytes.len() {
        return None;
    }
    Some(&bytes[..end])
}

fn internal(err: impl std::fmt::Display) -> PdfError {
    PdfError::Internal(err.to_string())
}

// ---------------------------------------------------------------------------
// Signing keys
// ---------------------------------------------------------------------------

/// Private key material supported for signing. RSA uses PKCS#1 v1.5 (the
/// scheme behind `rsaEncryption` in CMS) and P-256 uses ECDSA/SHA-256.
pub(crate) enum KeyMaterial {
    Rsa(RsaPrivateKey),
    P256(Box<p256::ecdsa::SigningKey>),
}

impl KeyMaterial {
    /// CMS `signatureAlgorithm` identifier.
    fn algorithm_identifier(&self) -> Vec<u8> {
        match self {
            // rsaEncryption carries a NULL parameter.
            KeyMaterial::Rsa(_) => der_sequence(&[der_oid(OID_RSA_ENCRYPTION), der_null()]),
            // ecdsa-with-SHA256 has absent parameters (RFC 5758).
            KeyMaterial::P256(_) => der_sequence(&[der_oid(OID_ECDSA_WITH_SHA256)]),
        }
    }

    fn sign(&self, message: &[u8]) -> PdfResult<Vec<u8>> {
        match self {
            KeyMaterial::Rsa(key) => {
                let signing_key = RsaSigningKey::<Sha256>::new(key.clone());
                let signature: RsaSignature = signing_key.sign(message);
                Ok(signature.to_vec())
            }
            KeyMaterial::P256(key) => {
                // `Signer` for ECDSA signing keys is deterministic (RFC 6979).
                let signature: p256::ecdsa::Signature = key.sign(message);
                Ok(signature.to_der().as_bytes().to_vec())
            }
        }
    }

    fn public_key_der(&self) -> PdfResult<Vec<u8>> {
        match self {
            KeyMaterial::Rsa(key) => {
                RsaPublicKey::from(key).to_public_key_der().map(|doc| doc.as_bytes().to_vec()).map_err(internal)
            }
            KeyMaterial::P256(key) => {
                key.verifying_key().to_public_key_der().map(|doc| doc.as_bytes().to_vec()).map_err(internal)
            }
        }
    }
}

/// Parses a private key in PKCS#8 (preferred) or PKCS#1 (RSA only) form.
pub(crate) fn parse_signing_key(key_der: &[u8]) -> PdfResult<KeyMaterial> {
    // PKCS#8 PrivateKeyInfo / OneAsymmetricKey. `pkcs8` also tolerates the
    // optional attributes field that Windows CNG exports include.
    let pkcs8_error = match pkcs8::PrivateKeyInfo::try_from(key_der) {
        Ok(info) => {
            if info.algorithm.oid == OID_RSA_ENCRYPTION {
                let key = RsaPrivateKey::from_pkcs8_der(key_der)
                    .map_err(|err| PdfError::InvalidInput(format!("invalid RSA private key: {err}")))?;
                return Ok(KeyMaterial::Rsa(key));
            }
            if info.algorithm.oid == OID_EC_PUBLIC_KEY {
                let curve = info.algorithm.parameters.and_then(|params| params.decode_as::<DerObjectIdentifier>().ok());
                if curve != Some(OID_EC_P256) {
                    return Err(PdfError::Unsupported("only P-256 EC keys are supported for signing".into()));
                }
                let key = p256::ecdsa::SigningKey::from_pkcs8_der(key_der)
                    .map_err(|err| PdfError::InvalidInput(format!("invalid P-256 private key: {err}")))?;
                return Ok(KeyMaterial::P256(Box::new(key)));
            }
            return Err(PdfError::Unsupported(format!("unsupported private key algorithm {}", info.algorithm.oid)));
        }
        Err(err) => err.to_string(),
    };
    // Bare PKCS#1 RSAPrivateKey.
    match RsaPrivateKey::from_pkcs1_der(key_der) {
        Ok(key) => Ok(KeyMaterial::Rsa(key)),
        Err(pkcs1_error) => Err(PdfError::InvalidInput(format!(
            "the private key is neither PKCS#8 ({pkcs8_error}) nor PKCS#1 ({pkcs1_error})"
        ))),
    }
}

/// Wraps a bare PKCS#1 RSA key into a PKCS#8 PrivateKeyInfo so callers always
/// receive the documented `key_pkcs8_der` shape.
fn wrap_pkcs1_as_pkcs8(pkcs1_der: &[u8]) -> Vec<u8> {
    let algorithm = der_sequence(&[der_oid(OID_RSA_ENCRYPTION), der_null()]);
    der_sequence(&[der_integer_u64(0), algorithm, der_octet_string(pkcs1_der)])
}

/// Normalizes any accepted private key encoding to PKCS#8.
fn normalize_key_der(key_der: &[u8]) -> Vec<u8> {
    if pkcs8::PrivateKeyInfo::try_from(key_der).is_ok() {
        key_der.to_vec()
    } else {
        wrap_pkcs1_as_pkcs8(key_der)
    }
}

/// True when the private key actually belongs to the certificate's public key.
fn key_matches_certificate(cert: &Certificate, key: &KeyMaterial) -> bool {
    let spki = match cert.tbs_certificate.subject_public_key_info.to_der() {
        Ok(spki) => spki,
        Err(_) => return false,
    };
    match key.public_key_der() {
        Ok(public) => public == spki,
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Certificate inspection
// ---------------------------------------------------------------------------

fn any_to_string(value: &Any) -> Option<String> {
    use der::Tag;
    match value.tag() {
        Tag::Utf8String => value.decode_as::<der::asn1::Utf8StringRef>().ok().map(|s| s.as_str().to_string()),
        Tag::PrintableString => value.decode_as::<der::asn1::PrintableStringRef>().ok().map(|s| s.as_str().to_string()),
        Tag::Ia5String => value.decode_as::<der::asn1::Ia5StringRef>().ok().map(|s| s.as_str().to_string()),
        Tag::BmpString => value.decode_as::<der::asn1::BmpString>().ok().map(|s| s.to_string()),
        _ => Some(String::from_utf8_lossy(value.value()).to_string()),
    }
}

/// Extracts the first common name from a subject/issuer name.
fn name_common_name(name: &x509_cert::name::Name) -> Option<String> {
    for rdn in name.0.iter() {
        for attribute in rdn.0.iter() {
            if attribute.oid == OID_COMMON_NAME {
                if let Some(text) = any_to_string(&attribute.value) {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn time_to_string(time: &x509_cert::time::Time) -> String {
    time.to_date_time().to_string()
}

fn time_is_expired(not_after: &x509_cert::time::Time) -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    not_after.to_unix_duration().as_secs() < now
}

pub(crate) fn certificate_is_ca(cert: &Certificate) -> bool {
    let extensions = match &cert.tbs_certificate.extensions {
        Some(extensions) => extensions,
        None => return false,
    };
    for extension in extensions {
        if extension.extn_id == OID_BASIC_CONSTRAINTS {
            if let Ok(constraints) = x509_cert::ext::pkix::BasicConstraints::from_der(extension.extn_value.as_bytes()) {
                return constraints.ca;
            }
        }
    }
    false
}

/// Builds the serializable certificate summary used everywhere in the report.
pub(crate) fn certificate_info(cert: &Certificate, der: &[u8]) -> CertificateInfo {
    let serial_bytes = cert.tbs_certificate.serial_number.as_bytes();
    // Drop the DER sign padding (a leading zero keeps the integer positive).
    let mut trimmed = serial_bytes;
    while trimmed.len() > 1 && trimmed[0] == 0 {
        trimmed = &trimmed[1..];
    }
    CertificateInfo {
        subject: cert.tbs_certificate.subject.to_string(),
        issuer: cert.tbs_certificate.issuer.to_string(),
        serial_hex: to_hex_upper(trimmed),
        not_before: time_to_string(&cert.tbs_certificate.validity.not_before),
        not_after: time_to_string(&cert.tbs_certificate.validity.not_after),
        expired: time_is_expired(&cert.tbs_certificate.validity.not_after),
        is_ca: certificate_is_ca(cert),
        sha256_fingerprint: fingerprint_hex(der),
    }
}

/// Digest implied by a combined signature algorithm OID (`sha256WithRSA...`,
/// `ecdsa-with-SHA256`, ...). Certificate signatures always use a combined
/// OID, unlike CMS SignerInfo which splits digest and signature algorithm.
pub(crate) fn digest_of_signature_algorithm(oid: ObjectIdentifier) -> Option<ObjectIdentifier> {
    match oid {
        OID_SHA1_WITH_RSA => Some(OID_SHA1),
        OID_SHA256_WITH_RSA => Some(OID_SHA256),
        OID_SHA384_WITH_RSA => Some(OID_SHA384),
        OID_SHA512_WITH_RSA => Some(OID_SHA512),
        OID_ECDSA_WITH_SHA256 => Some(OID_SHA256),
        OID_ECDSA_WITH_SHA384 => Some(OID_SHA384),
        OID_ECDSA_WITH_SHA512 => Some(OID_SHA512),
        _ => None,
    }
}

/// Verifies that `child` was signed by the public key of `parent`.
fn certificate_signed_by(child: &Certificate, parent: &Certificate) -> bool {
    let tbs = match child.tbs_certificate.to_der() {
        Ok(tbs) => tbs,
        Err(_) => return false,
    };
    let spki = match parent.tbs_certificate.subject_public_key_info.to_der() {
        Ok(spki) => spki,
        Err(_) => return false,
    };
    let digest = match digest_of_signature_algorithm(child.signature_algorithm.oid) {
        Some(digest) => digest,
        None => return false,
    };
    verify_signed_data(
        child.signature_algorithm.oid,
        digest,
        &spki,
        &tbs,
        child.signature.as_bytes().unwrap_or_default(),
    )
}

pub(crate) fn certificate_is_self_signed(cert: &Certificate) -> bool {
    cert.tbs_certificate.issuer == cert.tbs_certificate.subject && certificate_signed_by(cert, cert)
}

/// True when the certificate was signed by the CA that issued it (issuer name
/// matches subject and the signature verifies).
pub(crate) fn certificate_issued_by(child: &Certificate, parent: &Certificate) -> bool {
    child.tbs_certificate.issuer == parent.tbs_certificate.subject && certificate_signed_by(child, parent)
}

// ---------------------------------------------------------------------------
// Signature verification (shared by CMS signer info and certificate chains)
// ---------------------------------------------------------------------------

/// Verifies an RSA PKCS#1 v1.5 or ECDSA signature. `signature_algorithm` is
/// the OID from the SignerInfo (or the certificate signature), `digest_oid`
/// selects the hash; for ECDSA only P-256/SHA-256 is implemented.
pub(crate) fn verify_signed_data(
    signature_algorithm: ObjectIdentifier,
    digest_oid: ObjectIdentifier,
    spki_der: &[u8],
    message: &[u8],
    signature: &[u8],
) -> bool {
    match signature_algorithm {
        OID_RSA_ENCRYPTION | OID_SHA1_WITH_RSA | OID_SHA256_WITH_RSA | OID_SHA384_WITH_RSA | OID_SHA512_WITH_RSA => {
            let public_key = match RsaPublicKey::from_public_key_der(spki_der) {
                Ok(key) => key,
                Err(_) => return false,
            };
            let signature = match RsaSignature::try_from(signature) {
                Ok(signature) => signature,
                Err(_) => return false,
            };
            match digest_oid {
                OID_SHA1 => RsaVerifyingKey::<Sha1>::new(public_key).verify(message, &signature).is_ok(),
                OID_SHA256 => RsaVerifyingKey::<Sha256>::new(public_key).verify(message, &signature).is_ok(),
                OID_SHA384 => RsaVerifyingKey::<Sha384>::new(public_key).verify(message, &signature).is_ok(),
                OID_SHA512 => RsaVerifyingKey::<Sha512>::new(public_key).verify(message, &signature).is_ok(),
                _ => false,
            }
        }
        OID_ECDSA_WITH_SHA256 | OID_ECDSA_WITH_SHA384 | OID_ECDSA_WITH_SHA512 => {
            // The RustCrypto P-256 verifier hashes with SHA-256; other digests
            // would need another curve implementation and are not claimed.
            if digest_oid != OID_SHA256 {
                return false;
            }
            let public_key = match p256::ecdsa::VerifyingKey::from_public_key_der(spki_der) {
                Ok(key) => key,
                Err(_) => return false,
            };
            let signature = match p256::ecdsa::Signature::from_der(signature) {
                Ok(signature) => signature,
                Err(_) => return false,
            };
            public_key.verify(message, &signature).is_ok()
        }
        _ => false,
    }
}

pub(crate) fn hash_with_oid(oid: ObjectIdentifier, data: &[u8]) -> Option<Vec<u8>> {
    match oid {
        OID_SHA1 => Some(Sha1::digest(data).to_vec()),
        OID_SHA256 => Some(Sha256::digest(data).to_vec()),
        OID_SHA384 => Some(Sha384::digest(data).to_vec()),
        OID_SHA512 => Some(Sha512::digest(data).to_vec()),
        _ => None,
    }
}

pub(crate) fn digest_name(oid: ObjectIdentifier) -> String {
    match oid {
        OID_SHA1 => "SHA-1".to_string(),
        OID_SHA256 => "SHA-256".to_string(),
        OID_SHA384 => "SHA-384".to_string(),
        OID_SHA512 => "SHA-512".to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn signature_algorithm_name(oid: ObjectIdentifier) -> String {
    match oid {
        OID_RSA_ENCRYPTION => "RSA PKCS#1 v1.5".to_string(),
        OID_SHA1_WITH_RSA => "RSA PKCS#1 v1.5 (SHA-1)".to_string(),
        OID_SHA256_WITH_RSA => "RSA PKCS#1 v1.5 (SHA-256)".to_string(),
        OID_SHA384_WITH_RSA => "RSA PKCS#1 v1.5 (SHA-384)".to_string(),
        OID_SHA512_WITH_RSA => "RSA PKCS#1 v1.5 (SHA-512)".to_string(),
        OID_ECDSA_WITH_SHA256 => "ECDSA P-256 (SHA-256)".to_string(),
        OID_ECDSA_WITH_SHA384 => "ECDSA (SHA-384)".to_string(),
        OID_ECDSA_WITH_SHA512 => "ECDSA (SHA-512)".to_string(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Detached CMS SignedData (hand encoded)
// ---------------------------------------------------------------------------

pub(crate) struct SigningMoment {
    /// DER encoded UTCTime/GeneralizedTime for the signed attribute.
    der_time: Vec<u8>,
    /// `D:YYYYMMDDHHMMSSZ` for the PDF `/M` entry.
    pdf_date: String,
    /// Human readable UTC timestamp for the visible appearance.
    display: String,
}

pub(crate) fn signing_moment_now() -> PdfResult<SigningMoment> {
    let now = time::OffsetDateTime::now_utc();
    let datetime =
        der::DateTime::new(now.year() as u16, now.month() as u8, now.day(), now.hour(), now.minute(), now.second())
            .map_err(internal)?;
    // RFC 5652: dates through 2049 use UTCTime, later dates GeneralizedTime.
    let der_time = if (1950..=2049).contains(&now.year()) {
        UtcTime::from_date_time(datetime).map_err(internal)?.to_der().map_err(internal)?
    } else {
        GeneralizedTime::from_date_time(datetime).to_der().map_err(internal)?
    };
    Ok(SigningMoment {
        der_time,
        pdf_date: format!(
            "D:{:04}{:02}{:02}{:02}{:02}{:02}Z",
            now.year(),
            now.month() as u8,
            now.day(),
            now.hour(),
            now.minute(),
            now.second()
        ),
        display: format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            now.year(),
            now.month() as u8,
            now.day(),
            now.hour(),
            now.minute(),
            now.second()
        ),
    })
}

/// Builds a detached CMS `SignedData`:
/// * `encapContentInfo` is `id-data` with NO eContent (the PDF bytes are
///   covered through the ByteRange digest, not embedded);
/// * signed attributes are contentType, signingTime and messageDigest;
/// * the signature is computed over the DER `SET OF Attribute` (RFC 5652
///   requires the tag to be `SET OF`, not the `[0] IMPLICIT` form used inside
///   SignerInfo);
/// * the signer certificate and the provided chain are embedded.
pub(crate) enum SignerBackend<'a> {
    Key(&'a KeyMaterial),
    External(SignerAlgorithm, &'a DigestSigner<'a>),
}

impl SignerBackend<'_> {
    fn algorithm_identifier(&self) -> Vec<u8> {
        match self {
            SignerBackend::Key(key) => key.algorithm_identifier(),
            SignerBackend::External(SignerAlgorithm::RsaSha256, _) => {
                der_sequence(&[der_oid(OID_RSA_ENCRYPTION), der_null()])
            }
            SignerBackend::External(SignerAlgorithm::EcdsaP256Sha256, _) => {
                der_sequence(&[der_oid(OID_ECDSA_WITH_SHA256)])
            }
        }
    }

    fn sign(&self, signed_attrs_der: &[u8]) -> PdfResult<Vec<u8>> {
        match self {
            SignerBackend::Key(key) => key.sign(signed_attrs_der),
            SignerBackend::External(_, signer) => {
                let digest = Sha256::digest(signed_attrs_der);
                signer(&digest)
            }
        }
    }
}

pub(crate) fn build_detached_cms(
    message_digest: &[u8],
    moment: &SigningMoment,
    signer_der: &[u8],
    signer_cert: &Certificate,
    chain_der: &[Vec<u8>],
    backend: &SignerBackend<'_>,
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    let digest_algorithm = der_sequence(&[der_oid(OID_SHA256)]);

    let attr_content_type = der_sequence(&[der_oid(OID_ATTR_CONTENT_TYPE), der_set_of(vec![der_oid(OID_DATA)])]);
    let attr_signing_time = der_sequence(&[der_oid(OID_ATTR_SIGNING_TIME), der_set_of(vec![moment.der_time.clone()])]);
    let attr_message_digest =
        der_sequence(&[der_oid(OID_ATTR_MESSAGE_DIGEST), der_set_of(vec![der_octet_string(message_digest)])]);

    let mut attributes = [attr_content_type, attr_signing_time, attr_message_digest];
    attributes.sort();
    let signed_attrs_content: Vec<u8> = attributes.concat();

    let signature_input = der_tlv(0x31, &signed_attrs_content);
    let signature = backend.sign(&signature_input)?;

    let issuer_der = signer_cert.tbs_certificate.issuer.to_der().map_err(internal)?;
    let serial_der = der_tlv(0x02, signer_cert.tbs_certificate.serial_number.as_bytes());
    let sid = der_sequence(&[issuer_der, serial_der]);

    let unsigned_attrs = match timestamp {
        Some(provider) => {
            let token = provider(&signature)?;
            let attribute =
                der_sequence(&[der_oid(crate::timestamp::OID_ATTR_TIMESTAMP_TOKEN), der_set_of(vec![token])]);
            Some(der_context(1, &attribute))
        }
        None => None,
    };

    let mut signer_info_parts = vec![
        der_integer_u64(1),
        sid,
        digest_algorithm.clone(),
        der_context(0, &signed_attrs_content),
        backend.algorithm_identifier(),
        der_octet_string(&signature),
    ];
    if let Some(unsigned) = unsigned_attrs {
        signer_info_parts.push(unsigned);
    }
    let signer_info = der_sequence(&signer_info_parts);

    let mut certificates: Vec<Vec<u8>> = Vec::with_capacity(chain_der.len() + 1);
    certificates.push(signer_der.to_vec());
    certificates.extend(chain_der.iter().cloned());
    certificates.sort();
    certificates.dedup();
    let certificate_set: Vec<u8> = certificates.concat();

    let signed_data = der_sequence(&[
        der_integer_u64(1),
        der_set_of(vec![digest_algorithm]),
        der_sequence(&[der_oid(OID_DATA)]),
        der_context(0, &certificate_set),
        der_set_of(vec![signer_info]),
    ]);

    Ok(der_sequence(&[der_oid(OID_SIGNED_DATA), der_context(0, &signed_data)]))
}

#[path = "sign_pkcs12.rs"]
mod sign_pkcs12;
pub use sign_pkcs12::parse_pkcs12;
use sign_pkcs12::CONTENTS_DER_CAPACITY;

#[path = "sign_appearance.rs"]
mod sign_appearance;
use sign_appearance::{
    appearance_content, appearance_lines, append_page_annotation, attach_signature_field, existing_field_names,
    BYTE_RANGE_SLOT,
};

/// Real PDF signing. The document is updated incrementally: the original
/// bytes are preserved, the signature covers the whole revision, and the CMS
/// DER is written into the fixed size `/Contents` placeholder with zero
/// padding after the DER (which the byte range excludes entirely).
///
/// This is the no-timestamp entry point; [`sign_pdf_with_timestamp`] adds an
/// RFC 3161 token through a caller-provided exchange.
pub fn sign_pdf(
    input: &[u8],
    cert_der: &[u8],
    key_pkcs8_der: &[u8],
    chain_der: &[Vec<u8>],
    options: &SignOptions,
) -> PdfResult<Vec<u8>> {
    sign_pdf_with_timestamp(input, cert_der, key_pkcs8_der, chain_der, options, None)
}

/// Callback that exchanges a signature value for an RFC 3161 timestamp token
/// (the DER `ContentInfo` of the `TimeStampResp`). The application layer owns
/// the HTTP exchange over HTTPS; `pdfcore` never performs network requests.
pub type TimestampProvider<'a> = dyn Fn(&[u8]) -> PdfResult<Vec<u8>> + 'a;

/// Algorithm of an external hardware/CNG digest signer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignerAlgorithm {
    RsaSha256,
    EcdsaP256Sha256,
}

/// Callback receiving a 32-byte SHA-256 digest of the CMS signedAttrs SET.
pub type DigestSigner<'a> = dyn Fn(&[u8]) -> PdfResult<Vec<u8>> + 'a;

/// Signs a PDF with an external/hardware signer (e.g. Windows CNG / smartcard)
/// without exposing raw private key bytes to `pdfcore`.
pub fn sign_pdf_with_signer(
    input: &[u8],
    cert_der: &[u8],
    chain_der: &[Vec<u8>],
    algorithm: SignerAlgorithm,
    signer: &DigestSigner<'_>,
    options: &SignOptions,
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    let signer_cert = Certificate::from_der(cert_der)
        .map_err(|err| PdfError::InvalidInput(format!("invalid signing certificate: {err}")))?;
    let backend = SignerBackend::External(algorithm, signer);
    sign_pdf_inner(input, cert_der, &signer_cert, chain_der, &backend, options, timestamp)
}

/// [`sign_pdf`] with an optional RFC 3161 timestamp provider.
pub fn sign_pdf_with_timestamp(
    input: &[u8],
    cert_der: &[u8],
    key_pkcs8_der: &[u8],
    chain_der: &[Vec<u8>],
    options: &SignOptions,
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    let signer_cert = Certificate::from_der(cert_der)
        .map_err(|err| PdfError::InvalidInput(format!("invalid signing certificate: {err}")))?;
    let key = parse_signing_key(key_pkcs8_der)?;
    if !key_matches_certificate(&signer_cert, &key) {
        return Err(PdfError::InvalidInput("the private key does not belong to the signing certificate".into()));
    }
    let backend = SignerBackend::Key(&key);
    sign_pdf_inner(input, cert_der, &signer_cert, chain_der, &backend, options, timestamp)
}

/// Builds a detached CMS/PKCS#7 `SignedData` signature over arbitrary payload
/// bytes (e.g. UYAP `.udf` `content.xml`), reusing the same PKCS#12/key path
/// and optional RFC 3161 timestamp provider as PDF signing.
pub fn sign_detached_cms(
    payload: &[u8],
    cert_der: &[u8],
    key_pkcs8_der: &[u8],
    chain_der: &[Vec<u8>],
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    let signer_cert = Certificate::from_der(cert_der)
        .map_err(|err| PdfError::InvalidInput(format!("invalid signing certificate: {err}")))?;
    let key = parse_signing_key(key_pkcs8_der)?;
    if !key_matches_certificate(&signer_cert, &key) {
        return Err(PdfError::InvalidInput("the private key does not belong to the signing certificate".into()));
    }
    let digest = Sha256::digest(payload).to_vec();
    let moment = signing_moment_now()?;
    let backend = SignerBackend::Key(&key);
    build_detached_cms(&digest, &moment, cert_der, &signer_cert, chain_der, &backend, timestamp)
}

/// Builds a detached CMS/PKCS#7 `SignedData` signature over arbitrary payload
/// bytes using an external/hardware digest signer (e.g. Windows CNG / smartcard).
pub fn sign_detached_cms_with_signer(
    payload: &[u8],
    cert_der: &[u8],
    chain_der: &[Vec<u8>],
    algorithm: SignerAlgorithm,
    signer: &DigestSigner<'_>,
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    let signer_cert = Certificate::from_der(cert_der)
        .map_err(|err| PdfError::InvalidInput(format!("invalid signing certificate: {err}")))?;
    let digest = Sha256::digest(payload).to_vec();
    let moment = signing_moment_now()?;
    let backend = SignerBackend::External(algorithm, signer);
    build_detached_cms(&digest, &moment, cert_der, &signer_cert, chain_der, &backend, timestamp)
}

fn sign_pdf_inner(
    input: &[u8],
    cert_der: &[u8],
    signer_cert: &Certificate,
    chain_der: &[Vec<u8>],
    backend: &SignerBackend<'_>,
    options: &SignOptions,
    timestamp: Option<&TimestampProvider<'_>>,
) -> PdfResult<Vec<u8>> {
    // 2. Load and validate the PDF.
    let doc = Document::load_mem(input).map_err(|err| PdfError::from_lopdf(err, None))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err(PdfError::PasswordRequired);
    }
    if doc.get_pages().is_empty() {
        return Err(PdfError::InvalidPdf("the document has no pages".into()));
    }
    let mut inc = IncrementalDocument::create_from(input.to_vec(), doc);
    if inc.get_prev_documents().xref_start == 0 {
        return Err(PdfError::InvalidPdf(
            "the document has no usable cross-reference table and cannot be updated".into(),
        ));
    }

    let page_id = *inc.get_prev_documents().get_pages().get(&options.page).ok_or(PdfError::RangeOutOfBounds)?;
    let catalog_id = inc
        .get_prev_documents()
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| PdfError::InvalidPdf("the document has no catalog".into()))?;

    // Clone the page and catalog into the appended revision.
    inc.opt_clone_object_to_new_document(page_id)?;
    inc.opt_clone_object_to_new_document(catalog_id)?;

    let rect = options.rect.unwrap_or(DEFAULT_RECT);
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err(PdfError::InvalidInput("the signature rectangle is empty".into()));
    }
    let moment = signing_moment_now()?;

    // 3./4. Appearance stream (Form XObject) when requested. The text is drawn
    // with the embedded Type0 font, so Turkish names, reasons and locations
    // survive (base-14 Helvetica + WinAnsi wrote them as '?').
    let mut appearance_font: Option<crate::textfont::TextFont> = None;
    let appearance_id = if options.appearance {
        let width = rect[2] - rect[0];
        let height = rect[3] - rect[1];
        let signer_name = options
            .signer_name
            .clone()
            .or_else(|| name_common_name(&signer_cert.tbs_certificate.subject))
            .unwrap_or_default();
        let lines = appearance_lines(&signer_name, &moment, options);
        let chars: BTreeSet<char> = lines.join("").chars().collect();
        let font = crate::textfont::TextFont::create(&mut inc.new_document, &chars)?;
        let qr_payload = if options.include_qr {
            let digest = Sha256::digest(cert_der);
            let fp: String = digest.iter().take(8).map(|b| format!("{b:02X}")).collect();
            Some(format!("OmniOffice|SIG|{}|{}|{}", signer_name.trim(), moment.display, fp))
        } else {
            None
        };
        let content = appearance_content(&lines, &font, width, height, qr_payload.as_deref());
        let mut stream_dict = Dictionary::new();
        stream_dict.set("Type", "XObject");
        stream_dict.set("Subtype", "Form");
        stream_dict.set("FormType", 1i64);
        stream_dict.set("BBox", vec![Object::Real(0.0), Object::Real(0.0), Object::Real(width), Object::Real(height)]);
        stream_dict.set(
            "Resources",
            Object::Dictionary(dictionary! {
                "Font" => Object::Dictionary(dictionary! {
                    crate::textfont::RESOURCE_NAME => font.reference(),
                }),
            }),
        );
        appearance_font = Some(font);
        Some(inc.new_document.add_object(Object::Stream(Stream::new(stream_dict, content))))
    } else {
        None
    };

    // 5. Signature dictionary with fixed size placeholders for /ByteRange and
    //    /Contents. The placeholders are replaced in place (same length) after
    //    serialization, so all offsets stay valid.
    let field_name = {
        let taken = existing_field_names(inc.get_prev_documents());
        let mut index = 1;
        loop {
            let candidate = format!("Signature{index}");
            if !taken.contains(&candidate) {
                break candidate;
            }
            index += 1;
        }
    };
    let signer_name = options
        .signer_name
        .clone()
        .or_else(|| name_common_name(&signer_cert.tbs_certificate.subject))
        .unwrap_or_default();

    let mut signature_dict = Dictionary::new();
    signature_dict.set("Type", "Sig");
    signature_dict.set("Filter", "Adobe.PPKLite");
    signature_dict.set("SubFilter", "adbe.pkcs7.detached");
    signature_dict.set("ByteRange", Object::String(vec![b'0'; BYTE_RANGE_SLOT], StringFormat::Literal));
    signature_dict.set("Contents", Object::String(vec![0u8; CONTENTS_DER_CAPACITY], StringFormat::Hexadecimal));
    signature_dict.set("M", Object::String(moment.pdf_date.clone().into_bytes(), StringFormat::Literal));
    if !signer_name.is_empty() {
        signature_dict.set("Name", Object::String(signer_name.clone().into_bytes(), StringFormat::Literal));
    }
    if !options.reason.trim().is_empty() {
        signature_dict.set("Reason", Object::String(options.reason.trim().as_bytes().to_vec(), StringFormat::Literal));
    }
    if !options.location.trim().is_empty() {
        signature_dict
            .set("Location", Object::String(options.location.trim().as_bytes().to_vec(), StringFormat::Literal));
    }
    if !options.contact.trim().is_empty() {
        signature_dict
            .set("ContactInfo", Object::String(options.contact.trim().as_bytes().to_vec(), StringFormat::Literal));
    }
    let signature_id = inc.new_document.add_object(Object::Dictionary(signature_dict));

    // 6. Widget annotation / signature field.
    let mut field = Dictionary::new();
    field.set("Type", "Annot");
    field.set("Subtype", "Widget");
    field.set("FT", "Sig");
    field.set("T", Object::String(field_name.clone().into_bytes(), StringFormat::Literal));
    // Print (4) + Locked (128): the widget is part of the printed page and is
    // locked once signed.
    field.set("F", 132i64);
    field.set("Rect", vec![Object::Real(rect[0]), Object::Real(rect[1]), Object::Real(rect[2]), Object::Real(rect[3])]);
    field.set("P", Object::Reference(page_id));
    field.set("V", Object::Reference(signature_id));
    if let Some(appearance_id) = appearance_id {
        field.set(
            "AP",
            Object::Dictionary(dictionary! {
                "N" => Object::Reference(appearance_id),
            }),
        );
    }
    let field_id = inc.new_document.add_object(Object::Dictionary(field));

    append_page_annotation(&mut inc, page_id, field_id)?;
    attach_signature_field(&mut inc, catalog_id, field_id, appearance_font.as_ref())?;

    // 7. Serialize the incremental update and locate the placeholders.
    let mut output = Vec::new();
    inc.save_to(&mut output).map_err(|err| PdfError::ProcessingFailed(format!("could not write the PDF: {err}")))?;

    let contents_token: Vec<u8> = {
        let mut token = Vec::with_capacity(CONTENTS_DER_CAPACITY * 2 + 2);
        token.push(b'<');
        token.extend(std::iter::repeat_n(b'0', CONTENTS_DER_CAPACITY * 2));
        token.push(b'>');
        token
    };
    let byte_range_token: Vec<u8> = {
        let mut token = Vec::with_capacity(BYTE_RANGE_SLOT + 2);
        token.push(b'(');
        token.extend(std::iter::repeat_n(b'0', BYTE_RANGE_SLOT));
        token.push(b')');
        token
    };
    let contents_start = find_unique(&output, &contents_token)?;
    let byte_range_start = find_unique(&output, &byte_range_token)?;
    // `<` + hex + `>` is excluded from the byte range entirely.
    let contents_end = contents_start + contents_token.len();

    let byte_range = [0i64, contents_start as i64, contents_end as i64, (output.len() - contents_end) as i64];
    // Standard layout: [offset1 length1 offset2 length2].
    let byte_range_text = format!("[{} {} {} {}]", byte_range[0], byte_range[1], byte_range[2], byte_range[3]);
    if byte_range_text.len() > byte_range_token.len() {
        return Err(PdfError::Internal("the document is too large for the fixed size ByteRange placeholder".into()));
    }
    let mut padded = byte_range_text.into_bytes();
    padded.resize(byte_range_token.len(), b' ');
    output[byte_range_start..byte_range_start + byte_range_token.len()].copy_from_slice(&padded);

    // 8. Hash every covered byte and build the detached CMS.
    let mut hasher = Sha256::new();
    hasher.update(&output[..contents_start]);
    hasher.update(&output[contents_end..]);
    let digest = hasher.finalize();

    let cms = build_detached_cms(&digest, &moment, cert_der, signer_cert, chain_der, backend, timestamp)?;
    // The CMS must be a single well formed DER object; the parser here is the
    // same independent one used by verification.
    let cms_slice = der_exact_slice(&cms)
        .filter(|slice| slice.len() == cms.len())
        .ok_or_else(|| PdfError::Internal("the produced CMS is not valid DER".into()))?;
    let parsed = cms::content_info::ContentInfo::from_der(cms_slice)
        .map_err(|err| PdfError::Internal(format!("the produced CMS could not be parsed: {err}")))?;
    if parsed.content_type != OID_SIGNED_DATA {
        return Err(PdfError::Internal("the produced CMS is not SignedData".into()));
    }

    let hex = to_hex_upper(&cms);
    if hex.len() > CONTENTS_DER_CAPACITY * 2 {
        return Err(PdfError::InvalidInput("the certificate chain is too large for the signature placeholder".into()));
    }
    let hex_bytes = hex.as_bytes();
    output[contents_start + 1..contents_start + 1 + hex_bytes.len()].copy_from_slice(hex_bytes);
    // Everything after the DER stays '0' - that is the documented zero padding
    // inside /Contents; the byte range excludes the whole token, so the
    // padding never takes part in the digest.

    Ok(output)
}

/// Finds a byte pattern that must occur exactly once.
fn find_unique(haystack: &[u8], needle: &[u8]) -> PdfResult<usize> {
    let mut found: Option<usize> = None;
    let mut start = 0usize;
    while let Some(offset) = haystack[start..].windows(needle.len()).position(|window| window == needle) {
        let index = start + offset;
        if found.is_some() {
            return Err(PdfError::Internal("ambiguous signature placeholder in the produced PDF".into()));
        }
        found = Some(index);
        start = index + 1;
    }
    found.ok_or_else(|| PdfError::Internal("the signature placeholder was not found in the produced PDF".into()))
}

#[path = "sign_verify.rs"]
mod sign_verify;
pub(crate) use sign_verify::{chain_is_linked, order_chain, select_signer_certificate};
pub use sign_verify::{
    verify_signatures, verify_signatures_online, verify_signatures_online_at, verify_signatures_online_with_budget,
};
