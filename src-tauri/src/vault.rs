//! Local document vault: an opt-in, fully local index of user-chosen folders
//! with full-text search and preview locations.
//!
//! Design rules:
//! * Only folders the user saved in `vault-config.json` are ever walked.
//!   A folder that is not part of the saved configuration is never scanned.
//! * Nothing leaves the machine: no network access, no telemetry, and file
//!   contents never appear in warnings, errors or logs.
//! * `vault/index.json` is written through `officecore::io::write_atomic`
//!   (temp sibling + rename), so a crash mid-write keeps the previous index.
//!   A damaged index is reported as a warning and reset to empty instead of
//!   aborting the app.
//! * Extracted text is cached under `vault/docs/<id>.txt` for previews; the
//!   index itself holds bounded excerpts plus per-location excerpts.
//!
//! `TextLocation.label` semantics:
//! * writer formats (docx/docm/dotx/odt/rtf/txt/md/html): `paragraph N`,
//!   `table N`, `figure N`, `block N` (1-based ordinals in the body);
//! * spreadsheets (xlsx/xlsm/xls/ods/csv/tsv): `Sheet1!A1:B7`, the first and
//!   last non-empty cell of the sheet;
//! * presentations (pptx/pptm/odp): `slide N` (1-based);
//! * PDFs: `page N` (1-based);
//! * the whole-document excerpt is always searchable as label `document`.

use officecore::error::OfficeError;
use officecore::model::{Block, CellValue, TextDocument, Workbook};
use officecore::{csvio, docx, odf, pptx, rtf, textio, xlsx};
use pdfcore::error::PdfError;
use pdfcore::progress::{CancelToken, ProgressEvent};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

use crate::jobs::{emit_progress, JobRegistry};
use crate::vault_index::{self, Chunk, VaultSearchIndex};
use sha2::{Digest, Sha256};

// ---------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------

const VAULT_DIR: &str = "vault";
const INDEX_FILE: &str = "index.json";
const CONFIG_FILE: &str = "vault-config.json";
const STATUS_FILE: &str = "status.json";
const DOCS_DIR: &str = "docs";
/// App-private directory holding the copies of documents the user imported
/// through the system picker. On Android this is the only index root besides
/// an (usually empty) folder list, because SAF never hands out browable paths.
const IMPORTED_DIR: &str = "imported";

const INDEX_VERSION: u32 = 1;
const DEFAULT_MAX_FILE_MB: u64 = 25;
const DEFAULT_MAX_FILES: usize = 20_000;
const MAX_DOCUMENTS: usize = 20_000;
/// Full extracted text kept per document (cache + document text cap).
const MAX_EXTRACTED_CHARS: usize = 2_000_000;
/// Excerpt of the extracted text stored in the index itself.
const EXCERPT_CHARS: usize = 200_000;
/// Excerpt of each location stored in the index.
const LOCATION_EXCERPT_CHARS: usize = 2_000;
const MAX_LOCATIONS: usize = 400;
const MAX_HEADINGS: usize = 200;
const MAX_HEADING_CHARS: usize = 300;
const MAX_WARNINGS: usize = 200;
const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;
const SNIPPET_CHARS: usize = 160;
const FUZZY_MIN_WORD: usize = 4;
const FUZZY_MAX_WORD: usize = 64;

/// Hard cap for a single imported document. Independent of the per-scan
/// `max_file_mb` (which only filters indexing): this cap stops a huge copy
/// from ever reaching the app-private vault storage.
const IMPORT_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Hex characters of the SHA-256 digest used as the imported-file prefix.
const IMPORT_HASH_CHARS: usize = 16;
/// Longest imported file name (stem + extension) after sanitizing.
const IMPORT_NAME_CHARS: usize = 120;

// ---------------------------------------------------------------------------
// Wire types
// ---------------------------------------------------------------------------

/// Saved folder/tag collection used to scope Vault RAG questions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct VaultCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub fn filter_hits_by_collection(hits: Vec<VaultSearchHit>, collection: &VaultCollection) -> Vec<VaultSearchHit> {
    let folder_keys: Vec<String> =
        collection.folders.iter().map(|f| normalize_path_key(f)).filter(|f| !f.is_empty()).collect();
    let tag_keys: Vec<String> =
        collection.tags.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();

    hits.into_iter()
        .filter(|hit| {
            let folder_ok = if folder_keys.is_empty() {
                true
            } else {
                let hit_key = normalize_path_key(&hit.path);
                folder_keys.iter().any(|fk| path_is_under(&hit_key, fk))
            };
            if !folder_ok {
                return false;
            }
            if tag_keys.is_empty() {
                return true;
            }
            let hay = format!("{} {} {} {}", hit.file_name, hit.path, hit.match_label, hit.snippet).to_lowercase();
            tag_keys.iter().any(|tag| hay.contains(tag))
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultConfig {
    /// Folders the user explicitly selected for indexing.
    pub folders: Vec<String>,
    pub include_pdf: bool,
    pub include_office: bool,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub max_file_mb: u64,
    pub ocr_scanned_pdfs: bool,
    #[serde(default)]
    pub collections: Vec<VaultCollection>,
    pub updated_at: String,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            include_pdf: true,
            include_office: true,
            max_file_mb: DEFAULT_MAX_FILE_MB,
            ocr_scanned_pdfs: false,
            collections: Vec::new(),
            updated_at: String::new(),
        }
    }
}

/// One labelled chunk of a document: "page 3", "paragraph 12", "Sheet1!A1",
/// "slide 4" ... `text` is a bounded excerpt, the full text lives in the cache.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct TextLocation {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultDocument {
    /// Stable hash of the normalized path; also the cache file name.
    pub id: String,
    pub path: String,
    pub file_name: String,
    pub extension: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub size: u64,
    /// ISO-8601 UTC string read from the file's modification time.
    pub modified: String,
    pub title: String,
    pub headings: Vec<String>,
    /// Bounded excerpt of the extracted text (first `EXCERPT_CHARS`).
    pub text: String,
    pub locations: Vec<TextLocation>,
    /// Reserved for user tags; the indexer never fills it in.
    pub tags: Vec<String>,
    pub indexed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultIndex {
    pub version: u32,
    pub documents: Vec<VaultDocument>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultStatus {
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub indexed: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub folders: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub index_bytes: u64,
    pub last_scan: Option<String>,
    pub scanning: bool,
    /// Recovery/cap notes from the last load or scan (never file contents).
    pub warnings: Vec<String>,
    /// Platform capability: the app can walk user-chosen folders. False on
    /// Android, where the only index root is the import directory.
    pub can_scan_folders: bool,
    /// Platform capability: picked documents can be copied into the
    /// app-private import directory (true on every platform).
    pub can_import_files: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultScanRequest {
    /// When present these user-selected folders are added to the saved config
    /// before scanning; entries that are not in the saved config are never
    /// walked.
    pub folders: Option<Vec<String>>,
    /// Re-extract every file, even unchanged ones (full rescan).
    pub rescan: bool,
    /// Upper bound for discovered files; 0 uses the default cap.
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub max_files: usize,
}

/// One document copied into the vault's private import directory.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultImportFile {
    /// Path the user picked (on Android a cache copy of the SAF selection).
    pub source: String,
    /// Path of the copy inside the vault import directory.
    pub path: String,
    pub name: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub size: u64,
    pub sha256: String,
}

/// One pick that was not imported, with a machine-stable reason string.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultImportSkip {
    pub source: String,
    pub reason: String,
}

/// Result of `vault_import_files`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultImportReport {
    pub imported: Vec<VaultImportFile>,
    pub skipped: Vec<VaultImportSkip>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct VaultSearchRequest {
    pub query: String,
    pub exact: bool,
    pub fuzzy: bool,
    pub phrase: bool,
    pub extensions: Vec<String>,
    pub modified_after: Option<String>,
    pub modified_before: Option<String>,
    pub folder: Option<String>,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub limit: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub offset: usize,
    pub embedding_consent: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct VaultSearchHit {
    pub document_id: String,
    pub path: String,
    pub file_name: String,
    pub extension: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub size: u64,
    pub modified: String,
    pub score: f64,
    pub match_label: String,
    pub snippet: String,
    pub matched_terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct VaultSearchResponse {
    pub hits: Vec<VaultSearchHit>,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub total: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub took_ms: u64,
    /// True when there is no usable index yet; the UI should offer a scan.
    pub index_missing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retrieval_mode: Option<String>,
}

/// Result of a pure folder scan. `index` is written to disk by `scan_folders`
/// unless the scan was cancelled (a partial index is never persisted).
#[derive(Debug, Clone)]
// The scan counters are recorded for diagnostics; the UI reads VaultStatus.
#[allow(dead_code)]
pub struct ScanOutcome {
    pub index: VaultIndex,
    pub warnings: Vec<String>,
    /// Supported files discovered in the selected folders.
    pub scanned: usize,
    /// Documents extracted (or re-extracted) in this scan.
    pub indexed: usize,
    /// Unchanged documents kept from the previous index.
    pub skipped: usize,
    /// Index entries removed (file gone / no longer supported).
    pub removed: usize,
    pub cancelled: bool,
    /// The walk hit the file cap; the index may be incomplete.
    pub truncated: bool,
}

/// Small status file next to the index (`vault/status.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredStatus {
    scanning: bool,
    last_scan: Option<String>,
}

// ---------------------------------------------------------------------------
// Storage paths and tolerant JSON helpers
// ---------------------------------------------------------------------------

fn config_path(root: &Path) -> PathBuf {
    root.join(CONFIG_FILE)
}

fn index_path(root: &Path) -> PathBuf {
    root.join(VAULT_DIR).join(INDEX_FILE)
}

fn docs_dir(root: &Path) -> PathBuf {
    root.join(VAULT_DIR).join(DOCS_DIR)
}

fn stored_status_path(root: &Path) -> PathBuf {
    root.join(VAULT_DIR).join(STATUS_FILE)
}

/// App-private directory that holds copies of imported documents. Always an
/// index root on Android (created on demand); on desktop it only receives
/// files through `vault_import_files` and is not scanned.
pub fn imported_dir(root: &Path) -> PathBuf {
    root.join(VAULT_DIR).join(IMPORTED_DIR)
}

fn office_to_pdf(error: OfficeError) -> PdfError {
    match error.code.as_str() {
        "not_found" => PdfError::NotFound(error.message),
        "permission_denied" => PdfError::PermissionDenied(error.message),
        "cancelled" => PdfError::Cancelled,
        "unsupported_format" => PdfError::Unsupported(error.message),
        "too_large" | "corrupt_document" | "encoding_error" | "zip_bomb" => PdfError::InvalidInput(error.message),
        _ => PdfError::Internal(error.message),
    }
}

fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<u64, PdfError> {
    let bytes =
        serde_json::to_vec(value).map_err(|error| PdfError::Internal(format!("store serialize failed: {error}")))?;
    officecore::io::write_atomic(path, &bytes).map_err(office_to_pdf)?;
    Ok(bytes.len() as u64)
}

/// Loads the vault configuration; a missing or damaged file falls back to the
/// defaults (never fails).
pub fn load_config(root: &Path) -> VaultConfig {
    let path = config_path(root);
    if !path.exists() {
        return VaultConfig::default();
    }
    std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<VaultConfig>(&bytes).ok()).unwrap_or_default()
}

/// Saves the configuration and stamps `updated_at`.
pub fn save_config(root: &Path, config: &VaultConfig) -> Result<VaultConfig, PdfError> {
    let mut stored = config.clone();
    stored.updated_at = timestamp();
    write_json_atomic(&config_path(root), &stored)?;
    Ok(stored)
}

/// Loads the index. Returns `(empty index, warning)` when the file is damaged
/// instead of failing, so the app can recover by rescanning.
pub fn load_index(root: &Path) -> (VaultIndex, Vec<String>) {
    let path = index_path(root);
    if !path.exists() {
        return (VaultIndex { version: INDEX_VERSION, ..Default::default() }, Vec::new());
    }
    match std::fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice::<VaultIndex>(&bytes) {
            Ok(mut index) => {
                if index.version == 0 {
                    index.version = INDEX_VERSION;
                }
                (index, Vec::new())
            }
            Err(_) => (
                VaultIndex { version: INDEX_VERSION, ..Default::default() },
                vec!["The document index is damaged and was reset. Run a scan to rebuild it.".into()],
            ),
        },
        Err(_) => (
            VaultIndex { version: INDEX_VERSION, ..Default::default() },
            vec!["The document index could not be read and was reset. Run a scan to rebuild it.".into()],
        ),
    }
}

/// Writes the index atomically and returns the serialized size in bytes.
pub fn save_index(root: &Path, index: &VaultIndex) -> Result<u64, PdfError> {
    write_json_atomic(&index_path(root), index)
}

fn read_stored_status(root: &Path) -> StoredStatus {
    let path = stored_status_path(root);
    if !path.exists() {
        return StoredStatus::default();
    }
    std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<StoredStatus>(&bytes).ok()).unwrap_or_default()
}

fn write_stored_status(root: &Path, status: &StoredStatus) -> Result<(), PdfError> {
    write_json_atomic(&stored_status_path(root), status).map(|_| ())
}

/// Startup repair for the persisted vault status.
///
/// `scanning` is written as `true` before a scan and back to `false` only at
/// the end of the same closure. A crash, power loss or Android process death
/// in between leaves it `true` forever, and the UI then disables Index/Import
/// with no way out. No scan can survive a process restart, so any persisted
/// `true` at startup is stale by definition.
pub fn repair_stored_status(root: &Path) -> Result<(), PdfError> {
    let mut status = read_stored_status(root);
    if status.scanning {
        status.scanning = false;
        write_stored_status(root, &status)?;
    }
    Ok(())
}

fn sanitize_id(id: &str) -> Result<String, PdfError> {
    let cleaned: String = id.chars().take(32).collect();
    if cleaned.is_empty() || cleaned.len() != id.len() || !cleaned.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(PdfError::InvalidInput("invalid vault document id".into()));
    }
    Ok(cleaned.to_ascii_lowercase())
}

/// Cache path of a document's full extracted text.
///
/// Public because the vault tests build the cache path themselves; the vault
/// reader uses it through `read_document_text`.
#[allow(dead_code)]
pub fn document_text_path(root: &Path, id: &str) -> Result<PathBuf, PdfError> {
    let id = sanitize_id(id)?;
    Ok(docs_dir(root).join(format!("{id}.txt")))
}

/// Reads the cached full extracted text of one document.
#[allow(dead_code)]
pub fn read_document_text(root: &Path, id: &str) -> Result<String, PdfError> {
    let path = document_text_path(root, id)?;
    std::fs::read_to_string(&path).map_err(PdfError::from_io)
}

/// Current vault status (index size, folder count, scan markers).
pub fn vault_status_at(root: &Path) -> VaultStatus {
    let (index, warnings) = load_index(root);
    let stored = read_stored_status(root);
    let index_bytes = std::fs::metadata(index_path(root)).map(|metadata| metadata.len()).unwrap_or(0);
    VaultStatus {
        indexed: index.documents.len(),
        // On Android the app-private import directory is always an index
        // root even though it is not part of the user's folder list.
        folders: load_config(root).folders.len() + usize::from(cfg!(target_os = "android")),
        index_bytes,
        last_scan: stored.last_scan,
        scanning: stored.scanning,
        warnings,
        can_scan_folders: cfg!(not(target_os = "android")),
        can_import_files: true,
    }
}

/// Deletes the index and the extraction cache (the folder selection stays).
/// `delete_imports` additionally removes the app-private copies of documents
/// the user imported on Android; imported copies are otherwise kept and
/// re-indexed by the next scan.
pub fn clear_vault_at(root: &Path, delete_imports: bool) -> Result<(), PdfError> {
    if delete_imports {
        let imported = imported_dir(root);
        if imported.exists() {
            std::fs::remove_dir_all(&imported).map_err(PdfError::from_io)?;
        }
    }
    let index = index_path(root);
    if index.exists() {
        std::fs::remove_file(&index).map_err(PdfError::from_io)?;
    }
    let docs = docs_dir(root);
    if docs.exists() {
        std::fs::remove_dir_all(&docs).map_err(PdfError::from_io)?;
    }
    let status = stored_status_path(root);
    if status.exists() {
        std::fs::remove_file(&status).map_err(PdfError::from_io)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Time helpers
// ---------------------------------------------------------------------------

fn timestamp() -> String {
    iso_from_system_time(SystemTime::now())
}

fn iso_from_system_time(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", time / 3600, (time % 3600) / 60, time % 60)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z.saturating_sub(146_096) } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

// ---------------------------------------------------------------------------
// Scanning
// ---------------------------------------------------------------------------

#[path = "vault_extract.rs"]
mod extract;
#[path = "vault_extract_path.rs"]
mod extract_path_mod;
use extract::{truncate_chars, WarningSink};
use extract_path_mod::extract_path;

/// True when the extension is enabled by the configuration.
fn is_supported(extension: &str, config: &VaultConfig) -> bool {
    match extension {
        "pdf" => config.include_pdf,
        "docx" | "docm" | "dotx" | "odt" | "rtf" | "txt" | "md" | "markdown" | "html" | "htm" | "xlsx" | "xlsm"
        | "xls" | "ods" | "csv" | "tsv" | "pptx" | "pptm" | "odp" => config.include_office,
        _ => false,
    }
}

/// Normalized path key: forward slashes, no trailing slash, lowercased on
/// Windows (case-insensitive file systems). Used for incremental matching,
/// folder prefix checks and document ids.
fn normalize_path_key(path: &str) -> String {
    let mut value = path.replace('\\', "/");
    while value.ends_with('/') && value.len() > 1 {
        value.pop();
    }
    if cfg!(windows) {
        value = value.to_lowercase();
    }
    value
}

/// Stable document id: FNV-1a over the normalized path rendered as hex. Safe
/// as a cache file name and stable across rescans.
fn document_id(path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in normalize_path_key(path).as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn path_is_under(path_key: &str, folder_key: &str) -> bool {
    path_key == folder_key || path_key.starts_with(&format!("{folder_key}/"))
}

/// Scans the configured folders and maintains the index under `root`.
///
/// Pure with respect to Tauri: the caller provides the storage root, the
/// configuration and the cancellation token, so the whole scan is unit
/// testable. `request.folders` never adds discovery roots - only folders
/// already saved in the configuration are walked. On Android the app-private
/// import directory is always an additional root (imported documents).
pub fn scan_folders(
    root: &Path,
    config: &VaultConfig,
    request: &VaultScanRequest,
    cancel: &CancelToken,
) -> ScanOutcome {
    scan_folders_with(root, config, request, cancel, cfg!(target_os = "android"))
}

/// Like [`scan_folders`] but with an explicit decision about the always-on
/// "Imported documents" root. The host tests pass `true` explicitly, because
/// `cfg!(target_os = "android")` is false on the machine that runs them.
pub fn scan_folders_with(
    root: &Path,
    config: &VaultConfig,
    request: &VaultScanRequest,
    cancel: &CancelToken,
    include_imports: bool,
) -> ScanOutcome {
    let (mut index, load_warnings) = load_index(root);
    let mut warnings = WarningSink::new(load_warnings);
    let previous: HashMap<String, VaultDocument> =
        index.documents.drain(..).map(|document| (normalize_path_key(&document.path), document)).collect();

    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    for folder in &config.folders {
        let key = normalize_path_key(folder);
        if key.is_empty() || roots.iter().any(|(existing, _)| *existing == key) {
            continue;
        }
        let path = PathBuf::from(folder);
        if !path.is_dir() {
            warnings.push(format!("Skipped a configured folder that no longer exists: {folder}"));
            continue;
        }
        roots.push((key, path));
    }
    if include_imports {
        // The import directory is created on demand: an Android vault that
        // has never imported anything still has this root, so "Index now"
        // works before the first import instead of failing on a missing
        // folder. Hidden temp files from interrupted copies are skipped by
        // the walk below like any other dot-file.
        let imported = imported_dir(root);
        if let Err(error) = std::fs::create_dir_all(&imported) {
            warnings.push(format!("The imported documents folder could not be created: {error}"));
        }
        let key = normalize_path_key(&imported.to_string_lossy());
        if imported.is_dir() && !roots.iter().any(|(existing, _)| *existing == key) {
            roots.push((key, imported));
        }
    }
    if let Some(requested) = &request.folders {
        for folder in requested {
            let key = normalize_path_key(folder);
            if !roots.iter().any(|(existing, _)| *existing == key) {
                warnings.push(format!("Not part of the saved vault configuration; not scanned: {folder}"));
            }
        }
    }

    let max_files = if request.max_files == 0 { DEFAULT_MAX_FILES } else { request.max_files.min(MAX_DOCUMENTS) };
    let max_file_bytes = if config.max_file_mb == 0 {
        DEFAULT_MAX_FILE_MB * 1024 * 1024
    } else {
        config.max_file_mb.saturating_mul(1024 * 1024)
    };

    // 1) Discover supported files (hidden entries and symlinks are skipped so
    //    the walk cannot leave the selected folders).
    let mut files: Vec<PathBuf> = Vec::new();
    let mut found_keys: HashSet<String> = HashSet::new();
    let mut truncated = false;
    let mut cancelled = false;
    'walk: for (_, folder) in &roots {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        let mut stack = vec![folder.clone()];
        while let Some(dir) = stack.pop() {
            if cancel.is_cancelled() {
                cancelled = true;
                break 'walk;
            }
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) => {
                    warnings.push(format!("Skipped an unreadable folder {}: {error}", dir.display()));
                    continue;
                }
            };
            for entry in entries {
                if cancel.is_cancelled() {
                    cancelled = true;
                    break 'walk;
                }
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        warnings.push(format!("Skipped an unreadable entry in {}: {error}", dir.display()));
                        continue;
                    }
                };
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(error) => {
                        warnings.push(format!("Skipped {}: {error}", entry.path().display()));
                        continue;
                    }
                };
                if file_type.is_symlink() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let path = entry.path();
                if file_type.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !file_type.is_file() {
                    continue;
                }
                let extension = officecore::io::extension_of(&path);
                if !is_supported(&extension, config) {
                    continue;
                }
                if files.len() >= max_files {
                    truncated = true;
                    warnings.push(format!("Stopped after {max_files} files; run the scan again to continue."));
                    break 'walk;
                }
                found_keys.insert(normalize_path_key(&path.to_string_lossy()));
                files.push(path);
            }
        }
    }

    // 2) Extract (or keep) each file.
    let mut documents: Vec<VaultDocument> = Vec::new();
    let mut current_keys: HashSet<String> = HashSet::new();
    let mut indexed = 0usize;
    let mut skipped = 0usize;
    if !cancelled {
        for path in &files {
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            let path_text = path.to_string_lossy().to_string();
            let key = normalize_path_key(&path_text);
            let metadata = match std::fs::metadata(path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    warnings.push(format!("Skipped {}: {error}", path.display()));
                    continue;
                }
            };
            let size = metadata.len();
            if size > max_file_bytes {
                warnings.push(format!("Skipped {}: larger than the {} MB limit.", path.display(), config.max_file_mb));
                continue;
            }
            let modified = metadata.modified().map(iso_from_system_time).unwrap_or_default();
            if !request.rescan && !modified.is_empty() {
                if let Some(previous_document) = previous.get(&key) {
                    if previous_document.size == size && previous_document.modified == modified {
                        documents.push(previous_document.clone());
                        current_keys.insert(key);
                        skipped += 1;
                        continue;
                    }
                }
            }
            let extension = officecore::io::extension_of(path);
            let mut extracted = extract_path(path, &extension, config.ocr_scanned_pdfs, &mut warnings);
            if extracted.title.trim().is_empty() {
                extracted.title = officecore::io::file_stem(path);
            }
            let mut full_text = extracted.text;
            let (bounded, was_truncated) = truncate_chars(&full_text, MAX_EXTRACTED_CHARS);
            if was_truncated {
                warnings.push(format!(
                    "{}: extracted text was truncated to {MAX_EXTRACTED_CHARS} characters.",
                    path.display()
                ));
            }
            full_text = bounded;
            let id = document_id(&path_text);
            let cache_path = docs_dir(root).join(format!("{id}.txt"));
            if let Err(error) = officecore::io::write_atomic(&cache_path, full_text.as_bytes()) {
                warnings.push(format!("Could not cache the extracted text of {}: {error}", path.display()));
            }
            let (excerpt, _) = truncate_chars(&full_text, EXCERPT_CHARS);
            documents.push(VaultDocument {
                id,
                path: path_text,
                file_name: path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default(),
                extension,
                size,
                modified,
                title: extracted.title.trim().to_string(),
                headings: extracted.headings,
                text: excerpt,
                locations: extracted.locations,
                tags: Vec::new(),
                indexed_at: timestamp(),
            });
            current_keys.insert(key);
            indexed += 1;
        }
    }

    // 3) Drop entries whose file is gone, lost its support, or is outside the
    //    configured folders. A cancelled or truncated walk never purges.
    let mut removed = 0usize;
    if !cancelled {
        for (key, document) in previous {
            if current_keys.contains(&key) {
                continue;
            }
            let under_root = roots.iter().any(|(folder_key, _)| path_is_under(&key, folder_key));
            let supported_now = is_supported(&document.extension, config);
            let purge = if !under_root || !supported_now {
                true
            } else if request.rescan {
                !truncated && !found_keys.contains(&key)
            } else {
                !Path::new(&document.path).exists()
            };
            if purge {
                let _ = std::fs::remove_file(docs_dir(root).join(format!("{}.txt", document.id)));
                removed += 1;
            } else {
                documents.push(document);
            }
        }
    }

    let mut documents_truncated = false;
    if documents.len() > MAX_DOCUMENTS {
        documents_truncated = true;
        documents.truncate(MAX_DOCUMENTS);
    }
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    index.version = INDEX_VERSION;
    index.documents = documents;
    index.updated_at = timestamp();

    if !cancelled {
        if let Err(error) = save_index(root, &index) {
            warnings.push(format!("The index could not be saved: {error}"));
        }
        if documents_truncated {
            warnings.push(format!("The index holds at most {MAX_DOCUMENTS} documents; the rest were left out."));
        }
    } else {
        warnings.push("The scan was cancelled; the previous index was left unchanged.".into());
    }

    ScanOutcome {
        index,
        warnings: warnings.finish(),
        scanned: files.len(),
        indexed,
        skipped,
        removed,
        cancelled,
        truncated,
    }
}

// ---------------------------------------------------------------------------
// Import (the Android ingestion path)
//
// Android never hands the app a browsable folder path: the Storage Access
// Framework returns content:// URIs. The honest design is therefore "the user
// imports documents": the picker copies a selection into the app cache, then
// `vault_import_files` copies those files into the app-private vault and the
// next scan indexes the copies. Windows keeps the folder-scan model and the
// same command works there for symmetry, but the UI only offers it on Android.
// Nothing here scans, and nothing walks a directory the user did not pick.
// ---------------------------------------------------------------------------

fn import_skip(source: &str, reason: impl Into<String>) -> VaultImportSkip {
    VaultImportSkip { source: source.to_string(), reason: reason.into() }
}

/// Sanitizes a picked file name for use inside the import directory.
///
/// `Path::file_name()` already drops every directory component, so a hostile
/// path such as `../../etc/passwd` cannot contribute separators. The
/// replacement below additionally neutralizes separator-like characters on
/// platforms where they are ordinary characters (backslash on Unix), and the
/// length cap keeps the hash prefix plus name well below filesystem limits.
/// Returns `None` when nothing usable is left.
fn sanitize_import_name(name: &str) -> Option<String> {
    let base = Path::new(name).file_name()?.to_string_lossy().to_string();
    let mut cleaned = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_control() {
            continue;
        }
        cleaned.push(match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        });
    }
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return None;
    }
    // Split off a plausible extension so the length cap never eats it.
    let (stem, extension) = match cleaned.rfind('.') {
        Some(index) if index > 0 => {
            let extension = &cleaned[index..];
            if extension.chars().count() <= 16 {
                (&cleaned[..index], extension)
            } else {
                (cleaned.as_str(), "")
            }
        }
        _ => (cleaned.as_str(), ""),
    };
    let stem_budget = IMPORT_NAME_CHARS.saturating_sub(extension.chars().count()).max(1);
    let (stem, _) = truncate_chars(stem, stem_budget);
    let stem = stem.trim_end_matches([' ', '.']).to_string();
    let stem = if stem.is_empty() { "document".to_string() } else { stem };
    Some(format!("{stem}{extension}"))
}

/// Copies `source` into place through a unique temp sibling plus rename, so a
/// crash can leave a stray dot-file but never a half-written document the
/// index could pick up. Refuses to overwrite: the import loop has already
/// checked for duplicates, and anything that appears in between is skipped
/// rather than replaced.
fn copy_into_import_dir(source: &Path, destination: &Path) -> Result<(), PdfError> {
    let parent = destination
        .parent()
        .ok_or_else(|| PdfError::Internal("the import destination has no parent directory".into()))?;
    std::fs::create_dir_all(parent).map_err(PdfError::from_io)?;
    let temp = parent.join(format!(".import-{}.tmp", uuid::Uuid::new_v4().simple()));
    if let Err(error) = std::fs::copy(source, &temp) {
        let _ = std::fs::remove_file(&temp);
        return Err(PdfError::from_io(error));
    }
    if destination.exists() {
        let _ = std::fs::remove_file(&temp);
        return Err(PdfError::InvalidInput("already imported".into()));
    }
    std::fs::rename(&temp, destination).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        PdfError::from_io(error)
    })
}

/// Content prefix -> existing file name for everything already in the import
/// directory. Hidden temp files and unrelated names are ignored.
fn existing_imports(dir: &Path) -> HashMap<String, String> {
    let mut known = HashMap::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if let Some((prefix, _)) = name.split_once('-') {
                if prefix.len() == IMPORT_HASH_CHARS && prefix.chars().all(|ch| ch.is_ascii_hexdigit()) {
                    known.entry(prefix.to_ascii_lowercase()).or_insert(name);
                }
            }
        }
    }
    known
}

/// Copies user-picked documents into the app-private vault.
///
/// Each copy is content-addressed: its name is `<sha256-prefix>-<name>`, so
/// importing the same content twice is a no-op regardless of the picked file
/// name. Validation happens before the copy: the source must exist, be a
/// regular file (symlinks are never followed), have a whitelisted extension
/// and stay within the byte cap. The destination is always exactly one path
/// component inside the import directory - never a path derived from user
/// input. Returns what was imported and why the rest was skipped.
pub fn import_files(root: &Path, paths: &[String]) -> VaultImportReport {
    import_files_capped(root, paths, IMPORT_MAX_BYTES)
}

/// [`import_files`] with an explicit byte cap. The command always uses the
/// 256 MB default; tests use a tiny cap to exercise the size guard without
/// writing a quarter-gigabyte fixture.
fn import_files_capped(root: &Path, paths: &[String], max_bytes: u64) -> VaultImportReport {
    let mut report = VaultImportReport::default();
    let destination_dir = imported_dir(root);
    let mut known = existing_imports(&destination_dir);

    for raw in paths {
        let source_text = raw.trim();
        if source_text.is_empty() {
            report.skipped.push(import_skip(raw, "empty path"));
            continue;
        }
        let source = Path::new(source_text);
        // `symlink_metadata` describes the link itself, so `is_file()` below
        // is false for symlinks and they are never followed or copied.
        let metadata = match std::fs::symlink_metadata(source) {
            Ok(metadata) => metadata,
            Err(_) => {
                report.skipped.push(import_skip(source_text, "the file no longer exists"));
                continue;
            }
        };
        if !metadata.file_type().is_file() {
            report.skipped.push(import_skip(source_text, "not a regular file (folders and symlinks are not imported)"));
            continue;
        }
        let extension = officecore::io::extension_of(source);
        // The full whitelist, independent of the include_pdf/include_office
        // toggles: import validates the type, the scan decides what to index.
        if !is_supported(&extension, &VaultConfig::default()) {
            let reason = if extension.is_empty() {
                "unsupported document type".to_string()
            } else {
                format!("unsupported document type (.{extension})")
            };
            report.skipped.push(import_skip(source_text, reason));
            continue;
        }
        if metadata.len() > max_bytes {
            report.skipped.push(import_skip(source_text, format!("larger than the {max_bytes} byte import limit")));
            continue;
        }
        let Some(safe_name) = sanitize_import_name(source_text) else {
            report.skipped.push(import_skip(source_text, "the file name could not be made safe"));
            continue;
        };
        let (sha256, size) = match synccore::metadata::hash_file(source) {
            Ok(value) => value,
            Err(error) => {
                report.skipped.push(import_skip(source_text, format!("the file could not be read ({error})")));
                continue;
            }
        };
        let prefix: String = sha256.chars().take(IMPORT_HASH_CHARS).collect();
        if prefix.len() != IMPORT_HASH_CHARS {
            report.skipped.push(import_skip(source_text, "the content hash could not be computed"));
            continue;
        }
        if let Some(existing) = known.get(&prefix) {
            report.skipped.push(import_skip(source_text, format!("already imported as {existing}")));
            continue;
        }
        let file_name = format!("{prefix}-{safe_name}");
        let destination = destination_dir.join(&file_name);
        // Defence in depth: the destination must stay exactly one component
        // inside the import directory, whatever the sanitizer returned.
        if destination.parent() != Some(destination_dir.as_path()) {
            report.skipped.push(import_skip(source_text, "the destination path was refused"));
            continue;
        }
        if let Err(error) = copy_into_import_dir(source, &destination) {
            report.skipped.push(import_skip(source_text, format!("the copy failed ({error})")));
            continue;
        }
        known.insert(prefix, file_name.clone());
        report.imported.push(VaultImportFile {
            source: source_text.to_string(),
            path: destination.to_string_lossy().to_string(),
            name: file_name,
            size,
            sha256,
        });
    }
    report
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

/// Folds one character for case- and diacritic-insensitive Turkish matching.
/// 1:1 so snippet offsets stay aligned; the four i/I/ı/İ letters collapse to
/// `i` and ş/ğ/ç/ö/ü fold to their ASCII bases.
pub(crate) fn fold_char(ch: char) -> char {
    match ch {
        'İ' | 'I' | 'ı' | 'i' => 'i',
        'Ş' | 'ş' => 's',
        'Ğ' | 'ğ' => 'g',
        'Ç' | 'ç' => 'c',
        'Ö' | 'ö' => 'o',
        'Ü' | 'ü' => 'u',
        _ => ch.to_lowercase().next().unwrap_or(ch),
    }
}

pub(crate) fn fold(text: &str) -> Vec<char> {
    // 1:1 char mapping (first lowercase char) so snippet offsets stay aligned.
    text.chars().map(fold_char).collect()
}

fn find_subsequence(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&index| &hay[index..index + needle.len()] == needle)
}

fn count_subsequence(hay: &[char], needle: &[char]) -> usize {
    if needle.is_empty() || needle.len() > hay.len() {
        return 0;
    }
    let mut count = 0usize;
    let mut index = 0usize;
    while index + needle.len() <= hay.len() {
        if &hay[index..index + needle.len()] == needle {
            count += 1;
            index += needle.len();
        } else {
            index += 1;
        }
    }
    count
}

fn word_ranges(chars: &[char]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (index, ch) in chars.iter().enumerate() {
        if ch.is_alphanumeric() {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(begin) = start.take() {
            ranges.push((begin, index));
        }
    }
    if let Some(begin) = start {
        ranges.push((begin, chars.len()));
    }
    ranges
}

fn levenshtein_within(a: &[char], b: &[char], max: usize) -> bool {
    if a.len().abs_diff(b.len()) > max {
        return false;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (index, char_a) in a.iter().enumerate() {
        let mut current = Vec::with_capacity(b.len() + 1);
        current.push(index + 1);
        let mut row_min = index + 1;
        for (position, char_b) in b.iter().enumerate() {
            let cost = if char_a == char_b { 0 } else { 1 };
            let value = (previous[position + 1] + 1).min(current[position] + 1).min(previous[position] + cost);
            row_min = row_min.min(value);
            current.push(value);
        }
        if row_min > max {
            return false;
        }
        previous = current;
    }
    previous[b.len()] <= max
}

fn fuzzy_word_count(hay: &[char], term: &[char], needle: &mut Vec<char>) -> usize {
    if term.len() > FUZZY_MAX_WORD {
        return count_subsequence(hay, term);
    }
    let mut count = 0usize;
    let mut hit: Option<Vec<char>> = None;
    for (start, end) in word_ranges(hay) {
        let word = &hay[start..end];
        if word.len() > FUZZY_MAX_WORD {
            continue;
        }
        let same = word == term;
        let near = !same && word.len().abs_diff(term.len()) <= 1 && levenshtein_within(word, term, 1);
        if same || near {
            count += 1;
            if hit.is_none() {
                hit = Some(word.to_vec());
            }
        }
    }
    if let Some(word) = hit {
        *needle = word;
    }
    count
}

fn haystack_count(hay: &[char], term: &[char], fuzzy: bool, needle: &mut Vec<char>) -> usize {
    if !fuzzy || term.len() < FUZZY_MIN_WORD {
        return count_subsequence(hay, term);
    }
    fuzzy_word_count(hay, term, needle)
}

fn phrase_matches(text: &str, terms: &[Vec<char>]) -> usize {
    phrase_matches_folded(&fold(text), terms)
}

fn phrase_matches_folded(folded: &[char], terms: &[Vec<char>]) -> usize {
    if terms.is_empty() {
        return 0;
    }
    let words = word_ranges(folded);
    if words.len() < terms.len() {
        return 0;
    }
    let mut count = 0usize;
    let mut index = 0usize;
    while index + terms.len() <= words.len() {
        let mut matches = true;
        for (offset, term) in terms.iter().enumerate() {
            let (start, end) = words[index + offset];
            if end - start != term.len() || &folded[start..end] != term.as_slice() {
                matches = false;
                break;
            }
        }
        if matches {
            count += 1;
            index += terms.len();
        } else {
            index += 1;
        }
    }
    count
}

fn make_snippet(text: &str, needles: &[Vec<char>]) -> String {
    if needles.is_empty() {
        return String::new();
    }
    let folded = fold(text);
    let mut first: Option<usize> = None;
    for needle in needles {
        if let Some(position) = find_subsequence(&folded, needle) {
            if first.map(|start| position < start).unwrap_or(true) {
                first = Some(position);
            }
        }
    }
    let Some(match_start) = first else { return String::new() };
    let length = folded.len();
    let half = SNIPPET_CHARS / 2;
    let mut start = match_start.saturating_sub(half);
    let end = (start + SNIPPET_CHARS).min(length);
    if end - start < SNIPPET_CHARS {
        start = end.saturating_sub(SNIPPET_CHARS);
    }
    let window = &folded[start..end];
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for needle in needles {
        if needle.is_empty() {
            continue;
        }
        let mut offset = 0usize;
        while offset + needle.len() <= window.len() {
            match find_subsequence(&window[offset..], needle) {
                Some(position) => {
                    let at = offset + position;
                    spans.push((at, at + needle.len()));
                    offset = at + needle.len().max(1);
                }
                None => break,
            }
        }
    }
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (span_start, span_end) in spans {
        if let Some(last) = merged.last_mut() {
            if span_start < last.1 {
                last.1 = last.1.max(span_end);
                continue;
            }
        }
        merged.push((span_start, span_end));
    }
    let original: Vec<char> = text.chars().collect();
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    let mut cursor = 0usize;
    for (span_start, span_end) in merged {
        out.extend(original[start + cursor..start + span_start].iter());
        out.push_str("<<");
        out.extend(original[start + span_start..start + span_end].iter());
        out.push_str(">>");
        cursor = span_end;
    }
    out.extend(original[start + cursor..end].iter());
    if end < length {
        out.push('…');
    }
    out
}

fn document_chunks(document: &VaultDocument) -> Vec<(&str, &str)> {
    let mut chunks = Vec::new();
    if !document.text.is_empty() {
        chunks.push(("document", document.text.as_str()));
    }
    for location in &document.locations {
        chunks.push((location.label.as_str(), location.text.as_str()));
    }
    chunks
}

fn needles_match_any(hay: &[char], needles: &[Vec<char>]) -> bool {
    needles.iter().any(|needle| count_subsequence(hay, needle) > 0)
}

fn query_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in query.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            terms.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        terms.push(current);
    }
    if terms.is_empty() {
        terms = query.split_whitespace().map(str::to_string).collect();
    }
    let mut seen = HashSet::new();
    terms.retain(|term| seen.insert(term.to_lowercase()));
    terms
}

struct ScoredHit {
    document: usize,
    score: f64,
    label: String,
    snippet: String,
    matched_terms: Vec<String>,
}

fn evaluate_document(
    document: &VaultDocument,
    request: &VaultSearchRequest,
    terms_raw: &[String],
    terms_folded: &[Vec<char>],
) -> Option<ScoredHit> {
    let chunks = document_chunks(document);
    let folded_chunks: Vec<Vec<char>> = chunks.iter().map(|(_, text)| fold(text)).collect();
    let filename = fold(&document.file_name);
    let title = fold(&document.title);
    let headings: Vec<Vec<char>> = document.headings.iter().map(|heading| fold(heading)).collect();

    let mut needles: Vec<Vec<char>> = Vec::new();
    let mut matched_terms: Vec<String> = Vec::new();
    let mut occurrences = 0usize;

    if request.exact {
        let needle = fold(request.query.trim());
        if needle.is_empty() {
            return None;
        }
        let mut count = 0usize;
        for folded in &folded_chunks {
            count += count_subsequence(folded, &needle);
        }
        count += count_subsequence(&filename, &needle);
        count += count_subsequence(&title, &needle);
        for heading in &headings {
            count += count_subsequence(heading, &needle);
        }
        if count == 0 {
            return None;
        }
        matched_terms.push(request.query.trim().to_string());
        needles.push(needle);
        occurrences = count;
    } else if request.phrase {
        let mut count = 0usize;
        for folded in &folded_chunks {
            count += phrase_matches_folded(folded, terms_folded);
        }
        count += phrase_matches(&document.file_name, terms_folded);
        count += phrase_matches(&document.title, terms_folded);
        for heading in &document.headings {
            count += phrase_matches(heading, terms_folded);
        }
        if count == 0 {
            return None;
        }
        matched_terms = terms_raw.to_vec();
        needles = terms_folded.to_vec();
        occurrences = count;
    } else {
        let fuzzy = request.fuzzy;
        if terms_folded.is_empty() {
            return None;
        }
        for term in terms_folded {
            let mut needle = term.clone();
            let mut term_count = 0usize;
            for folded in &folded_chunks {
                term_count += haystack_count(folded, term, fuzzy, &mut needle);
            }
            term_count += haystack_count(&filename, term, fuzzy, &mut needle);
            term_count += haystack_count(&title, term, fuzzy, &mut needle);
            for heading in &headings {
                term_count += haystack_count(heading, term, fuzzy, &mut needle);
            }
            if term_count == 0 {
                return None;
            }
            occurrences += term_count;
            needles.push(needle);
        }
        matched_terms = terms_raw.to_vec();
    }

    let mut best_label = "document".to_string();
    let mut best_snippet = String::new();
    let mut best_index: Option<usize> = None;
    let mut best_count = 0usize;
    let document_has_text = !document.text.is_empty();
    for (index, (label, text)) in chunks.iter().enumerate() {
        let folded = &folded_chunks[index];
        let count: usize = needles.iter().map(|needle| count_subsequence(folded, needle)).sum();
        if count == 0 {
            continue;
        }
        // A labelled location is more useful than the whole-document chunk,
        // so it wins ties ("Sheet1!A1:B7" instead of "document").
        let candidate_is_document = index == 0 && document_has_text;
        let best_is_document = best_index == Some(0) && document_has_text;
        let better = best_index.is_none()
            || count > best_count
            || (count == best_count && best_is_document && !candidate_is_document);
        if better {
            best_index = Some(index);
            best_count = count;
            best_label = (*label).to_string();
            best_snippet = make_snippet(text, &needles);
        }
    }
    if best_index.is_none() {
        if needles_match_any(&filename, &needles) {
            best_label = "file name".into();
            best_snippet = make_snippet(&document.file_name, &needles);
        } else if needles_match_any(&title, &needles) {
            best_label = "title".into();
            best_snippet = make_snippet(&document.title, &needles);
        } else if headings.iter().any(|heading| needles_match_any(heading, &needles)) {
            best_label = "heading".into();
            if let Some(heading) = document.headings.iter().find(|heading| needles_match_any(&fold(heading), &needles))
            {
                best_snippet = make_snippet(heading, &needles);
            }
        } else {
            best_label = "document".into();
        }
    }

    let mut score = occurrences as f64 * 10.0;
    if needles_match_any(&filename, &needles) {
        score += 25.0;
    }
    if needles_match_any(&title, &needles) {
        score += 15.0;
    }
    if headings.iter().any(|heading| needles_match_any(heading, &needles)) {
        score += 20.0;
    }

    Some(ScoredHit { document: 0, score, label: best_label, snippet: best_snippet, matched_terms })
}

/// Pure search over an in-memory index. Modes: `exact` (whole query as a
/// case-insensitive substring), `phrase` (query words adjacent), `fuzzy`
/// (Levenshtein distance 1 per word, words of 4..64 chars) and the default
/// AND of substring terms. An empty query returns no hits.
pub fn search_index(index: &VaultIndex, request: &VaultSearchRequest) -> VaultSearchResponse {
    let started = Instant::now();
    let query = request.query.trim();
    if query.is_empty() {
        return VaultSearchResponse {
            hits: Vec::new(),
            total: 0,
            took_ms: started.elapsed().as_millis() as u64,
            index_missing: false,
            retrieval_mode: None,
        };
    }
    let terms_raw = query_terms(query);
    let terms_folded: Vec<Vec<char>> = terms_raw.iter().map(|term| fold(term)).collect();
    let extensions: HashSet<String> = request
        .extensions
        .iter()
        .map(|extension| extension.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|extension| !extension.is_empty())
        .collect();
    let folder = request.folder.as_deref().map(normalize_path_key).filter(|folder| !folder.is_empty());
    let limit = if request.limit == 0 { DEFAULT_LIMIT } else { request.limit.min(MAX_LIMIT) };

    let mut scored: Vec<(usize, ScoredHit)> = Vec::new();
    for (position, document) in index.documents.iter().enumerate() {
        if !extensions.is_empty() && !extensions.contains(&document.extension) {
            continue;
        }
        if let Some(folder_key) = &folder {
            if !path_is_under(&normalize_path_key(&document.path), folder_key) {
                continue;
            }
        }
        if let Some(after) = &request.modified_after {
            if document.modified.as_str() < after.as_str() {
                continue;
            }
        }
        if let Some(before) = &request.modified_before {
            if document.modified.as_str() >= before.as_str() {
                continue;
            }
        }
        if let Some(mut hit) = evaluate_document(document, request, &terms_raw, &terms_folded) {
            hit.document = position;
            scored.push((position, hit));
        }
    }

    scored.sort_by(|(position_a, hit_a), (position_b, hit_b)| {
        hit_b
            .score
            .partial_cmp(&hit_a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| index.documents[*position_b].modified.cmp(&index.documents[*position_a].modified))
            .then_with(|| index.documents[*position_a].path.cmp(&index.documents[*position_b].path))
    });

    let total = scored.len();
    let hits: Vec<VaultSearchHit> = scored
        .into_iter()
        .skip(request.offset)
        .take(limit)
        .map(|(_, hit)| {
            let document = &index.documents[hit.document];
            VaultSearchHit {
                document_id: document.id.clone(),
                path: document.path.clone(),
                file_name: document.file_name.clone(),
                extension: document.extension.clone(),
                size: document.size,
                modified: document.modified.clone(),
                score: hit.score,
                match_label: hit.label,
                snippet: hit.snippet,
                matched_terms: hit.matched_terms,
            }
        })
        .collect();

    VaultSearchResponse {
        hits,
        total,
        took_ms: started.elapsed().as_millis() as u64,
        index_missing: false,
        retrieval_mode: None,
    }
}

/// Search on disk: `index_missing` is true when there is no usable index.
pub fn search_at(root: &Path, request: &VaultSearchRequest) -> VaultSearchResponse {
    if !index_path(root).exists() {
        return VaultSearchResponse {
            hits: Vec::new(),
            total: 0,
            took_ms: 0,
            index_missing: true,
            retrieval_mode: None,
        };
    }
    let (index, warnings) = load_index(root);
    let mut response = search_index(&index, request);
    response.index_missing = index.documents.is_empty() && !warnings.is_empty();
    response
}

// ---------------------------------------------------------------------------
// Persistent hybrid index
// ---------------------------------------------------------------------------

/// The chunks the hybrid index ranks: each document's cached text, split.
fn vault_chunks(index: &VaultIndex) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    for document in &index.documents {
        for (position, text) in vault_index::chunk_text(&document.text).into_iter().enumerate() {
            chunks.push(Chunk { document_id: document.id.clone(), chunk: position as u32, text });
        }
    }
    chunks
}

/// A stable hash of the indexed document set + model, so an unchanged vault is
/// never re-indexed.
fn documents_fingerprint(index: &VaultIndex, model: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(model.as_bytes());
    for document in &index.documents {
        hasher.update(document.id.as_bytes());
        hasher.update(b":");
        hasher.update(document.modified.as_bytes());
        hasher.update(b";");
    }
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Loads the persistent hybrid index, rebuilding it only when the document set
/// or the model changed. A rebuild never re-embeds an unchanged chunk (the
/// vector key is `model + hash(chunk text)`).
fn ensure_search_index(root: &Path, model: &str, dim: Option<usize>) -> VaultSearchIndex {
    let (vault, _) = load_index(root);
    let fingerprint = documents_fingerprint(&vault, model);
    let directory = VaultSearchIndex::directory(root);
    let existing = VaultSearchIndex::load(&directory);
    if let Some(current) = &existing {
        if current.fingerprint == fingerprint
            && current.vectors.model == model
            && dim.map(|dim| dim == current.vectors.dim).unwrap_or(true)
        {
            return current.clone();
        }
    }
    let dim = dim.or_else(|| existing.as_ref().map(|index| index.vectors.dim)).unwrap_or(0);
    let mut index = VaultSearchIndex::build(vault_chunks(&vault), model, dim);
    index.fingerprint = fingerprint;
    index.prune_vectors(model);
    let _ = index.save(&directory);
    index
}

/// A short snippet around the first query term in `text`, or the text's start.
fn chunk_snippet(text: &str, terms: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    // `fold` is a 1:1 character mapping, so an offset in `folded` is the same
    // offset in `chars`. The previous version used `to_lowercase`, which
    // expands 'İ' to two characters and pushed the index out of range.
    let folded: Vec<char> = fold(text);
    for term in terms {
        let needle: Vec<char> = fold(term);
        if needle.is_empty() {
            continue;
        }
        if let Some(position) = folded.windows(needle.len()).position(|window| window == needle.as_slice()) {
            let start = position.saturating_sub(60);
            let end = (position + needle.len() + 180).min(chars.len());
            return chars[start..end].iter().collect::<String>().trim().to_string();
        }
    }
    chars.iter().take(240).collect::<String>().trim().to_string()
}

/// Ranks the vault with BM25 and, when a query vector is given, the stored
/// chunk vectors, fused with RRF. Returns document-level hits.
pub(crate) fn hybrid_search_at(
    root: &Path,
    request: &VaultSearchRequest,
    model: &str,
    query_vector: Option<&[f32]>,
) -> VaultSearchResponse {
    let started = Instant::now();
    let query = request.query.trim();
    let (vault, _) = load_index(root);
    if vault.documents.is_empty() {
        return VaultSearchResponse {
            hits: Vec::new(),
            total: 0,
            took_ms: started.elapsed().as_millis() as u64,
            index_missing: true,
            retrieval_mode: Some("keyword".to_string()),
        };
    }
    if query.is_empty() {
        return VaultSearchResponse {
            hits: Vec::new(),
            total: 0,
            took_ms: started.elapsed().as_millis() as u64,
            index_missing: false,
            retrieval_mode: Some("keyword".to_string()),
        };
    }
    if request.exact || request.phrase {
        let mut res = search_index(&vault, request);
        res.retrieval_mode = Some("keyword".to_string());
        return res;
    }
    let limit = if request.limit == 0 { DEFAULT_LIMIT } else { request.limit.min(MAX_LIMIT) };
    let index = ensure_search_index(root, model, query_vector.map(|vector| vector.len()));
    // BM25 and, when the query was embedded, the stored chunk vectors, fused
    // with RRF by the index itself. Evaluate all chunks so metadata filters
    // and pagination are never starved by an early top-40 cutoff.
    let has_semantic = query_vector.is_some() && !index.vectors.keys.is_empty();
    let fused = index.hybrid_search(query, query_vector, index.chunks.len().max(40));
    let terms = vault_index::tokenize(query);
    let terms_raw = query_terms(query);
    let terms_folded: Vec<Vec<char>> = terms_raw.iter().map(|term| fold(term)).collect();
    let extensions: HashSet<String> = request
        .extensions
        .iter()
        .map(|extension| extension.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|extension| !extension.is_empty())
        .collect();
    let folder = request.folder.as_deref().map(normalize_path_key).filter(|folder| !folder.is_empty());

    let doc_matches_filters = |document: &VaultDocument| -> bool {
        if !extensions.is_empty() && !extensions.contains(&document.extension) {
            return false;
        }
        if let Some(folder_key) = &folder {
            if !path_is_under(&normalize_path_key(&document.path), folder_key) {
                return false;
            }
        }
        if let Some(after) = &request.modified_after {
            if document.modified.as_str() < after.as_str() {
                return false;
            }
        }
        if let Some(before) = &request.modified_before {
            if document.modified.as_str() >= before.as_str() {
                return false;
            }
        }
        true
    };

    // Keep the best chunk per document, preserving the fused order.
    let mut seen: HashSet<String> = HashSet::new();
    let mut hits: Vec<VaultSearchHit> = Vec::new();
    for (chunk_index, score) in fused {
        let Some(chunk) = index.chunks.get(chunk_index as usize) else { continue };
        if !seen.insert(chunk.document_id.clone()) {
            continue;
        }
        let Some(document) = vault.documents.iter().find(|document| document.id == chunk.document_id) else { continue };
        if !doc_matches_filters(document) {
            continue;
        }
        let (match_label, snippet, matched) =
            if let Some(evaluated) = evaluate_document(document, request, &terms_raw, &terms_folded) {
                let snip =
                    if evaluated.snippet.is_empty() { chunk_snippet(&chunk.text, &terms) } else { evaluated.snippet };
                (evaluated.label, snip, evaluated.matched_terms)
            } else {
                let loc_label = document
                    .locations
                    .iter()
                    .find(|loc| {
                        let sample: String = chunk.text.chars().take(64).collect();
                        !sample.is_empty() && loc.text.contains(&sample)
                    })
                    .map(|loc| loc.label.clone())
                    .unwrap_or_else(|| "document".to_string());
                let highlighted = make_snippet(&chunk.text, &terms_folded);
                let snip = if highlighted.is_empty() { chunk_snippet(&chunk.text, &terms) } else { highlighted };
                let matched_terms: Vec<String> =
                    terms.iter().filter(|term| chunk.text.to_lowercase().contains(term.as_str())).cloned().collect();
                (loc_label, snip, matched_terms)
            };
        hits.push(VaultSearchHit {
            document_id: document.id.clone(),
            path: document.path.clone(),
            file_name: document.file_name.clone(),
            extension: document.extension.clone(),
            size: document.size,
            modified: document.modified.clone(),
            score,
            match_label,
            snippet,
            matched_terms: matched,
        });
    }

    // When fuzzy search is enabled (or query matched file name / headings not in body chunks),
    // append any remaining documents that match via `evaluate_document`.
    for document in &vault.documents {
        if seen.contains(&document.id) || !doc_matches_filters(document) {
            continue;
        }
        if let Some(evaluated) = evaluate_document(document, request, &terms_raw, &terms_folded) {
            seen.insert(document.id.clone());
            hits.push(VaultSearchHit {
                document_id: document.id.clone(),
                path: document.path.clone(),
                file_name: document.file_name.clone(),
                extension: document.extension.clone(),
                size: document.size,
                modified: document.modified.clone(),
                score: evaluated.score,
                match_label: evaluated.label,
                snippet: evaluated.snippet,
                matched_terms: evaluated.matched_terms,
            });
        }
    }

    let total = hits.len();
    let hits: Vec<VaultSearchHit> = hits.into_iter().skip(request.offset).take(limit).collect();
    VaultSearchResponse {
        hits,
        total,
        took_ms: started.elapsed().as_millis() as u64,
        index_missing: false,
        retrieval_mode: Some(if has_semantic { "hybrid" } else { "keyword" }.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

pub(crate) fn vault_config_dir(app: &AppHandle) -> Result<PathBuf, PdfError> {
    config_dir(app)
}
fn config_dir(app: &AppHandle) -> Result<PathBuf, PdfError> {
    app.path()
        .app_config_dir()
        .map_err(|error| PdfError::Internal(format!("Could not locate the app data directory: {error}")))
}

async fn run_blocking<T, F>(work: F) -> Result<T, PdfError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, PdfError> + Send + 'static,
{
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn vault_status(app: AppHandle) -> Result<VaultStatus, PdfError> {
    let root = config_dir(&app)?;
    Ok(vault_status_at(&root))
}

/// Saves the folder selection and the indexing switches.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn vault_configure(app: AppHandle, config: VaultConfig) -> Result<VaultConfig, PdfError> {
    let root = config_dir(&app)?;
    save_config(&root, &config)
}

/// Scans the configured folders. When `request.folders` is present, those
/// user-selected folders are added to the saved configuration first; folders
/// outside the saved configuration are never walked.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_scan(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    request: VaultScanRequest,
) -> Result<VaultStatus, PdfError> {
    let job_id = "vault-scan".to_string();
    let (cancel, mut job_guard) = registry.register_managed(&job_id);
    let app_for_work = app.clone();
    let job_for_work = job_id.clone();
    let result = run_blocking(move || {
        let root = config_dir(&app_for_work)?;
        if let Some(folders) = &request.folders {
            let mut config = load_config(&root);
            for folder in folders {
                let trimmed = folder.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let key = normalize_path_key(trimmed);
                if !config.folders.iter().any(|existing| normalize_path_key(existing) == key) {
                    config.folders.push(trimmed.to_string());
                }
            }
            save_config(&root, &config)?;
        }
        let config = load_config(&root);
        let mut stored = read_stored_status(&root);
        stored.scanning = true;
        write_stored_status(&root, &stored)?;
        emit_progress(&app_for_work, &job_for_work, &ProgressEvent::new("scan", 0, 1));
        let outcome = scan_folders(&root, &config, &request, &cancel);
        stored.scanning = false;
        if !outcome.cancelled {
            stored.last_scan = Some(outcome.index.updated_at.clone());
        }
        write_stored_status(&root, &stored)?;
        emit_progress(&app_for_work, &job_for_work, &ProgressEvent::new("scan", 1, 1));
        if outcome.cancelled {
            return Err(PdfError::Cancelled);
        }
        Ok(VaultStatus {
            indexed: outcome.index.documents.len(),
            folders: config.folders.len() + usize::from(cfg!(target_os = "android")),
            index_bytes: std::fs::metadata(index_path(&root)).map(|metadata| metadata.len()).unwrap_or(0),
            last_scan: stored.last_scan,
            scanning: false,
            warnings: outcome.warnings,
            can_scan_folders: cfg!(not(target_os = "android")),
            can_import_files: true,
        })
    })
    .await;
    if result.is_ok() {
        job_guard.succeed();
    }
    result
}

/// Copies user-picked documents into the app-private vault import directory
/// and reports what was imported and skipped. This is the Android ingestion
/// path (SAF hands out content:// URIs, never browsable paths); on desktop it
/// works too, but folder selection stays the primary model. The command never
/// scans and never touches a folder the user did not pick through the picker;
/// the caller triggers `vault_scan` afterwards.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_import_files(app: AppHandle, paths: Vec<String>) -> Result<VaultImportReport, PdfError> {
    let root = config_dir(&app)?;
    run_blocking(move || Ok(import_files(&root, &paths))).await
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_search(app: AppHandle, request: VaultSearchRequest) -> Result<VaultSearchResponse, PdfError> {
    let root = config_dir(&app)?;
    run_blocking(move || Ok(search_at(&root, &request))).await
}

/// The embedding model and whether the configured provider supports embeddings.
pub(crate) fn hybrid_search_settings(app: &AppHandle) -> (String, bool, Option<aicore::DeepSeekClient>) {
    hybrid_settings(app)
}
fn hybrid_settings(app: &AppHandle) -> (String, bool, Option<aicore::DeepSeekClient>) {
    match crate::ai::build_config(app) {
        Ok(config) => {
            let enabled =
                aicore::ProviderCapabilities::for_kind(config.provider).embeddings || config.embedding_model.is_some();
            let model = config.embedding_model.clone().unwrap_or_else(|| "nomic-embed-text".to_string());
            let client = aicore::DeepSeekClient::new(config).ok();
            (model, enabled, client)
        }
        Err(_) => (String::new(), false, None),
    }
}

/// Result of `vault_index_build`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct VaultIndexReport {
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub documents: usize,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub chunks: usize,
    /// Chunks embedded in this run.
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub embedded: usize,
    /// Vectors already cached (unchanged chunks).
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub reused: usize,
    pub cancelled: bool,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub took_ms: u64,
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_search_hybrid(app: AppHandle, request: VaultSearchRequest) -> Result<VaultSearchResponse, PdfError> {
    let root = config_dir(&app)?;
    let (model, enabled, client) = hybrid_settings(&app);
    let mut query_vector: Option<Vec<f32>> = None;
    if request.embedding_consent && enabled && !request.query.trim().is_empty() {
        if let Some(client) = &client {
            if let Ok(vector) = client.embed(request.query.trim()).await {
                query_vector = Some(vector);
            }
        }
    }
    let root_clone = root.clone();
    let request_clone = request.clone();
    let model_clone = model.clone();
    run_blocking(move || Ok(hybrid_search_at(&root_clone, &request_clone, &model_clone, query_vector.as_deref()))).await
}

/// Embeds the pending vault chunks into the persistent vector store. Requests
/// are grouped in small batches with a progress event between them, and the
/// job can be cancelled; an unchanged chunk is never re-embedded.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_index_build(
    app: AppHandle,
    registry: State<'_, JobRegistry>,
    consent: Option<bool>,
) -> Result<VaultIndexReport, PdfError> {
    // Embedding text sends it to the provider, so consent is required.
    if !consent.unwrap_or(false) {
        return Err(PdfError::InvalidInput("Consent is required before embedding document text.".into()));
    }
    let job_id = "vault-index".to_string();
    let (cancel, mut job_guard) = registry.register_managed(&job_id);
    let root = config_dir(&app)?;
    let (model, enabled, client) = hybrid_settings(&app);
    let started = Instant::now();

    let root_for_load = root.clone();
    let model_for_load = model.clone();
    let mut index = run_blocking(move || Ok(ensure_search_index(&root_for_load, &model_for_load, None))).await?;
    let documents = {
        let (vault, _) = load_index(&root);
        vault.documents.len()
    };
    let reused = index.vectors.keys.len();
    let pending = if enabled { index.pending(&model) } else { Vec::new() };
    let total = pending.len();
    let mut embedded = 0usize;
    let mut cancelled = false;

    if enabled {
        if let Some(client) = client {
            emit_progress(&app, &job_id, &ProgressEvent::new("index", 0, total as u64));
            // One request per batch (OpenAI-compatible providers take many inputs).
            for batch in pending.chunks(aicore::EMBED_BATCH) {
                if cancel.is_cancelled() {
                    cancelled = true;
                    break;
                }
                let texts: Vec<&str> = batch.iter().map(|(_, _, text)| text.as_str()).collect();
                // A provider error stops the run but keeps what is cached.
                let Ok(vectors) = client.embed_batch(&texts).await else { break };
                for ((key, chunk_index, _), vector) in batch.iter().zip(&vectors) {
                    index.set_embedding(key, *chunk_index, vector);
                    embedded += 1;
                }
                emit_progress(&app, &job_id, &ProgressEvent::new("index", embedded as u64, total as u64));
            }
        }
    }

    let root_for_save = root.clone();
    let chunk_count = index.chunks.len();
    run_blocking(move || index.save(&VaultSearchIndex::directory(&root_for_save)).map_err(PdfError::from_io)).await?;

    if !cancelled {
        job_guard.succeed();
    }

    Ok(VaultIndexReport {
        documents,
        chunks: chunk_count,
        embedded,
        reused,
        cancelled,
        took_ms: started.elapsed().as_millis() as u64,
    })
}

/// Full cached text of one indexed document (for preview panes).
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn vault_document_text(app: AppHandle, id: String) -> Result<String, PdfError> {
    let root = config_dir(&app)?;
    run_blocking(move || {
        let safe = sanitize_id(&id)?;
        let path = docs_dir(&root).join(format!("{safe}.txt"));
        if path.exists() {
            return std::fs::read_to_string(&path).map_err(PdfError::from_io);
        }
        let (index, _) = load_index(&root);
        index
            .documents
            .iter()
            .find(|document| document.id == safe)
            .map(|document| document.text.clone())
            .ok_or_else(|| PdfError::NotFound(format!("vault document {safe}")))
    })
    .await
}

/// Forgets the index and the extraction cache; the folder selection stays.
/// `delete_imports` also removes the app-private copies imported on Android.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn vault_clear(app: AppHandle, delete_imports: Option<bool>) -> Result<VaultStatus, PdfError> {
    let root = config_dir(&app)?;
    clear_vault_at(&root, delete_imports.unwrap_or(false))?;
    Ok(vault_status_at(&root))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "vault_tests_core.rs"]
mod tests_core;
#[cfg(test)]
#[path = "vault_tests_import.rs"]
mod tests_import;
#[cfg(test)]
#[path = "vault_tests_scan.rs"]
mod tests_scan;
