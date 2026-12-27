//! Batch AcroForm PDF filling from structured row data (CSV → filled PDFs).

use crate::error::{PdfError, PdfResult};
use crate::flatten::{flatten_pdf_bytes, FlattenOptions};
use crate::forms::{fill_fields, FieldValue};
use crate::security::{protect_pdf_bytes, ProtectOptions};
use std::collections::HashSet;

pub const MAX_BATCH_FORM_ROWS: usize = 500;

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFormRow {
    #[serde(default)]
    pub output_name: Option<String>,
    #[serde(default)]
    pub values: Vec<FieldValue>,
    #[serde(default)]
    pub open_password: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFormOptions {
    #[serde(default)]
    pub flatten: bool,
    #[serde(default)]
    pub default_open_password: Option<String>,
    #[serde(default)]
    pub filename_prefix: Option<String>,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFormReport {
    pub total_rows: u32,
    pub filled_count: u32,
    pub failed_rows: Vec<String>,
    pub output_path: String,
}

/// Sanitizes an entry filename so it cannot escape the archive or collide with OS rules.
pub fn sanitize_pdf_entry_name(raw: Option<&str>, prefix: Option<&str>, row_index: usize) -> String {
    let fallback_prefix = prefix.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("form");
    let candidate = raw.map(str::trim).filter(|s| !s.is_empty());
    let base = match candidate {
        Some(name) => name.to_string(),
        None => format!("{fallback_prefix}_{:03}", row_index + 1),
    };
    let leaf = base.rsplit(['/', '\\']).next().unwrap_or(&base);
    let stripped = leaf.strip_suffix(".pdf").or_else(|| leaf.strip_suffix(".PDF")).unwrap_or(leaf);
    let mut clean = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | ' ' | '.') {
            clean.push(ch);
        } else {
            clean.push('_');
        }
    }
    let clean = clean.trim_matches(['.', ' ']).replace("..", "_");
    let safe = if clean.is_empty() {
        format!("{fallback_prefix}_{:03}", row_index + 1)
    } else {
        clean.chars().take(96).collect()
    };
    format!("{safe}.pdf")
}

fn unique_name(base: String, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_ascii_lowercase()) {
        return base;
    }
    let stem = base.strip_suffix(".pdf").unwrap_or(&base);
    let mut n = 2usize;
    loop {
        let candidate = format!("{stem}_{n}.pdf");
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// Fills `template_pdf` once per row and returns `(entry_filename, pdf_bytes)` pairs
/// along with the per-row report. Rejects batches above [`MAX_BATCH_FORM_ROWS`].
pub fn fill_form_batch_entries(
    template_pdf: &[u8],
    rows: &[BatchFormRow],
    options: &BatchFormOptions,
) -> PdfResult<(Vec<(String, Vec<u8>)>, BatchFormReport)> {
    if rows.is_empty() {
        return Err(PdfError::InvalidInput("no batch rows provided".into()));
    }
    if rows.len() > MAX_BATCH_FORM_ROWS {
        return Err(PdfError::InvalidInput(format!("batch exceeds maximum of {MAX_BATCH_FORM_ROWS} rows")));
    }
    let mut entries = Vec::with_capacity(rows.len());
    let mut used = HashSet::new();
    let mut failed_rows = Vec::new();
    let default_pw = options.default_open_password.as_deref().map(str::trim).filter(|s| !s.is_empty());

    for (idx, row) in rows.iter().enumerate() {
        let entry_name = unique_name(
            sanitize_pdf_entry_name(row.output_name.as_deref(), options.filename_prefix.as_deref(), idx),
            &mut used,
        );
        let filled = match fill_fields(template_pdf, &row.values) {
            Ok(bytes) => bytes,
            Err(err) => {
                failed_rows.push(format!("Row {}: {err}", idx + 1));
                continue;
            }
        };
        let processed = if options.flatten {
            match flatten_pdf_bytes(&filled, &FlattenOptions { annotations: false, forms: true, ..Default::default() })
            {
                Ok(bytes) => bytes,
                Err(err) => {
                    failed_rows.push(format!("Row {} (flatten): {err}", idx + 1));
                    continue;
                }
            }
        } else {
            filled
        };
        let row_pw = row.open_password.as_deref().map(str::trim).filter(|s| !s.is_empty()).or(default_pw);
        let final_bytes = if let Some(password) = row_pw {
            match protect_pdf_bytes(
                &processed,
                &ProtectOptions {
                    user_password: password.to_string(),
                    owner_password: String::new(),
                    allow_printing: true,
                    allow_copying: true,
                    allow_editing: true,
                    allow_commenting: true,
                },
            ) {
                Ok(bytes) => bytes,
                Err(err) => {
                    failed_rows.push(format!("Row {} (encrypt): {err}", idx + 1));
                    continue;
                }
            }
        } else {
            processed
        };
        entries.push((entry_name, final_bytes));
    }

    let report = BatchFormReport {
        total_rows: rows.len() as u32,
        filled_count: entries.len() as u32,
        failed_rows,
        output_path: String::new(),
    };
    Ok((entries, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form_builder::{create_form_fields, NewFormField};
    use lopdf::{dictionary, Document, Object, Stream};

    fn template_pdf_bytes() -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let content_id = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 12 Tf ET".to_vec()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => content_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1 }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let fields = vec![NewFormField {
            name: "full_name".into(),
            field_type: "text".into(),
            page: 1,
            rect: [72.0, 700.0, 300.0, 724.0],
            required: false,
            default_value: None,
            options: Vec::new(),
        }];
        create_form_fields(&mut doc, &fields).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn sanitize_strips_traversal_and_dedupes() {
        assert_eq!(sanitize_pdf_entry_name(Some("../../etc/passwd.pdf"), None, 0), "passwd.pdf");
        assert_eq!(sanitize_pdf_entry_name(Some("a/b\\Ali Veli"), None, 1), "Ali Veli.pdf");
        assert_eq!(sanitize_pdf_entry_name(None, Some("basvuru"), 2), "basvuru_003.pdf");
    }

    #[test]
    fn batch_fill_rejects_over_limit_and_fills_rows_with_optional_password() {
        let tpl = template_pdf_bytes();
        let too_many: Vec<BatchFormRow> = (0..=MAX_BATCH_FORM_ROWS)
            .map(|i| BatchFormRow { output_name: Some(format!("r{i}")), values: Vec::new(), open_password: None })
            .collect();
        assert!(fill_form_batch_entries(&tpl, &too_many, &BatchFormOptions::default()).is_err());

        let rows = vec![
            BatchFormRow {
                output_name: Some("../first".into()),
                values: vec![FieldValue {
                    name: "full_name".into(), value: "Ayşe Yılmaz".into(), values: Vec::new()
                }],
                open_password: Some("pw1".into()),
            },
            BatchFormRow {
                output_name: Some("first".into()),
                values: vec![FieldValue { name: "full_name".into(), value: "Mehmet Demir".into(), values: Vec::new() }],
                open_password: None,
            },
        ];
        let (entries, report) = fill_form_batch_entries(
            &tpl,
            &rows,
            &BatchFormOptions { flatten: true, default_open_password: None, filename_prefix: None },
        )
        .unwrap();
        assert_eq!(report.total_rows, 2);
        assert_eq!(report.filled_count, 2);
        assert!(report.failed_rows.is_empty());
        assert_eq!(entries[0].0, "first.pdf");
        assert_eq!(entries[1].0, "first_2.pdf");
        let wrong = lopdf::LoadOptions { password: Some("bad".into()), ..Default::default() };
        let ok = lopdf::LoadOptions { password: Some("pw1".into()), ..Default::default() };
        assert!(Document::load_mem_with_options(&entries[0].1, wrong).is_err());
        assert!(Document::load_mem_with_options(&entries[0].1, ok).is_ok());
    }
}
