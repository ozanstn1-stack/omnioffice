//! Tauri IPC commands for the PDF embedded attachments manager.

use pdfcore::embedded_files::{
    embed_file_path, list_embedded_files_path, read_embedded_file_path, remove_embedded_file_path, EmbedFileRequest,
    EmbeddedFileInfo,
};
use pdfcore::error::PdfError;

const MAX_ATTACHMENT_BYTES: u64 = 50 * 1024 * 1024;

pub(crate) fn guess_mime_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "xml" => "text/xml",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        _ => "application/octet-stream",
    }
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_list_attachments(path: String, password: Option<String>) -> Result<Vec<EmbeddedFileInfo>, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = crate::paths::input_file(&path)?.into_path_buf();
        list_embedded_files_path(&src, password.as_deref())
    })
    .await
    .map_err(|e| PdfError::Internal(format!("worker thread failed: {e}")))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_extract_attachment(
    path: String,
    name: String,
    output: String,
    password: Option<String>,
) -> Result<String, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = crate::paths::input_file(&path)?.into_path_buf();
        let target = crate::paths::output_file(&output)?.into_path_buf();
        let bytes = read_embedded_file_path(&src, &name, password.as_deref())?;
        officecore::io::write_atomic(&target, &bytes).map_err(|e| PdfError::Internal(e.to_string()))?;
        Ok(target.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| PdfError::Internal(format!("worker thread failed: {e}")))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_embed_attachment(
    input: String,
    attachment_path: String,
    output: String,
    description: Option<String>,
    relationship: Option<String>,
) -> Result<Vec<EmbeddedFileInfo>, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = crate::paths::input_file(&input)?.into_path_buf();
        let att = crate::paths::input_file(&attachment_path)?.into_path_buf();
        let target = crate::paths::output_file(&output)?.into_path_buf();
        let data = crate::paths::read_input_file(&att.to_string_lossy(), MAX_ATTACHMENT_BYTES)?;
        let name = att.file_name().and_then(|n| n.to_str()).unwrap_or("attachment.bin").to_string();
        let mime_type = guess_mime_type(&name).to_string();
        embed_file_path(
            &src,
            &target,
            &EmbedFileRequest {
                name,
                mime_type,
                description: description.unwrap_or_default(),
                relationship: relationship.unwrap_or_else(|| "Data".to_string()),
                data,
            },
        )
    })
    .await
    .map_err(|e| PdfError::Internal(format!("worker thread failed: {e}")))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_remove_attachment(
    input: String,
    name: String,
    output: String,
) -> Result<Vec<EmbeddedFileInfo>, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = crate::paths::input_file(&input)?.into_path_buf();
        let target = crate::paths::output_file(&output)?.into_path_buf();
        remove_embedded_file_path(&src, &target, &name)
    })
    .await
    .map_err(|e| PdfError::Internal(format!("worker thread failed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guess_mime_maps_common_attachment_types() {
        assert_eq!(guess_mime_type("fatura.XML"), "text/xml");
        assert_eq!(guess_mime_type("rapor.pdf"), "application/pdf");
        assert_eq!(guess_mime_type("tablo.xlsx"), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
        assert_eq!(guess_mime_type("veri.unknownext"), "application/octet-stream");
    }
}
