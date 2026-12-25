//! Export PDF comparison reports as Redline PDF or Markdown.

use officecore::layout::document_to_pdf;
use officecore::model::{Block, TextDocument};
use pdfcore::compare::{format_compare_report_markdown, CompareReport};
use pdfcore::error::PdfError;
use serde::Deserialize;

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareExportRequest {
    pub report: CompareReport,
    pub left_name: String,
    pub right_name: String,
    /// `"pdf"` or `"markdown"` / `"md"`.
    pub format: String,
    pub output: String,
}

/// Renders a [`CompareReport`] as a clean Redline PDF summary using `officecore`.
pub fn build_compare_report_pdf(
    report: &CompareReport,
    left_name: &str,
    right_name: &str,
) -> Result<Vec<u8>, PdfError> {
    let mut doc =
        TextDocument { title: format!("PDF Comparison Report: {left_name} vs {right_name}"), ..Default::default() };
    doc.blocks.clear();
    doc.blocks.push(Block::heading("PDF Comparison Report", 1));
    doc.blocks.push(Block::paragraph(&format!("Original: {left_name} ({} page(s))", report.left_pages)));
    doc.blocks.push(Block::paragraph(&format!("Modified: {right_name} ({} page(s))", report.right_pages)));
    doc.blocks.push(Block::paragraph(&format!(
        "Status: {}",
        if report.identical { "Identical" } else { "Differences detected" }
    )));
    if !report.removed_pages.is_empty() {
        let pages = report.removed_pages.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        doc.blocks.push(Block::paragraph(&format!("Removed pages: {pages}")));
    }
    if !report.added_pages.is_empty() {
        let pages = report.added_pages.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        doc.blocks.push(Block::paragraph(&format!("Added pages: {pages}")));
    }
    if !report.warnings.is_empty() {
        doc.blocks.push(Block::heading("Warnings", 2));
        for warning in &report.warnings {
            doc.blocks.push(Block::paragraph(&format!("- {warning}")));
        }
    }
    doc.blocks.push(Block::heading("Text Differences", 2));
    if report.text_differences.is_empty() {
        doc.blocks.push(Block::paragraph("No text differences reported."));
    } else {
        for diff in &report.text_differences {
            doc.blocks.push(Block::heading(&format!("Page {} ({})", diff.page, diff.kind), 3));
            if !diff.left.is_empty() {
                let left_excerpt: String = diff.left.chars().take(1500).collect();
                doc.blocks.push(Block::paragraph(&format!("[- Original] {left_excerpt}")));
            }
            if !diff.right.is_empty() {
                let right_excerpt: String = diff.right.chars().take(1500).collect();
                doc.blocks.push(Block::paragraph(&format!("[+ Modified] {right_excerpt}")));
            }
        }
    }
    if !report.visual_differences.is_empty() || report.visual_truncated {
        doc.blocks.push(Block::heading("Visual Differences", 2));
        for v in &report.visual_differences {
            doc.blocks.push(Block::paragraph(&format!(
                "Page {}: {:.2}% changed ({} / {} pixels)",
                v.page,
                v.difference * 100.0,
                v.changed_pixels,
                v.total_pixels
            )));
        }
        if report.visual_truncated {
            doc.blocks.push(Block::paragraph("Visual comparison was truncated or skipped."));
        }
    }
    Ok(document_to_pdf(&doc))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn pdf_export_compare_report(request: CompareExportRequest) -> Result<String, PdfError> {
    let task = tauri::async_runtime::spawn_blocking(move || {
        let output = crate::paths::output_file(&request.output)?;
        let format = request.format.trim().to_ascii_lowercase();
        let bytes = match format.as_str() {
            "pdf" => build_compare_report_pdf(&request.report, &request.left_name, &request.right_name)?,
            "markdown" | "md" => {
                format_compare_report_markdown(&request.report, &request.left_name, &request.right_name).into_bytes()
            }
            other => {
                return Err(PdfError::InvalidInput(format!(
                    "Unsupported compare report format '{other}' (expected 'pdf' or 'markdown')."
                )));
            }
        };
        crate::commands::write_atomic(output.as_path(), &bytes)?;
        Ok(output.as_path().to_string_lossy().to_string())
    });
    task.await.map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcore::compare::{TextDifference, VisualDifference};

    #[test]
    fn compare_export_builds_valid_pdf_and_markdown() {
        let report = CompareReport {
            left_pages: 2,
            right_pages: 2,
            removed_pages: vec![],
            added_pages: vec![],
            text_differences: vec![TextDifference {
                page: 1,
                kind: "changed".into(),
                left: "Eski madde".into(),
                right: "Yeni madde".into(),
            }],
            visual_truncated: false,
            visual_differences: vec![VisualDifference {
                page: 1,
                difference: 0.125,
                changed_pixels: 125,
                total_pixels: 1000,
                preview: String::new(),
            }],
            identical: false,
            warnings: vec![],
        };
        let pdf_bytes = build_compare_report_pdf(&report, "eski.pdf", "yeni.pdf").unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"), "expected PDF header");
        let md = format_compare_report_markdown(&report, "eski.pdf", "yeni.pdf");
        assert!(md.contains("Eski madde") && md.contains("Yeni madde"));
        assert!(md.contains("12.50% changed"));
    }
}
