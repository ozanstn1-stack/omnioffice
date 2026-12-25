//! Android native print bridge (`PrintManager` / `PrintDocumentAdapter`).
//!
//! Validates that the requested file lives inside app-private storage (reusing
//! [`crate::android_share::validate_share_path`]) and is a `.pdf` before
//! handing it to `PrintDocumentPlugin.kt`. Desktop builds return
//! `PdfError::Unsupported` and continue using `window.print()`.

#[cfg(any(target_os = "android", test))]
use std::path::{Path, PathBuf};

/// Validates that `candidate` is a regular `.pdf` file under one of `roots`.
#[cfg(any(target_os = "android", test))]
pub fn validate_print_pdf(roots: &[PathBuf], candidate: &Path) -> Result<PathBuf, String> {
    let resolved = crate::android_share::validate_share_path(roots, candidate)?;
    let is_pdf = resolved.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return Err("Only PDF documents can be sent to the Android print service.".to_string());
    }
    Ok(resolved)
}

/// Chooses the Android print job name, falling back to the file stem or `"OmniOffice"`.
#[cfg(any(target_os = "android", test))]
pub fn print_job_name(given: Option<&str>, path: &Path) -> String {
    if let Some(name) = given.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    path.file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "OmniOffice".to_string())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn print_pdf_file(
    app: tauri::AppHandle,
    path: String,
    job_name: Option<String>,
) -> Result<(), pdfcore::error::PdfError> {
    print_file(app, path, job_name).await.map_err(pdfcore::error::PdfError::Internal)
}

#[cfg(target_os = "android")]
async fn print_file(app: tauri::AppHandle, path: String, job_name: Option<String>) -> Result<(), String> {
    use tauri::Manager;
    let mut roots = Vec::new();
    if let Ok(cache) = app.path().app_cache_dir() {
        roots.push(cache);
    }
    if let Ok(data) = app.path().app_data_dir() {
        roots.push(data);
    }
    let resolved = validate_print_pdf(&roots, &crate::android_share::share_input_path(&path))?;
    let name = print_job_name(job_name.as_deref(), &resolved);
    call_print(&resolved.to_string_lossy(), &name)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn print_pdf_file(path: String, job_name: Option<String>) -> Result<(), pdfcore::error::PdfError> {
    let _ = (path, job_name);
    Err(pdfcore::error::PdfError::Unsupported("Native printing is only available on Android.".to_string()))
}

#[cfg(target_os = "android")]
const PLUGIN_NAME: &str = "omnioffice-print";
#[cfg(target_os = "android")]
const KOTLIN_PACKAGE: &str = "io.github.ozanstn1.pdfswissarmyknife";
#[cfg(target_os = "android")]
const KOTLIN_CLASS: &str = "PrintDocumentPlugin";

#[cfg(target_os = "android")]
static HANDLE: std::sync::OnceLock<tauri::plugin::PluginHandle<tauri::Wry>> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn init() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry>::new(PLUGIN_NAME)
        .setup(|_app, api| {
            match api.register_android_plugin(KOTLIN_PACKAGE, KOTLIN_CLASS) {
                Ok(handle) => {
                    let _ = HANDLE.set(handle);
                }
                Err(error) => eprintln!("could not register the Android print plugin: {error}"),
            }
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PrintPayload<'a> {
    path: &'a str,
    job_name: &'a str,
}

#[cfg(target_os = "android")]
fn call_print(path: &str, job_name: &str) -> Result<(), String> {
    let handle = HANDLE.get().ok_or_else(|| "The Android print bridge is not ready.".to_string())?;
    handle
        .run_mobile_plugin::<()>("printPdf", PrintPayload { path, job_name })
        .map_err(|error| format!("The Android print dialog could not be opened: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_print_pdf_rejects_non_pdf_and_outside_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = dir.path().join("cache");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&cache).expect("cache");
        std::fs::create_dir_all(&outside).expect("outside");

        let ok_pdf = cache.join("report.PDF");
        let txt_file = cache.join("notes.txt");
        let outside_pdf = outside.join("secret.pdf");
        std::fs::write(&ok_pdf, b"%PDF-1.7").expect("write pdf");
        std::fs::write(&txt_file, b"hi").expect("write txt");
        std::fs::write(&outside_pdf, b"%PDF-1.7").expect("write outside");

        assert!(validate_print_pdf(std::slice::from_ref(&cache), &ok_pdf).is_ok());
        assert!(validate_print_pdf(std::slice::from_ref(&cache), &txt_file).is_err());
        assert!(validate_print_pdf(std::slice::from_ref(&cache), &outside_pdf).is_err());
    }

    #[test]
    fn print_job_name_falls_back_to_file_stem() {
        assert_eq!(print_job_name(Some("  Invoice #42  "), Path::new("/cache/a.pdf")), "Invoice #42");
        assert_eq!(print_job_name(Some("   "), Path::new("/cache/contract.pdf")), "contract");
        assert_eq!(print_job_name(None, Path::new("/")), "OmniOffice");
    }
}
