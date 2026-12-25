//! Android bridge for Privacy Lock (`FLAG_SECURE` and system biometric prompt).
//!
//! Calls `PrivacyLockPlugin.kt` through `register_android_plugin` using only
//! Android platform APIs (`android.view.WindowManager`,
//! `android.hardware.biometrics.BiometricPrompt`, `BiometricManager`) — zero
//! extra Gradle dependencies. Desktop builds compile cleanly with no-op stubs.

#[cfg(target_os = "android")]
use serde::{Deserialize, Serialize};
#[cfg(target_os = "android")]
use std::sync::OnceLock;
#[cfg(target_os = "android")]
use tauri::plugin::{PluginHandle, TauriPlugin};
#[cfg(target_os = "android")]
use tauri::Wry;

#[derive(Debug, Clone, Copy, Default)]
pub struct BiometricAvailability {
    pub available: bool,
    pub enrolled: bool,
}

#[cfg(target_os = "android")]
const PLUGIN_NAME: &str = "omnioffice-privacy";
#[cfg(target_os = "android")]
const KOTLIN_PACKAGE: &str = "io.github.ozanstn1.pdfswissarmyknife";
#[cfg(target_os = "android")]
const KOTLIN_CLASS: &str = "PrivacyLockPlugin";

#[cfg(target_os = "android")]
static HANDLE: OnceLock<PluginHandle<Wry>> = OnceLock::new();

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct SecurePayload {
    enabled: bool,
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct AuthPayload<'a> {
    title: &'a str,
    subtitle: &'a str,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct BiometricStatusResponse {
    #[serde(default)]
    available: bool,
    #[serde(default)]
    enrolled: bool,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct AuthResponse {
    #[serde(default)]
    authenticated: bool,
}

/// Registers `PrivacyLockPlugin` on Android. Failures are logged and swallowed
/// so the PIN lock remains usable even if the native bridge cannot start.
#[cfg(target_os = "android")]
pub fn init() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry>::new(PLUGIN_NAME)
        .setup(|_app, api| {
            match api.register_android_plugin(KOTLIN_PACKAGE, KOTLIN_CLASS) {
                Ok(handle) => {
                    let _ = HANDLE.set(handle);
                }
                Err(error) => eprintln!("could not register the Android privacy plugin: {error}"),
            }
            Ok(())
        })
        .build()
}

/// Enables or disables `WindowManager.LayoutParams.FLAG_SECURE` on the main Activity.
#[cfg(target_os = "android")]
pub fn set_screen_secure(enabled: bool) -> Result<(), String> {
    let Some(handle) = HANDLE.get() else {
        return Ok(());
    };
    handle
        .run_mobile_plugin::<()>("setScreenSecure", SecurePayload { enabled })
        .map_err(|error| format!("Could not update screen security flag: {error}"))
}

#[cfg(not(target_os = "android"))]
pub fn set_screen_secure(_enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct Empty {}

/// Queries whether the Android device supports and has enrolled biometric/device unlock.
#[cfg(target_os = "android")]
pub fn biometric_status() -> BiometricAvailability {
    let Some(handle) = HANDLE.get() else {
        return BiometricAvailability::default();
    };
    match handle.run_mobile_plugin::<BiometricStatusResponse>("biometricStatus", Empty {}) {
        Ok(res) => BiometricAvailability { available: res.available, enrolled: res.enrolled },
        Err(_) => BiometricAvailability::default(),
    }
}

#[cfg(not(target_os = "android"))]
pub fn biometric_status() -> BiometricAvailability {
    BiometricAvailability::default()
}

/// Shows the Android system `BiometricPrompt` and returns `true` when unlocked.
#[cfg(target_os = "android")]
pub fn authenticate_biometric(title: &str, subtitle: &str) -> Result<bool, String> {
    let handle = HANDLE.get().ok_or_else(|| "The Android biometric bridge is not ready.".to_string())?;
    handle
        .run_mobile_plugin::<AuthResponse>("authenticate", AuthPayload { title, subtitle })
        .map(|res| res.authenticated)
        .map_err(|error| format!("Biometric authentication failed: {error}"))
}

#[cfg(not(target_os = "android"))]
pub fn authenticate_biometric(_title: &str, _subtitle: &str) -> Result<bool, String> {
    Err("Biometric unlock is only available on Android.".to_string())
}
