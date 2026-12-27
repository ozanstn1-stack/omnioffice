//! PKCS#12 (PFX) parsing helpers for PDF signing.

use super::*;

// ---------------------------------------------------------------------------
// PKCS#12 (PFX) parsing
// ---------------------------------------------------------------------------

/// EncryptedPrivateKeyInfo: SEQUENCE { AlgorithmIdentifier, OCTET STRING }.
#[derive(der::Sequence)]
struct EncryptedPrivateKeyInfoLite {
    algorithm: x509_cert::spki::AlgorithmIdentifierOwned,
    encrypted_data: OctetString,
}

/// Decrypts a PKCS#12 PBE (PBES1, SHA-1 KDF) protected payload with 3DES.
/// `key_len` is 24 for 3-key 3DES and 16 for the legacy 2-key variant.
fn pkcs12_pbe_3des_decrypt(parameters: &Any, ciphertext: &[u8], password: &str, key_len: usize) -> PdfResult<Vec<u8>> {
    use cbc::cipher::{block_padding::Pkcs7, BlockModeDecrypt, KeyIvInit};

    let (salt, iterations) = parse_pbe_params(parameters)?;
    let key = pkcs12::kdf::derive_key_utf8::<Sha1>(
        password,
        &salt,
        pkcs12::kdf::Pkcs12KeyType::EncryptionKey,
        iterations,
        key_len,
    )
    .map_err(|err| PdfError::ProcessingFailed(format!("PKCS#12 key derivation failed: {err}")))?;
    let iv = pkcs12::kdf::derive_key_utf8::<Sha1>(password, &salt, pkcs12::kdf::Pkcs12KeyType::Iv, iterations, 8)
        .map_err(|err| PdfError::ProcessingFailed(format!("PKCS#12 IV derivation failed: {err}")))?;

    // The 2-key variant expands K1||K2 to K1||K2||K1.
    let mut key24 = [0u8; 24];
    key24[..key_len].copy_from_slice(&key[..key_len]);
    if key_len == 16 {
        key24[16..].copy_from_slice(&key[..8]);
    }

    let mut buffer = ciphertext.to_vec();
    let plain = cbc::Decryptor::<des::TdesEde3>::new_from_slices(&key24, &iv)
        .map_err(|err| PdfError::ProcessingFailed(format!("3DES setup failed: {err}")))?
        .decrypt_padded::<Pkcs7>(&mut buffer)
        .map_err(|_| PdfError::WrongPassword)?;
    Ok(plain.to_vec())
}

/// Reads the `pkcs-12PbeParams ::= SEQUENCE { salt OCTET STRING, iterations
/// INTEGER }` structure.
fn parse_pbe_params(parameters: &Any) -> PdfResult<(Vec<u8>, i32)> {
    #[derive(der::Sequence)]
    struct Pkcs12PbeParams {
        salt: OctetString,
        iterations: i32,
    }
    // `Any::value()` is only the SEQUENCE content; re-encode the complete TLV.
    let der = parameters.to_der().map_err(internal)?;
    let params = Pkcs12PbeParams::from_der(&der)
        .map_err(|err| PdfError::InvalidInput(format!("invalid PKCS#12 PBE parameters: {err}")))?;
    if params.iterations <= 0 {
        return Err(PdfError::InvalidInput("invalid PKCS#12 PBE iteration count".into()));
    }
    Ok((params.salt.as_bytes().to_vec(), params.iterations))
}

/// Decrypts a PKCS#12 encrypted bag with the declared password-based
/// encryption scheme. Supports PBES2 (AES/3DES/DES) and the legacy PKCS#12
/// PBE schemes with 3DES; RC2/RC4 are rejected honestly.
fn decrypt_pbe(
    algorithm: &x509_cert::spki::AlgorithmIdentifierOwned,
    ciphertext: &[u8],
    password: &str,
) -> PdfResult<Vec<u8>> {
    if algorithm.oid == OID_PBES2 {
        let der = algorithm.to_der().map_err(internal)?;
        let scheme = pkcs5::EncryptionScheme::from_der(&der)
            .map_err(|err| PdfError::InvalidInput(format!("invalid PBES2 parameters: {err}")))?;
        return scheme
            .decrypt(password.as_bytes(), ciphertext)
            .map_err(|err| PdfError::ProcessingFailed(format!("PKCS#12 decryption failed: {err}")));
    }
    let parameters = algorithm
        .parameters
        .as_ref()
        .ok_or_else(|| PdfError::InvalidInput("PKCS#12 encryption algorithm has no parameters".into()))?;
    match algorithm.oid {
        OID_PKCS12_PBE_3DES_3KEY => pkcs12_pbe_3des_decrypt(parameters, ciphertext, password, 24),
        OID_PKCS12_PBE_3DES_2KEY => pkcs12_pbe_3des_decrypt(parameters, ciphertext, password, 16),
        OID_PKCS12_PBE_RC4_128 | OID_PKCS12_PBE_RC4_40 => Err(PdfError::Unsupported(
            "this PKCS#12 file uses RC4 encryption, which is not supported; re-export it with AES or 3DES".into(),
        )),
        OID_PKCS12_PBE_RC2_128 | OID_PKCS12_PBE_RC2_40 => Err(PdfError::Unsupported(
            "this PKCS#12 file uses RC2 encryption, which is not supported; re-export it with AES or 3DES".into(),
        )),
        other => Err(PdfError::Unsupported(format!("unsupported PKCS#12 encryption algorithm {other}"))),
    }
}

/// Verifies the PKCS#12 integrity MAC (RFC 7292 section 4). A mismatch is the
/// authoritative wrong-password signal.
fn verify_pkcs12_mac(auth_safe_content: &Any, mac_data: &pkcs12::mac_data::MacData, password: &str) -> PdfResult<()> {
    let octets = auth_safe_content
        .decode_as::<OctetString>()
        .map_err(|err| PdfError::InvalidInput(format!("invalid PKCS#12 authSafe: {err}")))?;
    let data = octets.as_bytes();

    let algorithm = mac_data.mac.algorithm.oid;
    let digest = mac_data.mac.digest.as_bytes();
    let iterations = mac_data.iterations.max(1);
    let salt = mac_data.mac_salt.as_bytes();

    macro_rules! verify_with {
        ($hash:ty, $key_len:expr) => {{
            let key = pkcs12::kdf::derive_key_utf8::<$hash>(
                password,
                salt,
                pkcs12::kdf::Pkcs12KeyType::Mac,
                iterations,
                $key_len,
            )
            .map_err(|err| PdfError::ProcessingFailed(format!("PKCS#12 MAC key failed: {err}")))?;
            let mut mac = <Hmac<$hash>>::new_from_slice(&key)
                .map_err(|err| PdfError::ProcessingFailed(format!("HMAC setup failed: {err}")))?;
            mac.update(data);
            let computed = mac.finalize().into_bytes();
            computed.as_slice() == digest
        }};
    }

    let ok = match algorithm {
        OID_SHA1 => verify_with!(Sha1, 20),
        OID_SHA256 => verify_with!(Sha256, 32),
        OID_SHA384 => verify_with!(Sha384, 48),
        OID_SHA512 => verify_with!(Sha512, 64),
        // Unknown MAC algorithm: cannot verify here. Decryption of the key
        // bags below still fails for a wrong password.
        _ => return Ok(()),
    };
    if ok {
        Ok(())
    } else {
        Err(PdfError::WrongPassword)
    }
}

/// Unwraps the `[0] EXPLICIT` bagValue wrapper and returns the inner TLV.
fn bag_value_inner(bag_value: &[u8]) -> PdfResult<Vec<u8>> {
    let any = AnyRef::from_der(bag_value)
        .map_err(|err| PdfError::InvalidInput(format!("invalid PKCS#12 bag value: {err}")))?;
    Ok(any.value().to_vec())
}

/// Collects keys and certificates from a SafeContents list of bags.
fn collect_safe_bags(
    bags: &[pkcs12::safe_bag::SafeBag],
    keys: &mut Vec<Vec<u8>>,
    certs: &mut Vec<Vec<u8>>,
) -> PdfResult<()> {
    for bag in bags {
        if bag.bag_id == OID_PKCS12_KEY_BAG {
            keys.push(bag_value_inner(&bag.bag_value)?);
        } else if bag.bag_id == OID_PKCS12_SHROUDED_KEY_BAG {
            let inner = bag_value_inner(&bag.bag_value)?;
            let encrypted = EncryptedPrivateKeyInfoLite::from_der(&inner)
                .map_err(|err| PdfError::InvalidInput(format!("invalid shrouded key bag: {err}")))?;
            // Decryption happens later so a MAC failure is reported first.
            keys.push(encrypted_key_marker(&encrypted)?);
        } else if bag.bag_id == OID_PKCS12_CERT_BAG {
            let inner = bag_value_inner(&bag.bag_value)?;
            let cert_bag = pkcs12::cert_type::CertBag::from_der(&inner)
                .map_err(|err| PdfError::InvalidInput(format!("invalid certificate bag: {err}")))?;
            if cert_bag.cert_id == OID_X509_CERTIFICATE {
                certs.push(cert_bag.cert_value.as_bytes().to_vec());
            }
        }
    }
    Ok(())
}

/// Placeholder that keeps the encrypted key bag DER around; replaced by the
/// decrypted PKCS#8 when the container password is available.
fn encrypted_key_marker(encrypted: &EncryptedPrivateKeyInfoLite) -> PdfResult<Vec<u8>> {
    encrypted.to_der().map_err(internal)
}

/// Real PKCS#12 parsing and decryption. Returns the signer certificate, its
/// PKCS#8 private key and the remaining certificates. A wrong password is an
/// error - there is no unencrypted fallback.
pub fn parse_pkcs12(pfx_der: &[u8], password: &str) -> PdfResult<Pkcs12Identity> {
    let pfx = pkcs12::pfx::Pfx::from_der(pfx_der)
        .map_err(|err| PdfError::InvalidInput(format!("not a PKCS#12 file: {err}")))?;

    // 1. Verify the integrity MAC when present.
    let mac_present = pfx.mac_data.is_some();
    if let Some(mac_data) = &pfx.mac_data {
        verify_pkcs12_mac(&pfx.auth_safe.content, mac_data, password)?;
    }

    // 2. The authSafe is a `data` ContentInfo whose OCTET STRING carries the
    //    DER encoded AuthenticatedSafe (SEQUENCE OF ContentInfo).
    if pfx.auth_safe.content_type != OID_DATA {
        return Err(PdfError::InvalidInput("unexpected PKCS#12 authSafe content type".into()));
    }
    let auth_safe_octets = pfx
        .auth_safe
        .content
        .decode_as::<OctetString>()
        .map_err(|err| PdfError::InvalidInput(format!("invalid PKCS#12 authSafe: {err}")))?;
    let authenticated = Vec::<cms::content_info::ContentInfo>::from_der(auth_safe_octets.as_bytes())
        .map_err(|err| PdfError::InvalidInput(format!("invalid AuthenticatedSafe: {err}")))?;

    let mut keys: Vec<Vec<u8>> = Vec::new();
    let mut certs: Vec<Vec<u8>> = Vec::new();

    for content in &authenticated {
        if content.content_type == OID_DATA {
            let octets = content
                .content
                .decode_as::<OctetString>()
                .map_err(|err| PdfError::InvalidInput(format!("invalid safe contents: {err}")))?;
            let bags = Vec::<pkcs12::safe_bag::SafeBag>::from_der(octets.as_bytes())
                .map_err(|err| PdfError::InvalidInput(format!("invalid safe bag list: {err}")))?;
            collect_safe_bags(&bags, &mut keys, &mut certs)?;
        } else if content.content_type == OID_ENCRYPTED_DATA {
            let encrypted = content
                .content
                .decode_as::<cms::encrypted_data::EncryptedData>()
                .map_err(|err| PdfError::InvalidInput(format!("invalid EncryptedData: {err}")))?;
            let ciphertext = encrypted
                .enc_content_info
                .encrypted_content
                .as_ref()
                .ok_or_else(|| PdfError::InvalidInput("encrypted bag has no payload".into()))?;
            let plain = match decrypt_pbe(&encrypted.enc_content_info.content_enc_alg, ciphertext.as_bytes(), password)
            {
                Ok(plain) => plain,
                Err(PdfError::ProcessingFailed(_)) if !mac_present => {
                    // No MAC to prove it, but a failed decryption without one
                    // almost always means the password was wrong.
                    return Err(PdfError::WrongPassword);
                }
                Err(err) => return Err(err),
            };
            let bags = Vec::<pkcs12::safe_bag::SafeBag>::from_der(&plain).map_err(|_| PdfError::WrongPassword)?;
            collect_safe_bags(&bags, &mut keys, &mut certs)?;
        }
        // EnvelopedData (public-key encrypted bags) is not applicable to PFX
        // files produced by Windows/OpenSSL and is skipped.
    }

    // 3. Decrypt the shrouded key bags that were collected as raw DER.
    let mut decrypted_keys: Vec<Vec<u8>> = Vec::new();
    for key in &keys {
        if let Ok(encrypted) = EncryptedPrivateKeyInfoLite::from_der(key) {
            match decrypt_pbe(&encrypted.algorithm, encrypted.encrypted_data.as_bytes(), password) {
                Ok(plain) => decrypted_keys.push(normalize_key_der(&plain)),
                Err(PdfError::ProcessingFailed(_)) if !mac_present => return Err(PdfError::WrongPassword),
                Err(err) => return Err(err),
            }
        } else {
            decrypted_keys.push(normalize_key_der(key));
        }
    }
    if decrypted_keys.is_empty() {
        return Err(PdfError::InvalidInput("the PKCS#12 file contains no private key".into()));
    }
    if certs.is_empty() {
        return Err(PdfError::InvalidInput("the PKCS#12 file contains no certificate".into()));
    }

    // 4. Pair the first key that matches a certificate. Windows/OpenSSL
    //    containers normally hold exactly one identity; additional
    //    certificates become the chain.
    let mut signer_cert: Option<Vec<u8>> = None;
    let mut signer_key: Option<Vec<u8>> = None;
    'outer: for key in &decrypted_keys {
        if let Ok(material) = parse_signing_key(key) {
            for cert_der in &certs {
                if let Ok(cert) = Certificate::from_der(cert_der) {
                    if key_matches_certificate(&cert, &material) {
                        signer_cert = Some(cert_der.clone());
                        signer_key = Some(key.clone());
                        break 'outer;
                    }
                }
            }
        }
    }
    let cert_der = signer_cert.unwrap_or_else(|| certs[0].clone());
    let key_pkcs8_der = signer_key.unwrap_or_else(|| decrypted_keys[0].clone());
    let chain_der = certs.iter().filter(|candidate| **candidate != cert_der).cloned().collect();

    Ok(Pkcs12Identity { cert_der, key_pkcs8_der, chain_der })
}

// ---------------------------------------------------------------------------
// PDF signing
// ---------------------------------------------------------------------------

/// Size of the `/Contents` placeholder in DER bytes (16384 hex characters).
pub(super) const CONTENTS_DER_CAPACITY: usize = 8192;
