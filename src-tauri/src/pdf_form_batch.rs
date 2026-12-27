//! Batch AcroForm PDF fill command (`CSV -> ZIP` using `officecore::zip::ZipWriter`).

use crate::commands::OutputSpec;
use pdfcore::error::PdfError;
use pdfcore::forms_batch::{fill_form_batch_entries, BatchFormOptions, BatchFormReport, BatchFormRow};

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFormFillRequest {
    pub input: String,
    pub output: OutputSpec,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub rows: Vec<BatchFormRow>,
    #[serde(default)]
    pub options: BatchFormOptions,
}

/// Fills an AcroForm PDF template once per row and writes all generated PDFs into a single `.zip`.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_fill_form_batch(request: BatchFormFillRequest) -> Result<BatchFormReport, PdfError> {
    tokio::task::spawn_blocking(move || {
        let input = crate::paths::input_file(&request.input)?;
        let template_bytes = if let Some(pw) = request.password.as_deref().filter(|s| !s.is_empty()) {
            let mut doc = pdfcore::docutil::load_document(input.as_path(), Some(pw))?;
            let mut out = Vec::new();
            doc.save_to(&mut out).map_err(PdfError::from_io)?;
            out
        } else {
            std::fs::read(input.as_path()).map_err(PdfError::from_io)?
        };
        let (output, policy) = request.output.resolve()?;
        let target = pdfcore::docutil::resolve_output_path(&output, policy)?;
        let (entries, mut report) = fill_form_batch_entries(&template_bytes, &request.rows, &request.options)?;
        let mut writer = officecore::zip::ZipWriter::new();
        for (name, bytes) in entries {
            writer.add(&name, &bytes);
        }
        let zip_bytes = writer.finish();
        pdfcore::docutil::write_bytes_atomic(&target, &zip_bytes)?;
        report.output_path = target.display().to_string();
        Ok(report)
    })
    .await
    .map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}
