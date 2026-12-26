//! Legacy LibreOffice bridge and format conversion commands extracted from `office.rs`.

use crate::office::{
    export_pdf, extension, input_path, is_native, kind_for_extension, open_path, output_path, payload, save_model,
    save_native, save_native_with_metadata, ConvertOptions, NativeUnit, OfficeErrorPayload,
};
use officecore::csvio::{self, CsvOptions};
use officecore::error::OfficeError;
use officecore::model::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Legacy binary formats and the optional LibreOffice bridge
// ---------------------------------------------------------------------------

/// A LibreOffice conversion result that removes its temporary directory when
/// dropped.
pub(crate) struct LibreOfficeConversion {
    pub(crate) path: PathBuf,
    dir: PathBuf,
}

impl Drop for LibreOfficeConversion {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Finds the LibreOffice CLI: the `PDFSAK_SOFFICE` override, `soffice` on
/// PATH, or the standard install locations.
fn soffice_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("PDFSAK_SOFFICE") {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["soffice.exe", "soffice"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for base in [
            r"C:\Program Files\LibreOffice\program\soffice.exe",
            r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
        ] {
            let candidate = PathBuf::from(base);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Converts a legacy binary document with LibreOffice, when one is installed.
/// Hardened invocation: fixed arguments, no shell, no stdin, a 120 s timeout
/// and a private temporary directory that is removed afterwards.
pub(crate) fn try_libreoffice(path: &Path, target: &str) -> Option<LibreOfficeConversion> {
    let exe = soffice_path()?;
    let dir = std::env::temp_dir().join(format!("osak-legacy-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).ok()?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("--headless")
        .arg("--norestore")
        .arg("--convert-to")
        .arg(target)
        .arg("--outdir")
        .arg(&dir)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().ok()?;
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > std::time::Duration::from_secs(120) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_dir_all(&dir);
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(_) => {
                let _ = std::fs::remove_dir_all(&dir);
                return None;
            }
        }
    };
    let produced = dir.join(format!("{}.{}", officecore::io::file_stem(path), target));
    if !status.success() || !produced.is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    Some(LibreOfficeConversion { path: produced, dir })
}

// ---------------------------------------------------------------------------
// Universal conversion
// ---------------------------------------------------------------------------

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionInfo {
    pub input: String,
    pub output: String,
    pub converted: bool,
    pub warnings: Vec<String>,
}

/// Maps a pdfcore failure onto the office payload, keeping the stable
/// password codes the frontend already translates.
pub(crate) fn pdfcore_payload(error: pdfcore::error::PdfError) -> OfficeErrorPayload {
    let code = match &error {
        pdfcore::error::PdfError::PasswordRequired => Some("password_required"),
        pdfcore::error::PdfError::WrongPassword => Some("wrong_password"),
        _ => None,
    };
    match code {
        Some(code) => OfficeErrorPayload { code: code.to_string(), message: error.to_string() },
        None => payload(OfficeError::internal(error.to_string())),
    }
}

/// Maps the layout pdfcore recovered onto the Writer model: headings use the
/// Heading1-3 styles, list items carry their list level, tables become real
/// Word tables, and every page after the first starts with a page break.
fn pdf_layout_to_document(title: &str, recovered: &pdfcore::pdf2doc::RecoveredDocument) -> TextDocument {
    use pdfcore::pdf2doc::{BlockKind, ListKind};

    let mut document = TextDocument { title: title.to_string(), ..Default::default() };
    if let Some(first) = recovered.pages.iter().find(|page| page.width > 0.0 && page.height > 0.0) {
        document.page.width_pt = first.width;
        document.page.height_pt = first.height;
        let (short, long) = (first.width.min(first.height), first.width.max(first.height));
        document.page.size = match (short.round() as i64, long.round() as i64) {
            (595, 842) => "a4",
            (612, 792) => "letter",
            _ => "custom",
        }
        .into();
        document.page.orientation = if first.width > first.height { "landscape" } else { "portrait" }.into();
    }
    document.blocks.clear();
    let mut page_break = false;
    for page in &recovered.pages {
        for (index, block) in page.blocks.iter().enumerate() {
            let starts_page = page_break && index == 0;
            if let BlockKind::Table(layout) = &block.kind {
                if starts_page {
                    // A table cannot carry a page break, so the break becomes
                    // its own block just before the table.
                    document.blocks.push(Block::PageBreak);
                }
                page_break = false;
                document.blocks.push(Block::Table { table: pdf_table_to_model(layout, page.width) });
                continue;
            }
            let mut props = ParaProps::default();
            match &block.kind {
                BlockKind::Paragraph => {}
                BlockKind::Heading(level) => props.style = format!("Heading{}", (*level).clamp(1, 3)),
                BlockKind::ListItem(item) => {
                    let kind = if item.kind == ListKind::Bullet { "bullet" } else { "number" };
                    props.space_after_pt = 2.0;
                    props.list = Some(ListInfo {
                        kind: kind.into(),
                        level: item.level.min(8),
                        start: item.start,
                        marker: item.marker.clone(),
                    });
                }
                // Tables are mapped above.
                BlockKind::Table(_) => {}
            }
            // The break goes on the first block of the page, not into a
            // paragraph of its own that could spill onto an extra page.
            props.page_break_before = starts_page;
            page_break = false;
            let runs = block
                .spans
                .iter()
                .map(|span| Run { text: span.text.clone(), bold: span.bold, italic: span.italic, ..Default::default() })
                .collect();
            document.blocks.push(Block::Paragraph { props, runs });
        }
        // A blank page is skipped, but the next page still starts on a new one.
        page_break = !document.blocks.is_empty();
    }
    if document.blocks.is_empty() {
        document.blocks.push(Block::paragraph(""));
    }
    document
}

/// A recovered table as a Writer table: one paragraph per cell with the
/// recovered styling. Column widths follow the cells' left edges; the last
/// column reaches the page's right margin.
fn pdf_table_to_model(layout: &pdfcore::pdf2doc::TableLayout, page_width: f64) -> TableData {
    let rows = layout
        .rows
        .iter()
        .map(|row| TableRow {
            cells: row
                .iter()
                .map(|cell| TableCell {
                    blocks: vec![Block::Paragraph {
                        props: ParaProps::default(),
                        runs: cell
                            .spans
                            .iter()
                            .map(|span| Run {
                                text: span.text.clone(),
                                bold: span.bold,
                                italic: span.italic,
                                ..Default::default()
                            })
                            .collect(),
                    }],
                    colspan: 1,
                    rowspan: 1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    TableData {
        rows,
        column_widths_pt: pdf_column_widths(layout, page_width),
        borders: true,
        border_color: "#94a3b8".into(),
        align: "left".into(),
    }
}

/// Column widths from the first row's cell starts: each column runs to the
/// next cell's left edge, and the last one to the page's right margin. A
/// minimum keeps a degenerate table legible.
fn pdf_column_widths(layout: &pdfcore::pdf2doc::TableLayout, page_width: f64) -> Vec<f64> {
    let Some(first) = layout.rows.first() else { return Vec::new() };
    let left = first.first().map_or(0.0, |cell| cell.x);
    first
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let width = match first.get(index + 1) {
                Some(next) => next.x - cell.x,
                None => page_width - left - cell.x,
            };
            width.max(12.0)
        })
        .collect()
}

/// The earlier conversion: one paragraph per text line pdfium extracts.
fn pdf_plain_text_document(
    input: &Path,
    title: &str,
    password: Option<&str>,
) -> Result<TextDocument, OfficeErrorPayload> {
    let pages = pdfcore::render::page_geometries(input, password).map_err(pdfcore_payload)?;
    let mut document = TextDocument { title: title.to_string(), ..Default::default() };
    for page in &pages {
        let content = pdfcore::render::extract_page_text(input, password, page.page).map_err(pdfcore_payload)?;
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                document.blocks.push(Block::paragraph(trimmed));
            }
        }
    }
    if document.blocks.is_empty() {
        document.blocks.push(Block::paragraph(""));
    }
    Ok(document)
}

pub fn convert(input: &Path, output: &Path, options: &ConvertOptions) -> Result<ConversionInfo, OfficeErrorPayload> {
    let input_extension = extension(input);
    let output_extension = extension(output);
    let password = options.password.as_deref();
    let mut warnings = Vec::new();

    // 1. PDF input conversions (images, text, Word document)
    if input_extension == "pdf" {
        if matches!(output_extension.as_str(), "jpg" | "jpeg" | "png") {
            let format = match output_extension.as_str() {
                "png" => pdfcore::images::ImageFormat::Png,
                _ => pdfcore::images::ImageFormat::Jpeg,
            };
            let out_dir = output.parent().unwrap_or_else(|| Path::new("."));
            let prefix = officecore::io::file_stem(output);
            let silent = |_| ();
            let cancel = pdfcore::CancelToken::new();
            let result = pdfcore::convert::pdf_to_images(
                input,
                out_dir,
                format,
                150,
                85,
                false,
                &prefix,
                &[],
                pdfcore::docutil::OverwritePolicy::Replace,
                password,
                &silent,
                &cancel,
            )
            .map_err(pdfcore_payload)?;
            return Ok(ConversionInfo {
                input: input.to_string_lossy().to_string(),
                output: result
                    .files
                    .first()
                    .map(|f| f.path.clone())
                    .unwrap_or_else(|| output.to_string_lossy().to_string()),
                converted: true,
                warnings: vec![format!("Extracted {} page(s) to images.", result.files.len())],
            });
        } else if output_extension == "txt" {
            let pages = pdfcore::render::page_geometries(input, password).map_err(pdfcore_payload)?;
            let mut text = String::new();
            for page in &pages {
                let content =
                    pdfcore::render::extract_page_text(input, password, page.page).map_err(pdfcore_payload)?;
                text.push_str(&content);
                text.push_str("\n\n");
            }
            officecore::io::write_atomic(output, text.as_bytes()).map_err(payload)?;
            return Ok(ConversionInfo {
                input: input.to_string_lossy().to_string(),
                output: output.to_string_lossy().to_string(),
                converted: true,
                warnings: vec![],
            });
        } else if output_extension == "docx" {
            use pdfcore::error::PdfError;
            // Layout recovery falls back to plain lines without a text layer, while surfacing password errors.
            let title = officecore::io::file_stem(input);
            let recovered_doc = match password {
                None => {
                    crate::worker::run_json_decoded(&crate::worker::Job::PdfRecoverLayout { path: input.to_path_buf() })
                }
                Some(pw) => pdfcore::pdf2doc::recover_file(input, Some(pw)),
            };
            let recovered = match recovered_doc {
                Ok(found) if found.has_text() => Some(found),
                Ok(_) => None,
                Err(err @ (PdfError::PasswordRequired | PdfError::WrongPassword)) => return Err(pdfcore_payload(err)),
                Err(_) => None,
            };
            let (document, message) = match recovered {
                Some(found) => (
                    pdf_layout_to_document(&title, &found),
                    "Paragraphs, headings, lists, tables and page breaks recovered from the PDF into a Word DOCX document.",
                ),
                None => (
                    pdf_plain_text_document(input, &title, password)?,
                    "Text content extracted from PDF into Word DOCX document.",
                ),
            };
            officecore::docx::write_docx_file(output, &document).map_err(payload)?;
            return Ok(ConversionInfo {
                input: input.to_string_lossy().to_string(),
                output: output.to_string_lossy().to_string(),
                converted: true,
                warnings: vec![message.into()],
            });
        } else if matches!(output_extension.as_str(), "xlsx" | "ods" | "csv" | "oswk") {
            use pdfcore::error::PdfError;
            let title = officecore::io::file_stem(input);
            let recovered_doc = match password {
                None => {
                    crate::worker::run_json_decoded(&crate::worker::Job::PdfRecoverLayout { path: input.to_path_buf() })
                }
                Some(pw) => pdfcore::pdf2doc::recover_file(input, Some(pw)),
            };
            let (wb, tables) = match recovered_doc {
                Ok(found) if found.has_text() => crate::pdf_tables::pdf_layout_to_workbook(&title, &found),
                Ok(_) => {
                    let doc = pdf_plain_text_document(input, &title, password)?;
                    let mut wb = officecore::model::Workbook::new_blank(&title);
                    wb.sheets[0].name = "PDF Text".into();
                    let mut row = 1usize;
                    for block in doc.blocks {
                        if let Block::Paragraph { runs, .. } = block {
                            let line: String = runs.into_iter().map(|r| r.text).collect();
                            if !line.trim().is_empty() {
                                wb.sheets[0].cells.insert(
                                    format!("A{row}"),
                                    officecore::model::Cell {
                                        value: officecore::model::CellValue::Text(line),
                                        ..Default::default()
                                    },
                                );
                                row += 1;
                            }
                        }
                    }
                    wb.sheets[0].row_count = row.saturating_sub(1).max(1) as u32;
                    (wb, 0)
                }
                Err(err @ (PdfError::PasswordRequired | PdfError::WrongPassword)) => return Err(pdfcore_payload(err)),
                Err(err) => return Err(pdfcore_payload(err)),
            };
            match output_extension.as_str() {
                "xlsx" => officecore::xlsx::write_xlsx_file(output, &wb).map_err(payload)?,
                "ods" => {
                    let bytes = officecore::odf::write_ods(&wb).map_err(payload)?;
                    officecore::io::write_atomic(output, &bytes).map_err(payload)?;
                }
                "csv" => {
                    let opts = CsvOptions::default();
                    let bytes = csvio::write_csv(&wb, 0, &opts).map_err(payload)?;
                    officecore::io::write_atomic(output, &bytes).map_err(payload)?;
                }
                _ => {
                    let model = serde_json::to_value(&wb).map_err(|e| payload(OfficeError::internal(e.to_string())))?;
                    save_native_with_metadata("calc", &title, model, output, serde_json::Map::new())?;
                }
            }
            let message = if tables > 0 {
                format!("Extracted {tables} table(s) from the PDF into {output_extension}.")
            } else {
                format!("No structured tables detected; exported PDF text lines into {output_extension}.")
            };
            return Ok(ConversionInfo {
                input: input.to_string_lossy().to_string(),
                output: output.to_string_lossy().to_string(),
                converted: true,
                warnings: vec![message],
            });
        }
    }

    // 2. Image -> PDF conversion
    if matches!(input_extension.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "gif" | "webp" | "tiff" | "tif")
        && output_extension == "pdf"
    {
        let items = vec![pdfcore::images::ImageItem { path: input.to_string_lossy().to_string(), rotation_delta: 0 }];
        let silent = |_| ();
        let cancel = pdfcore::CancelToken::new();
        pdfcore::images::images_to_pdf(
            &items,
            &Default::default(),
            output,
            pdfcore::docutil::OverwritePolicy::Replace,
            &silent,
            &cancel,
        )
        .map_err(|e| payload(OfficeError::internal(e.to_string())))?;
        return Ok(ConversionInfo {
            input: input.to_string_lossy().to_string(),
            output: output.to_string_lossy().to_string(),
            converted: true,
            warnings: vec![],
        });
    }

    let kind = kind_for_extension(&input_extension).ok_or_else(|| {
        payload(OfficeError::unsupported(format!("Converting .{input_extension} files is not supported.")))
    })?;

    let model = if is_native(input) {
        let bytes = officecore::io::read_bytes(input).map_err(payload)?;
        let unit: NativeUnit = serde_json::from_slice(&bytes)
            .map_err(|error| payload(OfficeError::corrupt(format!("The unit file is not valid: {error}"))))?;
        unit.model
    } else {
        open_path(input)?.model
    };

    if output_extension == "pdf" {
        let saved = export_pdf(kind, model, output)?;
        warnings.extend(saved.warnings);
    } else if output_extension == "oswk" {
        let title = officecore::io::file_stem(input);
        save_native(kind, &title, model, output)?;
    } else {
        let saved = save_model(kind, model, output)?;
        warnings.extend(saved.warnings);
    }
    Ok(ConversionInfo {
        input: input.to_string_lossy().to_string(),
        output: output.to_string_lossy().to_string(),
        converted: true,
        warnings,
    })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_convert(
    input: String,
    output: String,
    options: Option<ConvertOptions>,
) -> Result<ConversionInfo, OfficeErrorPayload> {
    let options = options.unwrap_or_default();
    let _permit = crate::concurrency::acquire().await;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let input = input_path(&input)?;
        let output = output_path(&output)?;
        let info = convert(&input, &output, &options)?;
        // D7: a DOCX produced from a source document carries its provenance
        // manifest automatically; a producer must never fail because of it.
        if info.converted {
            let produced = std::path::Path::new(&info.output);
            let is_docx = produced
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.eq_ignore_ascii_case("docx"))
                .unwrap_or(false);
            if is_docx {
                crate::provenance::attach_docx_manifest(produced, "convert", std::slice::from_ref(&input));
            }
        }
        Ok(info)
    });
    task.await.map_err(|error| payload(OfficeError::internal(format!("worker thread failed: {error}"))))?
}

/// Lists the conversions the converter can perform for a given extension.
///
/// UYAP `.udf` is experimental (no real UYAP file has verified the round trip
/// yet, RELEASE_READINESS.md), so it is deliberately absent as both a source
/// and a target; the engine still reads and writes it behind the
/// `experimentalUdf` flag.
#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn office_conversion_targets(extension: String) -> Vec<String> {
    match extension.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "docx" | "docm" | "dotx" | "doc" | "dot" => vec![
            "pdf".into(),
            "docx".into(),
            "odt".into(),
            "epub".into(),
            "rtf".into(),
            "txt".into(),
            "html".into(),
            "oswk".into(),
        ],
        "odt" | "epub" | "rtf" | "txt" | "md" => vec![
            "pdf".into(),
            "docx".into(),
            "odt".into(),
            "epub".into(),
            "rtf".into(),
            "txt".into(),
            "html".into(),
            "oswk".into(),
        ],
        "xlsx" | "ods" | "csv" | "tsv" | "xls" => {
            vec!["pdf".into(), "xlsx".into(), "ods".into(), "csv".into(), "oswk".into()]
        }
        "pptx" | "odp" => vec!["pdf".into(), "pptx".into(), "odp".into(), "oswk".into()],
        "oswk" => {
            vec!["pdf".into(), "docx".into(), "xlsx".into(), "pptx".into(), "odt".into(), "ods".into(), "odp".into()]
        }
        "pdf" => vec![
            "jpg".into(),
            "png".into(),
            "txt".into(),
            "docx".into(),
            "xlsx".into(),
            "ods".into(),
            "csv".into(),
            "oswk".into(),
        ],
        "jpg" | "jpeg" | "png" | "bmp" | "webp" => vec!["pdf".into()],
        _ => Vec::new(),
    }
}
