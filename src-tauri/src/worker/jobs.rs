//! Worker job execution and cross-process error decoding.
//!
//! Each parser job serializes its output as JSON on stdout; errors cross the
//! process boundary as their `Display` strings on stderr and are reconstructed
//! into [`PdfError`] variants by [`decode_pdf_error`].

use super::Job;
use pdfcore::error::PdfError;

/// Runs `job` and returns its JSON result. This is what the worker process
/// executes; [`super::run_json_or_local`] also uses it as the in-process
/// fallback.
pub fn execute(job: &Job) -> Result<String, String> {
    match job {
        Job::OfficeOpen { path } => {
            let document = crate::office::open_path(path).map_err(|error| error.to_string())?;
            to_json(&document)
        }
        Job::InvoiceOpen { path } => {
            let document = crate::office::invoice_document(path).map_err(|error| error.to_string())?;
            to_json(&document)
        }
        Job::InvoicePackage { path } => {
            let documents = crate::office::invoice_package(path).map_err(|error| error.to_string())?;
            to_json(&documents)
        }
        Job::EmlOpen { path } => {
            let message = crate::office::eml_message(path).map_err(|error| error.to_string())?;
            to_json(&message)
        }
        Job::PdfInfo { path } => {
            let info = pdfcore::info::pdf_info(path, None).map_err(|error| error.to_string())?;
            to_json(&info)
        }
        Job::PdfPageText { path, page } => {
            let text = pdfcore::render::extract_page_text(path, None, *page).map_err(|error| error.to_string())?;
            to_json(&text)
        }
        Job::PdfPageImage { path, page, max_width, dpi, jpeg_quality } => {
            let thumb =
                crate::commands::render_page_image_sync(path, None, *page, *max_width, *dpi as f32, *jpeg_quality)
                    .map_err(|error| error.to_string())?;
            to_json(&thumb)
        }
        Job::PdfListAnnotations { path } => {
            let list = pdfcore::annotate::list_annotations_in_file(path, None).map_err(|error| error.to_string())?;
            to_json(&list)
        }
        Job::PdfInspect { path } => {
            let report = pdfcore::inspect::inspect_document(path, None).map_err(|error| error.to_string())?;
            to_json(&report)
        }
        Job::PdfListFormFields { path } => {
            let fields = pdfcore::forms::list_fields_in_file(path, None).map_err(|error| error.to_string())?;
            to_json(&fields)
        }
        Job::PdfListObjects { path } => {
            let objects = pdfcore::forms::list_page_objects_in_file(path, None).map_err(|error| error.to_string())?;
            to_json(&objects)
        }
        Job::PdfListTextRuns { path } => {
            let runs = pdfcore::content::list_text_runs_in_file(path, None).map_err(|error| error.to_string())?;
            to_json(&runs)
        }
        Job::PdfReaderTextRuns { path } => {
            let runs = pdfcore::reader_text::list_reader_text_runs(path, None).map_err(|error| error.to_string())?;
            to_json(&runs)
        }
        Job::PdfaValidate { path, level } => {
            let parsed = pdfcore::pdfa::PdfaLevel::parse(level).map_err(|error| error.to_string())?;
            let report = pdfcore::pdfa::validate_pdfa(path, parsed).map_err(|error| error.to_string())?;
            to_json(&report)
        }
        Job::PdfPageTile { path, page, scale_bits, x, y, width, height, jpeg_quality } => {
            let scale = f32::from_bits(*scale_bits);
            let region = pdfcore::render::PixelRegion { x: *x, y: *y, width: *width, height: *height };
            let rendered = pdfcore::render::render_page_region(path, None, *page, scale, region)
                .map_err(|error| error.to_string())?;
            let (format, quality) = match jpeg_quality {
                Some(q) => (Some("jpeg"), Some(*q)),
                None => (None, None),
            };
            let thumb =
                crate::commands::preview_data_url(&rendered, format, quality).map_err(|error| error.to_string())?;
            to_json(&thumb)
        }
        Job::PdfVerifySignatures { path } => {
            let meta = std::fs::metadata(path).map_err(|error| PdfError::from_io(error).to_string())?;
            if meta.len() > 2u64 * 1024 * 1024 * 1024 {
                return Err(PdfError::InvalidInput("file exceeds 2 GiB verification limit".into()).to_string());
            }
            let bytes = std::fs::read(path).map_err(|error| PdfError::from_io(error).to_string())?;
            let report = if crate::udf_sign::is_udf_path_or_zip(path, &bytes) {
                crate::udf_sign::verify_udf_bytes(&bytes, &[])
            } else {
                pdfcore::sign::verify_signatures(&bytes)
            };
            to_json(&report)
        }
        Job::PdfDetectSensitive { path, page } => {
            let cancel = pdfcore::progress::CancelToken::new();
            let (pages, _) = pdfcore::textbox::page_chars(path, None, &[*page], 1, &cancel, &|_, _| {})
                .map_err(|error| error.to_string())?;
            let chars = pages
                .get(page)
                .ok_or_else(|| PdfError::Internal(format!("page {page} has no extractable text")).to_string())?;
            to_json(&pdfcore::redact::detect_sensitive(chars))
        }
        Job::PdfRecoverLayout { path } => {
            let recovered = pdfcore::pdf2doc::recover_file(path, None).map_err(|error| error.to_string())?;
            to_json(&recovered)
        }
        Job::Repair { input, output } => {
            let cancel = pdfcore::progress::CancelToken::new();
            let silent = |_| ();
            let report =
                pdfcore::repair::repair_pdf(input, output, &silent, &cancel).map_err(|error| error.to_string())?;
            to_json(&report)
        }
    }
}

/// Reconstructs a [`PdfError`] from the worker's stderr message so UI error
/// codes match the in-process call path.
pub fn decode_pdf_error(msg: String) -> PdfError {
    if let Some(rest) = msg.strip_prefix("invalid PDF: ") {
        PdfError::InvalidPdf(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("corrupt PDF: ") {
        PdfError::CorruptPdf(rest.to_string())
    } else if msg == "document is password protected" {
        PdfError::PasswordRequired
    } else if msg == "incorrect password" {
        PdfError::WrongPassword
    } else if let Some(rest) = msg.strip_prefix("file not found: ") {
        PdfError::NotFound(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("permission denied: ") {
        PdfError::PermissionDenied(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("file is in use by another program: ") {
        PdfError::FileLocked(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("output file already exists: ") {
        PdfError::OutputExists(rest.to_string())
    } else if msg == "not enough disk space" {
        PdfError::DiskFull
    } else if msg == "operation cancelled" {
        PdfError::Cancelled
    } else if let Some(rest) = msg.strip_prefix("required engine is not available: ") {
        PdfError::EngineMissing(rest.to_string())
    } else if msg == "OCR engine is not available" {
        PdfError::OcrEngineUnavailable
    } else if let Some(rest) = msg.strip_prefix("unsupported input: ") {
        PdfError::Unsupported(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("invalid input: ") {
        PdfError::InvalidInput(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("invalid image: ") {
        PdfError::InvalidImage(rest.to_string())
    } else if msg == "page selection is out of bounds" {
        PdfError::RangeOutOfBounds
    } else if let Some(rest) = msg.strip_prefix("conversion failed: ") {
        PdfError::ConversionFailed(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("processing failed: ") {
        PdfError::ProcessingFailed(rest.to_string())
    } else if let Some(rest) = msg.strip_prefix("internal error: ") {
        PdfError::Internal(rest.to_string())
    } else {
        PdfError::ProcessingFailed(msg)
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| error.to_string())
}
