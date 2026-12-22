//! Embedded file attachments manager (`/Names /EmbeddedFiles`, `/Catalog /AF`).
//!
//! Supports listing (including recursive `/Kids` name trees), extracting
//! (with Flate decompression), embedding (with `/UF`, `/F`, `/AFRelationship`,
//! `/Params /Size`, and `/Catalog /AF` entry for PDF/A-3b ISO 19005-3), and
//! removing embedded files from PDFs.

use std::path::Path;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};

use crate::docutil;
use crate::error::{PdfError, PdfResult};

/// Maximum depth when walking `/Kids` arrays in a PDF name tree.
const MAX_TREE_DEPTH: usize = 32;

/// Metadata for one embedded file inside `/Names /EmbeddedFiles`.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedFileInfo {
    pub name: String,
    pub mime_type: String,
    pub description: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub size_bytes: u64,
    pub relationship: String,
}

/// Request payload for embedding a file inside a PDF document.
#[derive(Debug, Clone)]
pub struct EmbedFileRequest {
    pub name: String,
    pub mime_type: String,
    pub description: String,
    pub relationship: String,
    pub data: Vec<u8>,
}

/// Decodes PDF `#XX` hex escapes in a `/Subtype` name (e.g. `application#2Fxml` -> `application/xml`).
pub fn decode_pdf_name_mime(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'#' && i + 2 < raw.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(raw[i + 1]), hex_nibble(raw[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Normalizes an `/AFRelationship` value to ISO 19005-3 allowed names.
pub fn normalize_relationship(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        "alternative" => "Alternative",
        "data" => "Data",
        "source" => "Source",
        "supplement" => "Supplement",
        _ => "Unspecified",
    }
}

fn sanitize_attachment_name(name: &str) -> PdfResult<String> {
    let trimmed = name.trim();
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err(PdfError::InvalidInput("Attachment file name cannot be empty.".into()));
    }
    Ok(base.to_string())
}

fn deref_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

fn deref_stream<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Stream> {
    match obj {
        Object::Stream(s) => Some(s),
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| o.as_stream().ok()),
        _ => None,
    }
}

fn embedded_files_root(doc: &Document) -> Option<&Dictionary> {
    let catalog = doc.catalog().ok()?;
    let names = deref_dict(doc, catalog.get(b"Names").ok()?)?;
    deref_dict(doc, names.get(b"EmbeddedFiles").ok()?)
}

fn collect_tree_entries(
    doc: &Document,
    node: &Dictionary,
    depth: usize,
    out: &mut Vec<(String, ObjectId, Dictionary)>,
) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    if let Some(arr) = node.get(b"Names").ok().and_then(|o| match o {
        Object::Array(a) => Some(a),
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|r| r.as_array().ok()),
        _ => None,
    }) {
        for pair in arr.chunks(2) {
            let [key_obj, val_obj] = pair else { continue };
            let key_text = docutil::pdf_text_value(key_obj).unwrap_or_else(|| {
                key_obj.as_str().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default()
            });
            let (fs_id, fs_dict) = match val_obj {
                Object::Reference(id) => match doc.get_dictionary(*id) {
                    Ok(dict) => (*id, dict.clone()),
                    Err(_) => continue,
                },
                Object::Dictionary(dict) => ((0, 0), dict.clone()),
                _ => continue,
            };
            out.push((key_text, fs_id, fs_dict));
        }
    }
    if let Some(kids) = node.get(b"Kids").ok().and_then(|o| match o {
        Object::Array(a) => Some(a),
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|r| r.as_array().ok()),
        _ => None,
    }) {
        for kid in kids {
            if let Some(kid_dict) = deref_dict(doc, kid) {
                collect_tree_entries(doc, kid_dict, depth + 1, out);
            }
        }
    }
}

fn filespec_display_name(key_name: &str, fs: &Dictionary) -> String {
    fs.get(b"UF")
        .ok()
        .and_then(docutil::pdf_text_value)
        .filter(|s| !s.is_empty())
        .or_else(|| fs.get(b"F").ok().and_then(docutil::pdf_text_value).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| key_name.to_string())
}

fn filespec_stream<'a>(doc: &'a Document, fs: &'a Dictionary) -> Option<(ObjectId, &'a Stream)> {
    let ef = deref_dict(doc, fs.get(b"EF").ok()?)?;
    let obj = ef.get(b"UF").ok().or_else(|| ef.get(b"F").ok())?;
    let stream_id = obj.as_reference().ok().unwrap_or((0, 0));
    let stream = deref_stream(doc, obj)?;
    Some((stream_id, stream))
}

fn info_from_filespec(doc: &Document, key_name: &str, fs: &Dictionary) -> EmbeddedFileInfo {
    let name = filespec_display_name(key_name, fs);
    let description = fs.get(b"Desc").ok().and_then(docutil::pdf_text_value).unwrap_or_default();
    let relationship = fs
        .get(b"AFRelationship")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_else(|| "Unspecified".to_string());

    let (mime_type, size_bytes) = if let Some((_, stream)) = filespec_stream(doc, fs) {
        let mime = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .map(decode_pdf_name_mime)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string());
        let param_size = deref_dict(doc, stream.dict.get(b"Params").ok().unwrap_or(&Object::Null))
            .and_then(|p| p.get(b"Size").ok())
            .and_then(|o| o.as_i64().ok())
            .filter(|s| *s >= 0)
            .map(|s| s as u64);
        let size = param_size
            .or_else(|| stream.decompressed_content().ok().map(|v| v.len() as u64))
            .unwrap_or(stream.content.len() as u64);
        (mime, size)
    } else {
        ("application/octet-stream".to_string(), 0)
    };

    EmbeddedFileInfo { name, mime_type, description, size_bytes, relationship }
}

/// Lists all embedded file attachments in a loaded PDF document.
pub fn list_embedded_files(doc: &Document) -> Vec<EmbeddedFileInfo> {
    let Some(root) = embedded_files_root(doc) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    collect_tree_entries(doc, root, 0, &mut entries);
    entries.into_iter().map(|(key, _, fs)| info_from_filespec(doc, &key, &fs)).collect()
}

/// Lists all embedded file attachments in the PDF at `path`.
pub fn list_embedded_files_path(path: &Path, password: Option<&str>) -> PdfResult<Vec<EmbeddedFileInfo>> {
    let doc = docutil::load_document(path, password)?;
    Ok(list_embedded_files(&doc))
}

/// Reads the decompressed bytes of the embedded file matching `name`.
pub fn read_embedded_file(doc: &Document, name: &str) -> PdfResult<Vec<u8>> {
    let Some(root) = embedded_files_root(doc) else {
        return Err(PdfError::InvalidInput(format!("Embedded file not found: {name}")));
    };
    let mut entries = Vec::new();
    collect_tree_entries(doc, root, 0, &mut entries);
    for (key, _, fs) in entries {
        let display = filespec_display_name(&key, &fs);
        if display == name || key == name {
            if let Some((_, stream)) = filespec_stream(doc, &fs) {
                return Ok(stream.decompressed_content().unwrap_or_else(|_| stream.content.clone()));
            }
        }
    }
    Err(PdfError::InvalidInput(format!("Embedded file not found: {name}")))
}

/// Reads the decompressed bytes of the embedded file `name` from the PDF at `path`.
pub fn read_embedded_file_path(path: &Path, name: &str, password: Option<&str>) -> PdfResult<Vec<u8>> {
    let doc = docutil::load_document(path, password)?;
    read_embedded_file(&doc, name)
}

fn catalog_id(doc: &Document) -> PdfResult<ObjectId> {
    doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(|err| PdfError::InvalidPdf(format!("{err}")))
}

fn collect_af_refs(doc: &Document, catalog: &Dictionary) -> Vec<Object> {
    match catalog.get(b"AF") {
        Ok(Object::Array(arr)) => arr.clone(),
        Ok(Object::Reference(id)) => {
            doc.get_object(*id).ok().and_then(|o| o.as_array().ok()).cloned().unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

fn partition_entries(doc: &Document, name: &str, remove_streams: bool) -> (Vec<(String, Object)>, Vec<ObjectId>) {
    let mut existing = Vec::new();
    if let Some(root) = embedded_files_root(doc) {
        collect_tree_entries(doc, root, 0, &mut existing);
    }
    let mut kept = Vec::new();
    let mut removed_ids = Vec::new();
    for (key, fs_id, fs_dict) in existing {
        if filespec_display_name(&key, &fs_dict) == name || key == name {
            if fs_id != (0, 0) {
                removed_ids.push(fs_id);
            }
            if remove_streams {
                if let Some((sid, _)) = filespec_stream(doc, &fs_dict) {
                    if sid != (0, 0) {
                        removed_ids.push(sid);
                    }
                }
            }
        } else {
            let val = if fs_id != (0, 0) { Object::Reference(fs_id) } else { Object::Dictionary(fs_dict) };
            kept.push((key, val));
        }
    }
    (kept, removed_ids)
}

fn write_names_and_af(
    doc: &mut Document,
    mut kept: Vec<(String, Object)>,
    removed_ids: &[ObjectId],
    add_af: Option<ObjectId>,
) -> PdfResult<()> {
    let cat_id = catalog_id(doc)?;
    let (mut names_dict, mut af_arr) = {
        let cat = doc.get_dictionary(cat_id).map_err(|err| PdfError::InvalidPdf(format!("{err}")))?;
        let names = cat.get(b"Names").ok().and_then(|o| deref_dict(doc, o)).cloned().unwrap_or_default();
        (names, collect_af_refs(doc, cat))
    };

    if kept.is_empty() {
        names_dict.remove(b"EmbeddedFiles");
    } else {
        kept.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        let mut pairs = Vec::with_capacity(kept.len() * 2);
        for (k, v) in kept {
            pairs.push(Object::String(k.into_bytes(), StringFormat::Literal));
            pairs.push(v);
        }
        names_dict.set("EmbeddedFiles", Object::Dictionary(dictionary! { "Names" => Object::Array(pairs) }));
    }
    af_arr.retain(|obj| !matches!(obj, Object::Reference(id) if removed_ids.contains(id)));
    if let Some(id) = add_af {
        af_arr.push(Object::Reference(id));
    }

    let cat = doc.get_dictionary_mut(cat_id).map_err(|err| PdfError::InvalidPdf(format!("{err}")))?;
    if names_dict.is_empty() {
        cat.remove(b"Names");
    } else {
        cat.set("Names", Object::Dictionary(names_dict));
    }
    if af_arr.is_empty() {
        cat.remove(b"AF");
    } else {
        cat.set("AF", Object::Array(af_arr));
    }
    Ok(())
}

/// Embeds a file into `doc` under `/Catalog /Names /EmbeddedFiles` and `/Catalog /AF`.
/// Replaces any existing entry with the same name.
pub fn embed_file_in_document(doc: &mut Document, req: &EmbedFileRequest) -> PdfResult<()> {
    let name = sanitize_attachment_name(&req.name)?;
    let relationship = normalize_relationship(&req.relationship);
    let mime = if req.mime_type.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        req.mime_type.trim().to_string()
    };
    let stream_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "EmbeddedFile",
            "Subtype" => Object::Name(mime.into_bytes()),
            "Params" => dictionary! { "Size" => req.data.len() as i64 },
        },
        req.data.clone(),
    ));
    let mut fs_dict = dictionary! {
        "Type" => "Filespec",
        "F" => Object::String(name.as_bytes().to_vec(), StringFormat::Literal),
        "UF" => Object::String(name.as_bytes().to_vec(), StringFormat::Literal),
        "AFRelationship" => Object::Name(relationship.as_bytes().to_vec()),
        "EF" => dictionary! { "F" => Object::Reference(stream_id), "UF" => Object::Reference(stream_id) },
    };
    if !req.description.trim().is_empty() {
        fs_dict.set("Desc", Object::String(req.description.trim().as_bytes().to_vec(), StringFormat::Literal));
    }
    let filespec_id = doc.add_object(fs_dict);
    let (mut kept, replaced_ids) = partition_entries(doc, &name, false);
    kept.push((name, Object::Reference(filespec_id)));
    write_names_and_af(doc, kept, &replaced_ids, Some(filespec_id))
}

/// Embeds `req` into the PDF at `input` and saves the result to `output`.
pub fn embed_file_path(input: &Path, output: &Path, req: &EmbedFileRequest) -> PdfResult<Vec<EmbeddedFileInfo>> {
    let mut doc = docutil::load_document(input, None)?;
    embed_file_in_document(&mut doc, req)?;
    docutil::save_document(&mut doc, output, true)?;
    Ok(list_embedded_files(&doc))
}

/// Removes the embedded file matching `name` from the PDF at `input`, writing to `output`.
pub fn remove_embedded_file_path(input: &Path, output: &Path, name: &str) -> PdfResult<Vec<EmbeddedFileInfo>> {
    let mut doc = docutil::load_document(input, None)?;
    let (kept, removed_ids) = partition_entries(&doc, name, true);
    write_names_and_af(&mut doc, kept, &removed_ids, None)?;
    for id in removed_ids {
        doc.objects.remove(&id);
    }
    docutil::save_document(&mut doc, output, true)?;
    Ok(list_embedded_files(&doc))
}

#[cfg(test)]
#[path = "embedded_files_tests.rs"]
mod tests;
