//! Settings, OS integration, AI library, and operation history commands.

use super::*;

// ---------------------------------------------------------------------------
// Settings / recent files (paths + timestamps only, never content)
// ---------------------------------------------------------------------------

pub(crate) fn config_dir(app: &AppHandle) -> Result<PathBuf, PdfError> {
    let dir = app.path().app_config_dir().map_err(|e| PdfError::Internal(format!("config dir unavailable: {e}")))?;
    std::fs::create_dir_all(&dir).map_err(PdfError::from_io)?;
    Ok(dir)
}

/// Reads a text file, tolerating a UTF-8 byte order mark (hand-edited files).
pub(crate) fn read_config_text(path: &Path) -> Result<String, PdfError> {
    let bytes = std::fs::read(path).map_err(PdfError::from_io)?;
    let text = String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes)).to_string();
    Ok(text)
}

/// Shared crash-safe write for the small JSON stores (settings, recents, AI
/// settings/library/logs, secrets): temp sibling + fsync + atomic rename.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), PdfError> {
    officecore::io::write_atomic(path, bytes)
        .map_err(|error| PdfError::Internal(format!("could not write {}: {error}", path.display())))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn load_settings(app: AppHandle) -> Result<serde_json::Value, PdfError> {
    let path = config_dir(&app)?.join("settings.json");
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let text = read_config_text(&path)?;
    serde_json::from_str(&text).map_err(|e| PdfError::Internal(format!("settings parse error: {e}")))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn save_settings(app: AppHandle, settings: serde_json::Value) -> Result<(), PdfError> {
    let path = config_dir(&app)?.join("settings.json");
    let text = serde_json::to_string_pretty(&settings)
        .map_err(|e| PdfError::Internal(format!("settings serialize error: {e}")))?;
    write_atomic(&path, text.as_bytes())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn output_exists(path: String) -> bool {
    crate::paths::lexical(&path, crate::files::FileAccess::Read)
        .map(|validated| validated.as_path().exists())
        .unwrap_or(false)
}

/// Creates a directory (including its parents). The Android shell uses this to
/// stage documents picked through the system file picker inside the app cache.
///
/// The directory intentionally does not exist yet, so this validates the path's
/// shape only (absolute, no `..`, no reserved names) instead of requiring it.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ensure_dir(path: String) -> Result<(), PdfError> {
    let path = crate::paths::lexical(&path, crate::files::FileAccess::ReadWrite)?;
    std::fs::create_dir_all(path.as_path()).map_err(PdfError::from_io)
}

/// Suggests a default output path next to the input.
/// A suggested save target: the write token and the path the UI displays.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSuggestion {
    pub token: String,
    pub path: String,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn suggest_output(input: String, suffix: String, directory: Option<String>) -> OutputSuggestion {
    let Ok(input) = crate::paths::input_file(&input) else {
        return OutputSuggestion { token: String::new(), path: String::new() };
    };
    let suggested = pdfcore::docutil::default_output_for(input.as_path(), &suffix);
    // A configured output folder is validated like any other directory; the
    // token is issued here, never by the webview.
    let target = match directory {
        Some(directory) => match crate::paths::directory(&directory, crate::files::FileAccess::ReadWrite) {
            Ok(base) => base.as_path().join(suggested.file_name().unwrap_or_default()),
            Err(_) => suggested,
        },
        None => suggested,
    };
    let token = crate::files::issue(&target, crate::files::FileAccess::ReadWrite).token;
    OutputSuggestion { token, path: target.display().to_string() }
}

/// File sizes for the selected files (used by the file list UI). Missing or
/// invalid paths are reported as `None` instead of failing the whole call.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn file_sizes(paths: Vec<String>) -> Vec<Option<u64>> {
    paths
        .iter()
        .map(|p| {
            crate::paths::input_file(p)
                .ok()
                .and_then(|validated| std::fs::metadata(validated.as_path()).ok())
                .map(|m| m.len())
        })
        .collect()
}

/// A file fingerprint used to detect that a document changed on disk since it
/// was opened (another program, another tab, or a cloud client). `sha256` is
/// lowercase hex; `size` and `modified_ms` let the caller short-circuit the
/// hash when only the timestamp moved.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFingerprint {
    pub exists: bool,
    pub size: u64,
    pub modified_ms: i64,
    pub sha256: String,
}

/// Fingerprints a local file for the file-conflict check. A missing file is
/// reported as `exists: false` rather than an error, so the caller can tell
/// "deleted outside the app" apart from "check failed".
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn file_fingerprint(path: String) -> Result<FileFingerprint, PdfError> {
    let validated = crate::paths::lexical(&path, crate::files::FileAccess::Read)?;
    let target = validated.as_path();
    match std::fs::metadata(target) {
        Err(_) => Ok(FileFingerprint { exists: false, size: 0, modified_ms: 0, sha256: String::new() }),
        Ok(metadata) => {
            if !metadata.is_file() {
                return Ok(FileFingerprint { exists: false, size: 0, modified_ms: 0, sha256: String::new() });
            }
            let bytes = std::fs::read(target).map_err(PdfError::from_io)?;
            let digest = <sha2::Sha256 as sha2::Digest>::digest(&bytes);
            let sha256 = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as i64)
                .unwrap_or(0);
            Ok(FileFingerprint { exists: true, size: metadata.len(), modified_ms, sha256 })
        }
    }
}

// ---------------------------------------------------------------------------
// OS integration (open / reveal)
// ---------------------------------------------------------------------------

/// Extensions the OS open/reveal commands accept: only formats the app itself
/// handles as documents. A compromised renderer therefore cannot use these
/// commands to launch an executable or script through the default handler.
/// `opener` permissions are not granted to the webview at all; it reaches the
/// OS only through the two validated commands below.
const OPENABLE_EXTENSIONS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif", "txt", "md", "csv", "json", "docx", "odt", "rtf",
    "xlsx", "ods", "tsv", "pptx", "odp", "oswk", "osed", "ospr", "osdt",
];

fn openable_document_path(raw: &str) -> Result<PathBuf, PdfError> {
    let path = crate::paths::input_file(raw)?;
    let extension = path
        .as_path()
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if !OPENABLE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(PdfError::InvalidInput(format!("refusing to hand this file type to the operating system: {raw}")));
    }
    Ok(path.into_path_buf())
}

/// Opens a document the app produced with the OS default handler.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn open_document_file(path: String) -> Result<(), PdfError> {
    let path = openable_document_path(&path)?;
    tauri_plugin_opener::open_path(path, None::<&str>)
        .map_err(|error| PdfError::Internal(format!("could not open the file: {error}")))
}

/// Reveals a document in the system file manager.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn reveal_document_file(path: String) -> Result<(), PdfError> {
    let path = openable_document_path(&path)?;
    tauri_plugin_opener::reveal_item_in_dir(path)
        .map_err(|error| PdfError::Internal(format!("could not reveal the file: {error}")))
}

/// Development/screenshot helper: lets an automated run start on a specific
/// screen with pre-selected files, e.g.
///   set PDFSAK_START_SCREEN=compress && set PDFSAK_DEV_FILES=C:\in.pdf
/// Returns empty values in normal use.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn dev_launch_context() -> serde_json::Value {
    serde_json::json!({
        "startScreen": std::env::var("PDFSAK_START_SCREEN").ok(),
        "newTab": std::env::var("PDFSAK_DEV_NEW").ok(),
        "autoRun": std::env::var("PDFSAK_DEV_RUN").is_ok(),
        "tab": std::env::var("PDFSAK_DEV_TAB").ok(),
        "files": std::env::var("PDFSAK_DEV_FILES").ok().map(|value| {
            value
                .split(';')
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect::<Vec<String>>()
        }),
    })
}

/// Frontend error sink (production-safe diagnostic log). Only error text and
/// stack traces are recorded - never document content or passwords.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn log_frontend(app: AppHandle, level: String, message: String) {
    let Ok(dir) = app.path().app_log_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("frontend.log");
    let timestamp =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = format!("[{timestamp}] [{level}] {message}\n");
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()));
}

// ---------------------------------------------------------------------------
// AI library and operation log (persistent stores)
// ---------------------------------------------------------------------------

use crate::library::{self, AiLibraryEntry, OperationEntry};

fn ai_library_index(app: &AppHandle) -> Result<PathBuf, PdfError> {
    Ok(config_dir(app)?.join("ai-library.json"))
}

fn operations_log(app: &AppHandle) -> Result<PathBuf, PdfError> {
    Ok(config_dir(app)?.join("operations.json"))
}

/// Default AI library folder: `Documents/OmniOffice AI` on desktop. A library
/// created under the old product name (`Documents/PDF Swiss Army Knife AI`) is
/// reused until the new folder exists, so the rename does not orphan entries.
/// Android keeps the files inside the app data directory instead: the
/// Documents resolver there points at app-private external storage, and the
/// SAF publishing flow copies results out to a location the user picks.
fn default_library_dir(app: &AppHandle) -> PathBuf {
    #[cfg(target_os = "android")]
    if let Ok(dir) = app.path().app_data_dir() {
        return dir.join("ai-library");
    }
    if let Ok(documents) = app.path().document_dir() {
        let current = documents.join("OmniOffice AI");
        if !current.exists() {
            let legacy = documents.join("PDF Swiss Army Knife AI");
            if legacy.is_dir() {
                return legacy;
            }
        }
        return current;
    }
    std::env::temp_dir().join("pdfsak-ai-library")
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAiEntryRequest {
    pub kind: String,
    pub source_path: String,
    pub source_name: String,
    pub model: String,
    pub pages: u32,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub characters: u64,
    #[serde(default)]
    pub options: String,
    pub text: String,
    #[serde(default)]
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
    /// Overrides the default library folder for this save.
    #[serde(default)]
    pub directory: Option<String>,
}

/// Stores an AI result as Markdown plus an index entry (auto-save and the
/// explicit "save to library" action both use this).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_save(app: AppHandle, request: SaveAiEntryRequest) -> Result<AiLibraryEntry, PdfError> {
    let index = ai_library_index(&app)?;
    // The library folder may be created below, so validate its shape only.
    let dir = match request.directory.as_deref() {
        Some(raw) if !raw.is_empty() => {
            crate::paths::lexical(raw, crate::files::FileAccess::ReadWrite)?.into_path_buf()
        }
        _ => default_library_dir(&app),
    };
    library::save_ai_entry(
        &index,
        &dir,
        &request.kind,
        &request.source_path,
        &request.source_name,
        &request.model,
        request.pages,
        request.characters,
        &request.options,
        &request.text,
        request.elapsed_ms,
    )
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_list(app: AppHandle) -> Result<Vec<AiLibraryEntry>, PdfError> {
    Ok(library::list_ai_entries(&ai_library_index(&app)?))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_text(app: AppHandle, id: String) -> Result<String, PdfError> {
    library::read_ai_entry_text(&ai_library_index(&app)?, &id)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_delete(
    app: AppHandle,
    id: String,
    delete_file: Option<bool>,
) -> Result<Vec<AiLibraryEntry>, PdfError> {
    let index = ai_library_index(&app)?;
    library::delete_ai_entry(&index, &id, delete_file.unwrap_or(true))?;
    Ok(library::list_ai_entries(&index))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_clear(app: AppHandle, delete_files: Option<bool>) -> Result<(), PdfError> {
    library::clear_ai_entries(&ai_library_index(&app)?, delete_files.unwrap_or(true))
}

/// Copies a stored result to a user-chosen path (Save as...).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_export(app: AppHandle, id: String, target: String) -> Result<String, PdfError> {
    let text = library::read_ai_entry_text(&ai_library_index(&app)?, &id)?;
    let target = crate::paths::output_file(&target)?;
    let path = pdfcore::docutil::resolve_output_path(target.as_path(), pdfcore::docutil::OverwritePolicy::UniqueName)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(PdfError::from_io)?;
        }
    }
    std::fs::write(&path, text).map_err(PdfError::from_io)?;
    Ok(path.display().to_string())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn ai_library_default_dir(app: AppHandle) -> String {
    default_library_dir(&app).display().to_string()
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationLogRequest {
    pub operation: String,
    pub input_path: String,
    #[serde(default)]
    pub output_path: String,
    #[serde(default)]
    pub page_count: Option<u32>,
    #[serde(default)]
    pub input_bytes: Option<u64>,
    #[serde(default)]
    pub output_bytes: Option<u64>,
    #[serde(default = "default_true")]
    pub ok: bool,
    #[serde(default)]
    pub detail: Option<String>,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn log_operation(app: AppHandle, entry: OperationLogRequest) -> Result<(), PdfError> {
    library::append_operation(
        &operations_log(&app)?,
        OperationEntry {
            id: String::new(),
            created_at: 0,
            operation: entry.operation,
            input_path: entry.input_path,
            output_path: entry.output_path,
            page_count: entry.page_count,
            input_bytes: entry.input_bytes,
            output_bytes: entry.output_bytes,
            ok: entry.ok,
            detail: entry.detail,
        },
    )
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn load_operations(app: AppHandle) -> Vec<OperationEntry> {
    operations_log(&app).map(|path| library::list_operations(&path)).unwrap_or_default()
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn clear_operations(app: AppHandle) -> Result<(), PdfError> {
    library::clear_operations(&operations_log(&app)?)
}
