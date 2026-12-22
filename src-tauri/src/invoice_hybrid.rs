//! PDF/A-3b + UBL-TR Hybrid e-Fatura (ZUGFeRD / Factur-X style) export and read.

use std::path::Path;

use officecore::error::OfficeError;
use officecore::ubl;
use officecore::zip::ZipReader;
use pdfcore::embedded_files::{list_embedded_files_path, read_embedded_file_path, EmbedFileRequest};
use pdfcore::pdfa::PdfaLevel;
use pdfcore::CancelToken;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::office::{input_path, output_path, payload, InvoiceDocument, OfficeErrorPayload};

const MAX_INVOICE_BYTES: u64 = 32 * 1024 * 1024;

/// Result of exporting a PDF/A-3b hybrid e-Fatura carrying embedded UBL-TR XML.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridInvoiceExportReport {
    pub path: String,
    pub embedded_xml_name: String,
    pub pdfa_valid: bool,
    pub checks_passed: u32,
    pub checks_total: u32,
    pub warnings: Vec<String>,
}

fn read_ubl_xml_bytes(invoice_path: &Path) -> Result<(String, Vec<u8>), OfficeErrorPayload> {
    let raw = std::fs::read(invoice_path)
        .map_err(|e| payload(OfficeError::invalid(format!("Could not read invoice source: {e}"))))?;
    if raw.len() as u64 > MAX_INVOICE_BYTES {
        return Err(payload(OfficeError::invalid("Invoice source exceeds 32 MiB limit.")));
    }
    let ext = invoice_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let (name, xml_bytes) = if ext == "zip" || raw.starts_with(b"PK\x03\x04") {
        let zip = ZipReader::open(raw).map_err(payload)?;
        let xml_entry = zip
            .names()
            .find(|n| n.to_ascii_lowercase().ends_with(".xml"))
            .map(str::to_string)
            .ok_or_else(|| payload(OfficeError::invalid("Invoice ZIP archive contains no .xml file.")))?;
        let base = xml_entry.rsplit(['/', '\\']).next().unwrap_or(&xml_entry).to_string();
        let bytes = zip.read(&xml_entry).map_err(payload)?;
        (base, bytes)
    } else {
        let base = invoice_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("ubl-tr-invoice.xml")
            .to_string();
        let final_name = if base.to_ascii_lowercase().ends_with(".xml") { base } else { format!("{base}.xml") };
        (final_name, raw)
    };
    ubl::read_ubl(&xml_bytes).map_err(payload)?;
    Ok((name, xml_bytes))
}

fn export_hybrid_invoice(
    invoice_path: &Path,
    model: Value,
    target: &Path,
) -> Result<HybridInvoiceExportReport, OfficeErrorPayload> {
    let (xml_name, xml_bytes) = read_ubl_xml_bytes(invoice_path)?;
    let work =
        pdfcore::docutil::JobDir::new("hybrid-invoice").map_err(|e| payload(OfficeError::internal(e.to_string())))?;
    let draft = work.file("invoice.pdf");
    crate::office::export_pdf("writer", model, &draft)?;

    let report = pdfcore::pdfa::convert_pdfa_with_attachments(
        &draft,
        target,
        PdfaLevel::A3b,
        &[EmbedFileRequest {
            name: xml_name.clone(),
            mime_type: "text/xml".into(),
            description: "UBL-TR e-Fatura XML (PDF/A-3b Hybrid)".into(),
            relationship: "Alternative".into(),
            data: xml_bytes,
        }],
        &|_| {},
        &CancelToken::new(),
    )
    .map_err(|e| payload(OfficeError::internal(e.to_string())))?;
    work.cleanup();

    let checks_total = report.checks.len() as u32;
    let checks_passed = report.checks.iter().filter(|c| c.status == "pass").count() as u32;
    let warnings = report
        .checks
        .iter()
        .filter(|c| c.status != "pass")
        .map(|c| format!("[{}] {}: {}", c.status, c.id, c.message))
        .collect();

    Ok(HybridInvoiceExportReport {
        path: target.to_string_lossy().to_string(),
        embedded_xml_name: xml_name,
        pdfa_valid: report.valid,
        checks_passed,
        checks_total,
        warnings,
    })
}

fn open_hybrid_invoice(pdf_path: &Path) -> Result<Option<InvoiceDocument>, OfficeErrorPayload> {
    let files = list_embedded_files_path(pdf_path, None).map_err(|e| payload(OfficeError::invalid(e.to_string())))?;
    for file in files {
        let is_xml =
            file.name.to_ascii_lowercase().ends_with(".xml") || file.mime_type.to_ascii_lowercase().contains("xml");
        if !is_xml {
            continue;
        }
        let Ok(bytes) = read_embedded_file_path(pdf_path, &file.name, None) else {
            continue;
        };
        if let Ok(read) = ubl::read_ubl(&bytes) {
            let document = ubl::invoice_to_document(&read.invoice);
            let model = serde_json::to_value(&document)
                .map_err(|e| payload(OfficeError::internal(format!("Could not serialize invoice model: {e}"))))?;
            return Ok(Some(InvoiceDocument {
                kind: "writer".into(),
                title: document.title,
                model,
                invoice: read.invoice,
                warnings: read.warnings,
                issues: read.issues,
            }));
        }
    }
    Ok(None)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_export_hybrid_invoice(
    invoice_path: String,
    model: Value,
    output: String,
) -> Result<HybridInvoiceExportReport, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = input_path(&invoice_path)?;
        let target = output_path(&output)?;
        export_hybrid_invoice(&src, model, &target)
    })
    .await
    .map_err(|e| payload(OfficeError::internal(format!("worker thread failed: {e}"))))?
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub async fn office_open_hybrid_invoice(path: String) -> Result<Option<InvoiceDocument>, OfficeErrorPayload> {
    let _permit = crate::concurrency::acquire().await;
    tauri::async_runtime::spawn_blocking(move || {
        let src = input_path(&path)?;
        open_hybrid_invoice(&src)
    })
    .await
    .map_err(|e| payload(OfficeError::internal(format!("worker thread failed: {e}"))))?
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_UBL_TR: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
         xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"
         xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2">
  <cbc:ID>GIB2026000000001</cbc:ID>
  <cbc:UUID>11111111-2222-3333-4444-555555555555</cbc:UUID>
  <cbc:IssueDate>2026-12-22</cbc:IssueDate>
  <cbc:InvoiceTypeCode>SATIS</cbc:InvoiceTypeCode>
  <cbc:DocumentCurrencyCode>TRY</cbc:DocumentCurrencyCode>
  <cac:AccountingSupplierParty><cac:Party>
    <cac:PartyIdentification><cbc:ID schemeID="VKN">1234567890</cbc:ID></cac:PartyIdentification>
    <cac:PartyName><cbc:Name>Ornek Yazilim A.S.</cbc:Name></cac:PartyName>
  </cac:Party></cac:AccountingSupplierParty>
  <cac:AccountingCustomerParty><cac:Party>
    <cac:PartyIdentification><cbc:ID schemeID="VKN">0987654321</cbc:ID></cac:PartyIdentification>
    <cac:PartyName><cbc:Name>Musteri Ltd. Sti.</cbc:Name></cac:PartyName>
  </cac:Party></cac:AccountingCustomerParty>
  <cac:TaxTotal>
    <cbc:TaxAmount currencyID="TRY">200.00</cbc:TaxAmount>
    <cac:TaxSubtotal>
      <cbc:TaxableAmount currencyID="TRY">1000.00</cbc:TaxableAmount>
      <cbc:TaxAmount currencyID="TRY">200.00</cbc:TaxAmount>
      <cac:TaxCategory><cbc:Percent>20</cbc:Percent><cac:TaxScheme><cbc:Name>KDV</cbc:Name></cac:TaxScheme></cac:TaxCategory>
    </cac:TaxSubtotal>
  </cac:TaxTotal>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="TRY">1000.00</cbc:LineExtensionAmount>
    <cbc:TaxExclusiveAmount currencyID="TRY">1000.00</cbc:TaxExclusiveAmount>
    <cbc:TaxInclusiveAmount currencyID="TRY">1200.00</cbc:TaxInclusiveAmount>
    <cbc:PayableAmount currencyID="TRY">1200.00</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
</Invoice>"#;

    #[test]
    fn hybrid_invoice_round_trips_pdfa3b_and_recovers_ubl_xml() {
        let dir = tempfile::tempdir().unwrap();
        let xml_path = dir.path().join("GIB2026000000001.xml");
        let pdf_path = dir.path().join("GIB2026000000001-hybrid.pdf");
        std::fs::write(&xml_path, SAMPLE_UBL_TR).unwrap();

        let read = ubl::read_ubl_file(&xml_path).unwrap();
        let doc = ubl::invoice_to_document(&read.invoice);
        let model = serde_json::to_value(&doc).unwrap();

        let report = export_hybrid_invoice(&xml_path, model, &pdf_path).expect("export hybrid invoice");
        assert!(report.pdfa_valid, "expected valid PDF/A-3b, warnings: {:?}", report.warnings);
        assert_eq!(report.embedded_xml_name, "GIB2026000000001.xml");

        let recovered = open_hybrid_invoice(&pdf_path).expect("open hybrid invoice").expect("invoice recovered");
        assert_eq!(recovered.invoice.number, "GIB2026000000001");
        assert_eq!(recovered.invoice.currency, "TRY");
        assert!((recovered.invoice.payable_amount - 1200.0).abs() < 0.01);
    }
}
