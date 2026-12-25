//! Windows CNG (`NCryptSignHash`) direct signing for non-exportable keys and
//! USB e-İmza smartcards.
//!
//! All Win32 FFI calls live strictly inside `#[cfg(windows)]`; `crates/pdfcore`
//! remains `#![forbid(unsafe_code)]`. The `ecdsa_raw_to_der` helper is pure safe
//! Rust and unit-tested on every platform.

use pdfcore::error::{PdfError, PdfResult};

/// Converts a raw IEEE P1363 ECDSA P-256 signature (`r || s`, 64 bytes) into
/// canonical minimal ASN.1 DER (`SEQUENCE { INTEGER r, INTEGER s }`).
#[allow(dead_code)]
pub fn ecdsa_raw_to_der(raw: &[u8]) -> PdfResult<Vec<u8>> {
    if raw.len() != 64 {
        return Err(PdfError::InvalidInput(format!(
            "expected 64-byte raw ECDSA P-256 signature, got {} bytes",
            raw.len()
        )));
    }
    let encode_int = |slice: &[u8]| -> Vec<u8> {
        let mut s = slice;
        while s.len() > 1 && s[0] == 0 {
            s = &s[1..];
        }
        let mut body = Vec::with_capacity(s.len() + 1);
        if s[0] & 0x80 != 0 {
            body.push(0x00);
        }
        body.extend_from_slice(s);
        let mut tlv = Vec::with_capacity(2 + body.len());
        tlv.push(0x02);
        tlv.push(body.len() as u8);
        tlv.extend_from_slice(&body);
        tlv
    };
    let r = encode_int(&raw[..32]);
    let s = encode_int(&raw[32..]);
    let total = r.len() + s.len();
    let mut seq = Vec::with_capacity(2 + total);
    seq.push(0x30);
    seq.push(total as u8);
    seq.extend_from_slice(&r);
    seq.extend_from_slice(&s);
    Ok(seq)
}

#[cfg(windows)]
pub mod win {
    use super::ecdsa_raw_to_der;
    use pdfcore::error::{PdfError, PdfResult};
    use pdfcore::sign::{self, SignOptions, SignerAlgorithm, TimestampProvider};
    use windows::core::BOOL;
    use windows::Win32::Security::Cryptography::{
        CertCloseStore, CertEnumCertificatesInStore, CertFreeCertificateContext, CertOpenSystemStoreW,
        CryptAcquireCertificatePrivateKey, NCryptFreeObject, NCryptSignHash, BCRYPT_PKCS1_PADDING_INFO,
        BCRYPT_SHA256_ALGORITHM, CERT_CONTEXT, CERT_KEY_SPEC, CERT_NCRYPT_KEY_SPEC, CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG,
        CRYPT_ACQUIRE_SILENT_FLAG, HCRYPTPROV_OR_NCRYPT_KEY_HANDLE, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
        NCRYPT_PAD_PKCS1_FLAG,
    };

    struct NcryptGuard {
        handle: NCRYPT_KEY_HANDLE,
        must_free: bool,
    }

    impl Drop for NcryptGuard {
        fn drop(&mut self) {
            if self.must_free && self.handle.0 != 0 {
                unsafe {
                    let _ = NCryptFreeObject(NCRYPT_HANDLE(self.handle.0));
                }
            }
        }
    }

    fn detect_algorithm(cert_der: &[u8]) -> PdfResult<SignerAlgorithm> {
        if pdfcore::trust::is_ecdsa_cert_der(cert_der)? {
            Ok(SignerAlgorithm::EcdsaP256Sha256)
        } else {
            Ok(SignerAlgorithm::RsaSha256)
        }
    }

    unsafe fn sign_digest(key: NCRYPT_KEY_HANDLE, digest: &[u8], alg: SignerAlgorithm) -> PdfResult<Vec<u8>> {
        let (padding_ptr, flags) = match alg {
            SignerAlgorithm::RsaSha256 => {
                let info = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
                let mut len = 0u32;
                NCryptSignHash(key, Some(&info as *const _ as *const _), digest, None, &mut len, NCRYPT_PAD_PKCS1_FLAG)
                    .map_err(|e| PdfError::ProcessingFailed(format!("CNG sign size failed: {e}")))?;
                let mut sig = vec![0u8; len as usize];
                NCryptSignHash(
                    key,
                    Some(&info as *const _ as *const _),
                    digest,
                    Some(&mut sig),
                    &mut len,
                    NCRYPT_PAD_PKCS1_FLAG,
                )
                .map_err(|e| PdfError::ProcessingFailed(format!("CNG RSA sign failed: {e}")))?;
                sig.truncate(len as usize);
                return Ok(sig);
            }
            SignerAlgorithm::EcdsaP256Sha256 => (None, NCRYPT_FLAGS(0)),
        };
        let mut len = 0u32;
        NCryptSignHash(key, padding_ptr, digest, None, &mut len, flags)
            .map_err(|e| PdfError::ProcessingFailed(format!("CNG ECDSA sign size failed: {e}")))?;
        let mut raw = vec![0u8; len as usize];
        NCryptSignHash(key, padding_ptr, digest, Some(&mut raw), &mut len, flags)
            .map_err(|e| PdfError::ProcessingFailed(format!("CNG ECDSA sign failed: {e}")))?;
        raw.truncate(len as usize);
        ecdsa_raw_to_der(&raw)
    }

    unsafe fn with_cng_signer<T>(
        index: usize,
        f: impl FnOnce(&[u8], SignerAlgorithm, &sign::DigestSigner<'_>) -> PdfResult<T>,
    ) -> PdfResult<(T, Vec<u8>)> {
        let store_name: Vec<u16> = "MY\0".encode_utf16().collect();
        let store = CertOpenSystemStoreW(None, windows::core::PCWSTR(store_name.as_ptr()))
            .map_err(|e| PdfError::Internal(format!("could not open Windows MY store: {e}")))?;
        let mut prev: Option<*const CERT_CONTEXT> = None;
        let mut current = 0usize;
        let mut found: *const CERT_CONTEXT = std::ptr::null();
        loop {
            let cand = CertEnumCertificatesInStore(store, prev);
            if cand.is_null() {
                break;
            }
            if current == index {
                found = cand;
                break;
            }
            prev = Some(cand);
            current += 1;
        }
        if found.is_null() {
            let _ = CertCloseStore(Some(store), 0);
            return Err(PdfError::InvalidInput("certificate no longer exists in Windows store".into()));
        }
        let cert_der = std::slice::from_raw_parts((*found).pbCertEncoded, (*found).cbCertEncoded as usize).to_vec();
        let alg = detect_algorithm(&cert_der)?;

        let mut handle = HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(0);
        let mut key_spec = CERT_KEY_SPEC(0);
        let mut must_free = BOOL(0);
        let acquired = CryptAcquireCertificatePrivateKey(
            found,
            CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG | CRYPT_ACQUIRE_SILENT_FLAG,
            None,
            &mut handle,
            Some(&mut key_spec),
            Some(&mut must_free),
        )
        .or_else(|_| {
            CryptAcquireCertificatePrivateKey(
                found,
                CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG,
                None,
                &mut handle,
                Some(&mut key_spec),
                Some(&mut must_free),
            )
        });

        let _ = CertFreeCertificateContext(Some(found));
        let _ = CertCloseStore(Some(store), 0);

        acquired
            .map_err(|e| PdfError::Unsupported(format!("could not acquire CNG smartcard/non-exportable key ({e})")))?;
        if key_spec != CERT_NCRYPT_KEY_SPEC {
            return Err(PdfError::Unsupported(
                "certificate uses a non-exportable legacy CSP key; use a CNG/KSP provider or PFX".into(),
            ));
        }
        let guard = NcryptGuard { handle: NCRYPT_KEY_HANDLE(handle.0), must_free: must_free.as_bool() };
        let signer = |digest: &[u8]| sign_digest(guard.handle, digest, alg);
        let result = f(&cert_der, alg, &signer)?;
        Ok((result, cert_der))
    }

    /// Signs `pdf` directly through Windows CNG without exporting private key material.
    /// Attempts silent acquisition first, then falls back to interactive PIN UI.
    pub fn sign_pdf_with_store_index(
        index: usize,
        pdf: &[u8],
        options: &SignOptions,
        timestamp: Option<&TimestampProvider<'_>>,
    ) -> PdfResult<(Vec<u8>, Vec<u8>)> {
        unsafe {
            with_cng_signer(index, |cert_der, alg, signer| {
                sign::sign_pdf_with_signer(pdf, cert_der, &[], alg, signer, options, timestamp)
            })
        }
    }

    /// Signs an arbitrary detached CMS payload (e.g. UYAP `.udf` `content.xml`)
    /// directly through Windows CNG without exporting private key material.
    pub fn sign_detached_cms_with_store_index(
        index: usize,
        payload: &[u8],
        timestamp: Option<&TimestampProvider<'_>>,
    ) -> PdfResult<(Vec<u8>, Vec<u8>)> {
        unsafe {
            with_cng_signer(index, |cert_der, alg, signer| {
                sign::sign_detached_cms_with_signer(payload, cert_der, &[], alg, signer, timestamp)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecdsa_raw_to_der_strips_leading_zeros_and_pads_sign_bit() {
        let mut raw = [0u8; 64];
        raw[30] = 0x80; // needs sign-bit 0x00 prefix -> 3 bytes (00 80 00)
        raw[31] = 0x00;
        raw[63] = 0x07; // minimal 1 byte
        let der = ecdsa_raw_to_der(&raw).expect("encode der");
        assert_eq!(der, vec![0x30, 0x08, 0x02, 0x03, 0x00, 0x80, 0x00, 0x02, 0x01, 0x07]);
    }

    #[test]
    fn ecdsa_raw_to_der_rejects_wrong_length() {
        assert!(ecdsa_raw_to_der(&[1, 2, 3]).is_err());
    }
}
