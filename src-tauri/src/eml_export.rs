//! KEP `.eml` archival evidence PDF generator with SHA-256 attachment inventory.

use base64::Engine;
use officecore::eml::{read_eml_file, EmlAttachment, EmlMessage};
use officecore::io::write_atomic;
use officecore::layout::document_to_pdf;
use officecore::model::{Block, TextDocument};
use pdfcore::error::PdfError;
use sha2::{Digest, Sha256};
use std::path::Path;

fn strip_html_fallback(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn attachment_sha256(attachment: &EmlAttachment) -> String {
    if !attachment.path.is_empty() {
        if let Ok(bytes) = std::fs::read(&attachment.path) {
            return sha256_hex(&bytes);
        }
    }
    if !attachment.data_base64.is_empty() {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(attachment.data_base64.as_bytes()) {
            return sha256_hex(&bytes);
        }
    }
    "unavailable".to_string()
}

fn is_archival_header(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("x-kep-")
        || matches!(lower.as_str(), "dkim-signature" | "authentication-results" | "received-spf" | "return-path")
}

/// Builds a structured archival evidence document from a parsed KEP `.eml` message.
pub fn build_eml_evidence_document(message: &EmlMessage) -> TextDocument {
    let title = if message.subject.trim().is_empty() {
        "KEP / E-Posta Delil Raporu".to_string()
    } else {
        message.subject.trim().to_string()
    };
    let mut doc = TextDocument::new_blank(&title);
    doc.metadata.title = title.clone();
    doc.blocks.clear();

    doc.blocks.push(Block::heading("KEP / E-Posta Delil Raporu", 1));
    doc.blocks.push(Block::heading(&title, 2));
    doc.blocks.push(Block::paragraph(&format!("From: {}", if message.from.is_empty() { "—" } else { &message.from })));
    doc.blocks.push(Block::paragraph(&format!("To: {}", if message.to.is_empty() { "—" } else { &message.to })));
    if !message.cc.trim().is_empty() {
        doc.blocks.push(Block::paragraph(&format!("Cc: {}", message.cc.trim())));
    }
    doc.blocks.push(Block::paragraph(&format!("Date: {}", if message.date.is_empty() { "—" } else { &message.date })));
    if !message.message_id.trim().is_empty() {
        doc.blocks.push(Block::paragraph(&format!("Message-ID: {}", message.message_id.trim())));
    }

    let extra_headers: Vec<_> = message.headers.iter().filter(|h| is_archival_header(&h.name)).take(20).collect();
    if !extra_headers.is_empty() {
        doc.blocks.push(Block::heading("KEP & Integrity Headers", 2));
        for header in extra_headers {
            doc.blocks.push(Block::paragraph(&format!("{}: {}", header.name, header.value)));
        }
    }

    doc.blocks.push(Block::heading("Message Body", 2));
    let body = if !message.body_text.trim().is_empty() {
        message.body_text.clone()
    } else if !message.body_html.trim().is_empty() {
        strip_html_fallback(&message.body_html)
    } else {
        "(No readable body text)".to_string()
    };
    for line in body.lines().take(2000) {
        let trimmed = line.trim_end();
        if !trimmed.is_empty() {
            doc.blocks.push(Block::paragraph(trimmed));
        }
    }

    doc.blocks.push(Block::heading(&format!("Attachment Inventory ({})", message.attachments.len()), 2));
    if message.attachments.is_empty() {
        doc.blocks.push(Block::paragraph("No attachments."));
    } else {
        for (idx, att) in message.attachments.iter().enumerate() {
            let digest = attachment_sha256(att);
            let mime = if att.content_type.is_empty() { "application/octet-stream" } else { &att.content_type };
            doc.blocks.push(Block::paragraph(&format!(
                "{}. {} | {} | {} bytes | SHA-256: {}",
                idx + 1,
                att.name,
                mime,
                att.size,
                digest
            )));
        }
    }

    if !message.warnings.is_empty() {
        doc.blocks.push(Block::heading("Warnings", 2));
        for warning in &message.warnings {
            doc.blocks.push(Block::paragraph(warning));
        }
    }

    doc
}

/// Converts a `.eml` file on disk into an archival evidence PDF written atomically to `output_path`.
pub fn export_eml_to_pdf_file(input_path: &Path, output_path: &Path) -> Result<String, PdfError> {
    let cache_dir = std::env::temp_dir().join(format!("omnioffice-eml-pdf-{}", uuid::Uuid::new_v4().simple()));
    let _ = std::fs::create_dir_all(&cache_dir);
    let message = read_eml_file(input_path, &cache_dir).map_err(|e| PdfError::InvalidInput(e.to_string()));
    let built = message.map(|msg| {
        let doc = build_eml_evidence_document(&msg);
        document_to_pdf(&doc)
    });
    let _ = std::fs::remove_dir_all(&cache_dir);
    let pdf_bytes = built?;
    write_atomic(output_path, &pdf_bytes).map_err(|e| PdfError::ProcessingFailed(e.to_string()))?;
    Ok(output_path.display().to_string())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_export_eml_pdf(path: String, output: String) -> Result<String, PdfError> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let input = crate::paths::input_file(&path)?;
        let out = crate::paths::output_file(&output)?;
        export_eml_to_pdf_file(input.as_path(), out.as_path())
    })
    .await
    .map_err(|error| PdfError::Internal(format!("worker thread failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_turkish_eml_with_attachment_sha256_to_valid_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let att_bytes = b"%PDF-1.4\n%test-attachment\n";
        let expected_hash = sha256_hex(att_bytes);
        let b64 = base64::engine::general_purpose::STANDARD.encode(att_bytes);
        let eml = format!(
            "From: gonderen@hs01.kep.tr\r\n\
             To: alici@hs01.kep.tr\r\n\
             Subject: =?UTF-8?B?{}?=\r\n\
             Date: Fri, 25 Dec 2026 12:00:00 +0300\r\n\
             Message-ID: <test-1@kep.tr>\r\n\
             X-KEP-Type: Ileti\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"B1\"\r\n\
             \r\n\
             --B1\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             \r\n\
             Tebligat içeriği ğüşöçıİ.\r\n\
             --B1\r\n\
             Content-Type: application/pdf; name=\"ek.pdf\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename=\"ek.pdf\"\r\n\
             \r\n\
             {b64}\r\n\
             --B1--\r\n",
            base64::engine::general_purpose::STANDARD.encode("Resmi Tebligat Çağrısı")
        );
        let eml_path = dir.path().join("kep.eml");
        let pdf_path = dir.path().join("delil.pdf");
        std::fs::write(&eml_path, eml.as_bytes()).unwrap();

        let cache = dir.path().join("cache");
        let parsed = read_eml_file(&eml_path, &cache).unwrap();
        let doc = build_eml_evidence_document(&parsed);
        assert!(doc.plain_text().contains(&expected_hash), "expected SHA-256 in evidence doc");
        assert!(doc.plain_text().contains("X-KEP-Type: Ileti"));

        let out = export_eml_to_pdf_file(&eml_path, &pdf_path).unwrap();
        assert_eq!(out, pdf_path.display().to_string());
        let pdf_bytes = std::fs::read(&pdf_path).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));
    }
}
