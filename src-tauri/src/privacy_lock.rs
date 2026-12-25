//! Offline App & Vault Privacy Lock (PIN hash + cooldown + Android biometric).
//!
//! Only a salted iterative SHA-256 hash (`v1:<b64_salt>:<b64_hash>`) is stored,
//! sealed through [`crate::secret`] (`privacy-lock.secret`), while the non-secret
//! preferences live in `privacy-lock.json` under the app config directory.
//! Comparison is constant-time and repeated wrong attempts trigger a cooldown.

use pdfcore::error::PdfError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;

const CONFIG_FILE: &str = "privacy-lock.json";
const SECRET_FILE: &str = "privacy-lock.secret";
const HASH_PREFIX: &str = "v1:";
const PIN_ITERATIONS: u32 = 100_000;
const MAX_FAILED_ATTEMPTS: u32 = 5;
const COOLDOWN_MS: u64 = 15_000;
const MIN_PIN_LEN: usize = 4;
const MAX_PIN_LEN: usize = 32;
const MAX_AUTO_LOCK_MINUTES: u32 = 240;

static LOCK_STATE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PrivacyLockStatus {
    pub enabled: bool,
    pub vault_only: bool,
    pub auto_lock_minutes: u32,
    pub block_screenshots: bool,
    pub biometric_enabled: bool,
    pub biometric_available: bool,
    pub failed_attempts: u32,
    pub locked_until_epoch_ms: u64,
    pub storage_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PrivacyLockConfigInput {
    pub enabled: bool,
    pub pin: Option<String>,
    pub current_pin: Option<String>,
    pub vault_only: bool,
    pub auto_lock_minutes: u32,
    pub block_screenshots: bool,
    pub biometric_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct VerifyPinResult {
    pub unlocked: bool,
    pub failed_attempts: u32,
    pub locked_until_epoch_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct StoredConfig {
    enabled: bool,
    vault_only: bool,
    auto_lock_minutes: u32,
    block_screenshots: bool,
    biometric_enabled: bool,
    failed_attempts: u32,
    locked_until_epoch_ms: u64,
}

fn config_path(dir: &Path) -> PathBuf {
    dir.join(CONFIG_FILE)
}

fn secret_path(dir: &Path) -> PathBuf {
    dir.join(SECRET_FILE)
}

fn now_epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn validate_pin(raw: &str) -> Result<String, PdfError> {
    let pin = raw.trim();
    let len = pin.chars().count();
    if !(MIN_PIN_LEN..=MAX_PIN_LEN).contains(&len) {
        return Err(PdfError::InvalidInput(format!("PIN must be between {MIN_PIN_LEN} and {MAX_PIN_LEN} characters.")));
    }
    if pin.chars().any(|ch| ch.is_control()) {
        return Err(PdfError::InvalidInput("PIN must not contain control characters.".to_string()));
    }
    Ok(pin.to_string())
}

fn generate_salt() -> [u8; 32] {
    let mut salt = [0u8; 32];
    salt[..16].copy_from_slice(&uuid::Uuid::new_v4().into_bytes());
    salt[16..].copy_from_slice(&uuid::Uuid::new_v4().into_bytes());
    salt
}

fn derive_pin_hash(pin: &str, salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(pin.as_bytes());
    hasher.update(0u32.to_le_bytes());
    let mut state: [u8; 32] = hasher.finalize().into();
    for round in 1..PIN_ITERATIONS {
        let mut next = Sha256::new();
        next.update(state);
        next.update(salt);
        next.update(round.to_le_bytes());
        state = next.finalize().into();
    }
    state
}

fn encode_pin_record(pin: &str, salt: &[u8]) -> String {
    let hash = derive_pin_hash(pin, salt);
    format!("{HASH_PREFIX}{}:{}", crate::secret::base64_encode(salt), crate::secret::base64_encode(&hash))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn verify_pin_record(record: &str, pin: &str) -> bool {
    let Some(rest) = record.trim().strip_prefix(HASH_PREFIX) else {
        return false;
    };
    let Some((salt_b64, hash_b64)) = rest.split_once(':') else {
        return false;
    };
    let (Some(salt), Some(expected)) = (crate::secret::base64_decode(salt_b64), crate::secret::base64_decode(hash_b64))
    else {
        return false;
    };
    if salt.is_empty() || expected.len() != 32 {
        return false;
    }
    let actual = derive_pin_hash(pin, &salt);
    constant_time_eq(&expected, &actual)
}

fn load_config(dir: &Path) -> StoredConfig {
    let path = config_path(dir);
    std::fs::read_to_string(path).ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
}

fn save_config(dir: &Path, cfg: &StoredConfig) -> Result<(), PdfError> {
    std::fs::create_dir_all(dir).map_err(PdfError::from_io)?;
    let json = serde_json::to_vec_pretty(cfg).map_err(|error| PdfError::Internal(error.to_string()))?;
    crate::commands::write_atomic(&config_path(dir), &json)
}

fn status_from(dir: &Path, cfg: &StoredConfig) -> PrivacyLockStatus {
    let bio = crate::android_privacy::biometric_status();
    let has_secret = secret_path(dir).exists();
    PrivacyLockStatus {
        enabled: cfg.enabled && has_secret,
        vault_only: cfg.vault_only,
        auto_lock_minutes: cfg.auto_lock_minutes,
        block_screenshots: cfg.block_screenshots,
        biometric_enabled: cfg.biometric_enabled,
        biometric_available: bio.available && bio.enrolled,
        failed_attempts: cfg.failed_attempts,
        locked_until_epoch_ms: cfg.locked_until_epoch_ms,
        storage_kind: crate::secret::storage_kind(&secret_path(dir)).to_string(),
    }
}

fn verify_existing_pin(dir: &Path, candidate: Option<&str>) -> Result<(), PdfError> {
    let record = crate::secret::load_api_key(&secret_path(dir))?;
    if record.is_empty() {
        return Ok(());
    }
    let pin = candidate.ok_or(PdfError::PasswordRequired)?;
    if !verify_pin_record(&record, pin.trim()) {
        return Err(PdfError::WrongPassword);
    }
    Ok(())
}

fn config_dir(app: &tauri::AppHandle) -> Result<PathBuf, PdfError> {
    app.path().app_config_dir().map_err(|error| PdfError::Internal(error.to_string()))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn privacy_lock_status(app: tauri::AppHandle) -> Result<PrivacyLockStatus, PdfError> {
    let dir = config_dir(&app)?;
    let cfg = {
        let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        load_config(&dir)
    };
    let status = status_from(&dir, &cfg);
    let _ = crate::android_privacy::set_screen_secure(status.enabled && status.block_screenshots);
    Ok(status)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn privacy_lock_configure(
    app: tauri::AppHandle,
    input: PrivacyLockConfigInput,
) -> Result<PrivacyLockStatus, PdfError> {
    let dir = config_dir(&app)?;
    let cfg = {
        let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = load_config(&dir);
        let secret = secret_path(&dir);
        let was_active = prev.enabled && secret.exists();
        if !input.enabled {
            if was_active {
                verify_existing_pin(&dir, input.current_pin.as_deref())?;
            }
            let _ = crate::secret::delete_api_key(&secret);
            let next = StoredConfig::default();
            save_config(&dir, &next)?;
            next
        } else {
            let new_pin = input.pin.as_deref().map(str::trim).filter(|s| !s.is_empty());
            if was_active && new_pin.is_some() {
                verify_existing_pin(&dir, input.current_pin.as_deref())?;
            }
            if let Some(pin) = new_pin {
                let valid = validate_pin(pin)?;
                let record = encode_pin_record(&valid, &generate_salt());
                crate::secret::save_api_key(&secret, &record)?;
            } else if !secret.exists() {
                return Err(PdfError::InvalidInput("A PIN is required to enable Privacy Lock.".to_string()));
            }
            let next = StoredConfig {
                enabled: true,
                vault_only: input.vault_only,
                auto_lock_minutes: input.auto_lock_minutes.min(MAX_AUTO_LOCK_MINUTES),
                block_screenshots: input.block_screenshots,
                biometric_enabled: input.biometric_enabled,
                failed_attempts: 0,
                locked_until_epoch_ms: 0,
            };
            save_config(&dir, &next)?;
            next
        }
    };
    let status = status_from(&dir, &cfg);
    let _ = crate::android_privacy::set_screen_secure(status.enabled && status.block_screenshots);
    Ok(status)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn privacy_lock_verify_pin(app: tauri::AppHandle, pin: String) -> Result<VerifyPinResult, PdfError> {
    let dir = config_dir(&app)?;
    let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut cfg = load_config(&dir);
    let now = now_epoch_ms();
    if cfg.locked_until_epoch_ms > now {
        return Ok(VerifyPinResult {
            unlocked: false,
            failed_attempts: cfg.failed_attempts,
            locked_until_epoch_ms: cfg.locked_until_epoch_ms,
        });
    }
    let record = crate::secret::load_api_key(&secret_path(&dir))?;
    if !cfg.enabled || record.is_empty() {
        return Ok(VerifyPinResult { unlocked: true, failed_attempts: 0, locked_until_epoch_ms: 0 });
    }
    if verify_pin_record(&record, pin.trim()) {
        cfg.failed_attempts = 0;
        cfg.locked_until_epoch_ms = 0;
        save_config(&dir, &cfg)?;
        return Ok(VerifyPinResult { unlocked: true, failed_attempts: 0, locked_until_epoch_ms: 0 });
    }
    cfg.failed_attempts = cfg.failed_attempts.saturating_add(1);
    if cfg.failed_attempts >= MAX_FAILED_ATTEMPTS {
        cfg.locked_until_epoch_ms = now.saturating_add(COOLDOWN_MS);
    }
    save_config(&dir, &cfg)?;
    Ok(VerifyPinResult {
        unlocked: false,
        failed_attempts: cfg.failed_attempts,
        locked_until_epoch_ms: cfg.locked_until_epoch_ms,
    })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn privacy_lock_clear(
    app: tauri::AppHandle,
    current_pin: Option<String>,
) -> Result<PrivacyLockStatus, PdfError> {
    let dir = config_dir(&app)?;
    let cfg = {
        let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let prev = load_config(&dir);
        if prev.enabled && secret_path(&dir).exists() {
            verify_existing_pin(&dir, current_pin.as_deref())?;
        }
        let _ = crate::secret::delete_api_key(&secret_path(&dir));
        let next = StoredConfig::default();
        save_config(&dir, &next)?;
        next
    };
    let _ = crate::android_privacy::set_screen_secure(false);
    Ok(status_from(&dir, &cfg))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn privacy_lock_biometric_unlock(
    app: tauri::AppHandle,
    title: String,
    subtitle: String,
) -> Result<bool, PdfError> {
    let dir = config_dir(&app)?;
    let enabled = {
        let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let cfg = load_config(&dir);
        cfg.enabled && cfg.biometric_enabled && secret_path(&dir).exists()
    };
    if !enabled {
        return Ok(false);
    }
    let ok = crate::android_privacy::authenticate_biometric(&title, &subtitle).map_err(PdfError::Internal)?;
    if ok {
        let _guard = LOCK_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut cfg = load_config(&dir);
        cfg.failed_attempts = 0;
        cfg.locked_until_epoch_ms = 0;
        save_config(&dir, &cfg)?;
    }
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_hash_verifies_valid_pin_and_rejects_wrong_pin_or_salt() {
        let salt_a = [7u8; 32];
        let salt_b = [9u8; 32];
        let record_a = encode_pin_record("4826", &salt_a);
        let record_b = encode_pin_record("4826", &salt_b);
        assert!(record_a.starts_with(HASH_PREFIX));
        assert_ne!(record_a, record_b);
        assert!(verify_pin_record(&record_a, "4826"));
        assert!(!verify_pin_record(&record_a, "4827"));
        assert!(!verify_pin_record(&record_b, "9999"));
        assert!(!verify_pin_record("plain:4826", "4826"));
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }

    #[test]
    fn pin_validation_enforces_length_bounds() {
        assert!(validate_pin("123").is_err());
        assert!(validate_pin("   ").is_err());
        assert!(validate_pin(&"1".repeat(33)).is_err());
        assert!(validate_pin("12\n34").is_err());
        assert_eq!(validate_pin(" 1234 ").ok().as_deref(), Some("1234"));
        assert!(validate_pin(&"9".repeat(32)).is_ok());
    }

    #[test]
    fn lock_config_roundtrips_without_leaking_pin_secret() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = StoredConfig {
            enabled: true,
            vault_only: true,
            auto_lock_minutes: 5,
            block_screenshots: true,
            biometric_enabled: true,
            failed_attempts: 2,
            locked_until_epoch_ms: 123_456,
        };
        save_config(dir.path(), &cfg).expect("save");
        let raw = std::fs::read_to_string(config_path(dir.path())).expect("read");
        assert!(!raw.contains("9876"));
        assert!(!raw.contains(HASH_PREFIX));
        assert_eq!(load_config(dir.path()), cfg);
    }
}
