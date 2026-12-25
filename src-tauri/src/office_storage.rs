//! Local store, version history, and crash recovery commands extracted from `office.rs`.

use crate::office::{extension, payload, timestamp, OfficeErrorPayload};
use officecore::error::OfficeError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

// ---------------------------------------------------------------------------
// Stores (notes, planner, data, draw, autosave, recovery, history, favourites)
// ---------------------------------------------------------------------------

pub(crate) fn sanitize_key(key: &str) -> Result<String, OfficeErrorPayload> {
    let cleaned: String =
        key.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_').take(64).collect();
    if cleaned.is_empty() || cleaned != key {
        return Err(payload(OfficeError::invalid("Invalid store key.")));
    }
    Ok(cleaned)
}

fn config_dir(app: &AppHandle) -> Result<PathBuf, OfficeErrorPayload> {
    app.path()
        .app_config_dir()
        .map_err(|error| payload(OfficeError::internal(format!("Could not locate the app data directory: {error}"))))
}

fn store_path(app: &AppHandle, key: &str) -> Result<PathBuf, OfficeErrorPayload> {
    Ok(config_dir(app)?.join(format!("{key}.json")))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn store_load(app: AppHandle, key: String) -> Result<Value, OfficeErrorPayload> {
    let key = sanitize_key(&key)?;
    let path = store_path(&app, &key)?;
    if !path.exists() {
        return Ok(Value::Null);
    }
    let bytes = officecore::io::read_bytes(&path).map_err(payload)?;
    serde_json::from_slice(&bytes)
        .map_err(|error| payload(OfficeError::corrupt(format!("Stored data is damaged: {error}"))))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn store_save(app: AppHandle, key: String, value: Value) -> Result<(), OfficeErrorPayload> {
    let key = sanitize_key(&key)?;
    let path = store_path(&app, &key)?;
    let bytes = serde_json::to_vec(&value)
        .map_err(|error| payload(OfficeError::internal(format!("Could not encode data: {error}"))))?;
    officecore::io::write_atomic(&path, &bytes).map_err(payload)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn store_clear(app: AppHandle, key: String) -> Result<(), OfficeErrorPayload> {
    let key = sanitize_key(&key)?;
    let path = store_path(&app, &key)?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(|error| payload(OfficeError::from_io(error, &path)))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Version history
// ---------------------------------------------------------------------------

#[path = "office_history.rs"]
mod office_history;
pub use office_history::HistoryEntry;

fn history_dir(app: &AppHandle, document_id: &str) -> Result<PathBuf, OfficeErrorPayload> {
    let id = sanitize_key(document_id)?;
    Ok(config_dir(app)?.join("versions").join(id))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn history_push(
    app: AppHandle,
    document_id: String,
    kind: String,
    title: String,
    model: Value,
) -> Result<HistoryEntry, OfficeErrorPayload> {
    let dir = history_dir(&app, &document_id)?;
    office_history::push_version(&dir, kind, title, &model, office_history::HISTORY_LIMIT, officecore::io::write_atomic)
        .map_err(payload)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn history_list(app: AppHandle, document_id: String) -> Result<Vec<HistoryEntry>, OfficeErrorPayload> {
    let dir = history_dir(&app, &document_id)?;
    Ok(office_history::list_versions(&dir))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn history_load(app: AppHandle, document_id: String, version: u32) -> Result<Value, OfficeErrorPayload> {
    let dir = history_dir(&app, &document_id)?;
    office_history::load_version(&dir, version).map_err(payload)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn history_clear(app: AppHandle, document_id: String) -> Result<(), OfficeErrorPayload> {
    let dir = history_dir(&app, &document_id)?;
    office_history::clear_versions(&dir).map_err(payload)
}

// ---------------------------------------------------------------------------
// Recovery (autosave snapshots)
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryEntry {
    pub document_id: String,
    pub kind: String,
    pub title: String,
    pub path: Option<String>,
    pub saved_at: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub size: u64,
}

fn recovery_dir(app: &AppHandle) -> Result<PathBuf, OfficeErrorPayload> {
    Ok(config_dir(app)?.join("recovery"))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_save(
    app: AppHandle,
    document_id: String,
    kind: String,
    title: String,
    path: Option<String>,
    model: Value,
) -> Result<(), OfficeErrorPayload> {
    let id = sanitize_key(&document_id)?;
    let dir = recovery_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|error| payload(OfficeError::from_io(error, &dir)))?;
    let payload_json = serde_json::json!({
        "documentId": id,
        "kind": kind,
        "title": title,
        "path": path,
        "savedAt": timestamp(),
        "model": model,
    });
    let bytes = serde_json::to_vec(&payload_json)
        .map_err(|error| payload(OfficeError::internal(format!("Could not encode the recovery snapshot: {error}"))))?;
    officecore::io::write_atomic(&dir.join(format!("{id}.json")), &bytes).map_err(payload)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_list(app: AppHandle) -> Result<Vec<RecoveryEntry>, OfficeErrorPayload> {
    let dir = recovery_dir(&app)?;
    let mut entries = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(&dir) else { return Ok(entries) };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if extension(&path) != "json" {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { continue };
        entries.push(RecoveryEntry {
            document_id: value.get("documentId").and_then(Value::as_str).unwrap_or_default().to_string(),
            kind: value.get("kind").and_then(Value::as_str).unwrap_or_default().to_string(),
            title: value.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            path: value.get("path").and_then(Value::as_str).map(str::to_string),
            saved_at: value.get("savedAt").and_then(Value::as_str).unwrap_or_default().to_string(),
            size: bytes.len() as u64,
        });
    }
    entries.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
    Ok(entries)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_load(app: AppHandle, document_id: String) -> Result<Value, OfficeErrorPayload> {
    let id = sanitize_key(&document_id)?;
    let dir = recovery_dir(&app)?;
    let path = dir.join(format!("{id}.json"));
    let bytes = officecore::io::read_bytes(&path).map_err(payload)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|error| payload(OfficeError::corrupt(format!("The recovery snapshot is damaged: {error}"))))?;
    let mut model = value.get("model").cloned().unwrap_or(Value::Null);
    // Images live in the content-addressed blob store; put them back so callers
    // always receive a complete model.
    rehydrate_blobs(&mut model, &dir.join("blobs")).map_err(|error| payload(OfficeError::corrupt(error)))?;
    Ok(model)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_discard(app: AppHandle, document_id: String) -> Result<(), OfficeErrorPayload> {
    let id = sanitize_key(&document_id)?;
    let path = recovery_dir(&app)?.join(format!("{id}.json"));
    if path.exists() {
        std::fs::remove_file(&path).map_err(|error| payload(OfficeError::from_io(error, &path)))?;
    }
    Ok(())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_discard_all(app: AppHandle) -> Result<(), OfficeErrorPayload> {
    let dir = recovery_dir(&app)?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|error| payload(OfficeError::from_io(error, &dir)))?;
    }
    Ok(())
}

/// A blob reference is a hex digest; anything else must never reach a join.
pub(crate) fn sanitize_blob_hash(hash: &str) -> Result<String, OfficeErrorPayload> {
    if hash.is_empty() || hash.len() > 64 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(payload(OfficeError::invalid("Invalid image blob reference.")));
    }
    Ok(hash.to_ascii_lowercase())
}

/// Autosave that stores images separately. `model` already has each image's
/// `dataBase64` replaced by a `blobRef` digest; `blobs` carries only the blobs
/// the session has not sent yet, so an autosave of a document with unchanged
/// images moves no image data over IPC at all.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_save_blobs(
    app: AppHandle,
    document_id: String,
    kind: String,
    title: String,
    path: Option<String>,
    model: Value,
    blobs: std::collections::HashMap<String, String>,
) -> Result<(), OfficeErrorPayload> {
    let id = sanitize_key(&document_id)?;
    let dir = recovery_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|error| payload(OfficeError::from_io(error, &dir)))?;
    if !blobs.is_empty() {
        let blob_dir = dir.join("blobs");
        std::fs::create_dir_all(&blob_dir).map_err(|error| payload(OfficeError::from_io(error, &blob_dir)))?;
        for (hash, data) in &blobs {
            let name = sanitize_blob_hash(hash)?;
            let target = blob_dir.join(&name);
            // Content-addressed: an existing blob is identical, so skip the write.
            if !target.exists() {
                std::fs::write(&target, data.as_bytes())
                    .map_err(|error| payload(OfficeError::from_io(error, &target)))?;
            }
        }
    }
    let payload_json = serde_json::json!({
        "documentId": id,
        "kind": kind,
        "title": title,
        "path": path,
        "savedAt": timestamp(),
        "model": model,
    });
    let bytes = serde_json::to_vec(&payload_json)
        .map_err(|error| payload(OfficeError::internal(format!("Could not encode the recovery snapshot: {error}"))))?;
    officecore::io::write_atomic(&dir.join(format!("{id}.json")), &bytes).map_err(payload)
}

/// Restores `dataBase64` from `blobRef` in place. A missing blob is a hard
/// error: dropping an image silently would be data loss.
pub(crate) fn rehydrate_blobs(value: &mut Value, blobs: &Path) -> Result<(), String> {
    match value {
        Value::Array(items) => {
            for item in items {
                rehydrate_blobs(item, blobs)?;
            }
        }
        Value::Object(map) => {
            let reference = map.get("blobRef").and_then(Value::as_str).map(str::to_string);
            for (_, child) in map.iter_mut() {
                rehydrate_blobs(child, blobs)?;
            }
            if let Some(reference) = reference {
                let name =
                    sanitize_blob_hash(&reference).map_err(|_| format!("Invalid blob reference: {reference}"))?;
                let path = blobs.join(&name);
                let bytes = std::fs::read(&path).map_err(|_| {
                    format!("The recovery snapshot references an image that is no longer stored ({reference}).")
                })?;
                let data =
                    String::from_utf8(bytes).map_err(|_| format!("The stored image {reference} is not valid text."))?;
                map.remove("blobRef");
                map.insert("dataBase64".to_string(), Value::String(data));
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn collect_blob_refs(value: &Value, out: &mut std::collections::HashSet<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_blob_refs(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(reference) = map.get("blobRef").and_then(Value::as_str) {
                out.insert(reference.to_ascii_lowercase());
            }
            for (_, child) in map {
                collect_blob_refs(child, out);
            }
        }
        _ => {}
    }
}

/// Deletes blobs no snapshot references any more (one blob can back many
/// snapshots, so this is a mark-and-sweep, never a per-snapshot delete).
/// Returns how many files were removed.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn recovery_gc_blobs(app: AppHandle) -> Result<u64, OfficeErrorPayload> {
    let dir = recovery_dir(&app)?;
    let blob_dir = dir.join("blobs");
    if !blob_dir.exists() {
        return Ok(0);
    }
    let mut referenced = std::collections::HashSet::new();
    if let Ok(read_dir) = std::fs::read_dir(&dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if extension(&path) != "json" {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { continue };
            if let Some(model) = value.get("model") {
                collect_blob_refs(model, &mut referenced);
            }
        }
    }
    let mut removed = 0u64;
    if let Ok(read_dir) = std::fs::read_dir(&blob_dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
            if !referenced.contains(&name) && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}
