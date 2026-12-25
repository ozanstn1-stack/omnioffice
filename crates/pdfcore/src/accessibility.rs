//! 1-click PDF accessibility metadata fixer (`/Lang`, `/DisplayDocTitle`, `/MarkInfo`, `/Info /Title`).

use crate::docutil::{load_document, pdf_text_object, resolve_output_path, save_document, OverwritePolicy};
use crate::error::{PdfError, PdfResult};
use lopdf::{dictionary, Dictionary, Document, Object, StringFormat};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccessibilityFixOptions {
    pub title: Option<String>,
    pub language: Option<String>,
    pub display_doc_title: bool,
    pub mark_tagged_hint: bool,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibilityFixReport {
    pub output: String,
    pub title_set: bool,
    pub language_set: bool,
    pub display_doc_title_set: bool,
    pub mark_info_set: bool,
    pub warnings: Vec<String>,
}

fn set_catalog_dict_flag(
    doc: &mut Document,
    catalog_id: lopdf::ObjectId,
    dict_key: &[u8],
    flag_key: &str,
) -> PdfResult<()> {
    let existing = doc.get_dictionary(catalog_id).ok().and_then(|d| d.get(dict_key).ok()).cloned();
    match existing {
        Some(Object::Reference(ref_id)) => {
            if let Ok(dict) = doc.get_dictionary_mut(ref_id) {
                dict.set(flag_key, Object::Boolean(true));
                return Ok(());
            }
        }
        Some(Object::Dictionary(mut dict)) => {
            dict.set(flag_key, Object::Boolean(true));
            let key_name = String::from_utf8_lossy(dict_key).into_owned();
            doc.get_dictionary_mut(catalog_id)?.set(key_name, Object::Dictionary(dict));
            return Ok(());
        }
        _ => {}
    }
    let key_name = String::from_utf8_lossy(dict_key).into_owned();
    let new_dict = dictionary! { flag_key => true };
    doc.get_dictionary_mut(catalog_id)?.set(key_name, Object::Dictionary(new_dict));
    Ok(())
}

/// Applies requested accessibility metadata fields to PDF bytes in memory.
pub fn fix_accessibility_bytes(
    input: &[u8],
    options: &AccessibilityFixOptions,
) -> PdfResult<(Vec<u8>, AccessibilityFixReport)> {
    let mut doc = Document::load_mem(input).map_err(|e| PdfError::InvalidPdf(format!("failed to load PDF: {e}")))?;
    let catalog_id = doc
        .trailer
        .get(b"Root")
        .ok()
        .and_then(|o| o.as_reference().ok())
        .ok_or_else(|| PdfError::InvalidPdf("missing catalog reference".into()))?;
    let mut report = AccessibilityFixReport::default();

    if let Some(title) = options.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let info_id = doc.trailer.get(b"Info").ok().and_then(|o| o.as_reference().ok());
        let mut info = info_id.and_then(|id| doc.get_dictionary(id).cloned().ok()).unwrap_or_else(Dictionary::new);
        info.set("Title", pdf_text_object(title));
        let new_info_id = doc.add_object(Object::Dictionary(info));
        doc.trailer.set("Info", Object::Reference(new_info_id));
        report.title_set = true;
    }

    if let Some(lang) = options.language.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        doc.get_dictionary_mut(catalog_id)?
            .set("Lang", Object::String(lang.as_bytes().to_vec(), StringFormat::Literal));
        report.language_set = true;
    }

    if options.display_doc_title {
        set_catalog_dict_flag(&mut doc, catalog_id, b"ViewerPreferences", "DisplayDocTitle")?;
        report.display_doc_title_set = true;
    }

    if options.mark_tagged_hint {
        let has_mark_info = doc.get_dictionary(catalog_id).ok().is_some_and(|d| d.has(b"MarkInfo"));
        let has_struct_tree = doc.get_dictionary(catalog_id).ok().is_some_and(|d| d.has(b"StructTreeRoot"));
        if !has_mark_info {
            set_catalog_dict_flag(&mut doc, catalog_id, b"MarkInfo", "Marked")?;
            report.mark_info_set = true;
        }
        if !has_struct_tree {
            report.warnings.push(
                "Catalog /MarkInfo /Marked was set as a hint, but no /StructTreeRoot exists; full PDF/UA tagging requires semantic structure."
                    .into(),
            );
        }
    }

    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| PdfError::ProcessingFailed(format!("failed to save PDF: {e}")))?;
    Ok((out, report))
}

/// Applies requested accessibility metadata fixes and writes atomically to `output`.
pub fn fix_accessibility_metadata(
    input: &Path,
    output: &Path,
    options: &AccessibilityFixOptions,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<AccessibilityFixReport> {
    let mut doc = load_document(input, password)?;
    let mut decrypted = Vec::new();
    doc.save_to(&mut decrypted).map_err(|e| PdfError::ProcessingFailed(format!("failed to read PDF: {e}")))?;
    let (fixed_bytes, mut report) = fix_accessibility_bytes(&decrypted, options)?;
    let mut fixed_doc =
        Document::load_mem(&fixed_bytes).map_err(|e| PdfError::ProcessingFailed(format!("invalid output PDF: {e}")))?;
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut fixed_doc, &final_path, true)?;
    report.output = final_path.display().to_string();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docutil::pdf_text_value;
    use lopdf::Stream;

    fn sample_pdf_with_prefs() -> Vec<u8> {
        let mut doc = Document::with_version("1.6");
        let pages_id = doc.new_object_id();
        let content = doc.add_object(Stream::new(Dictionary::new(), b"BT ET".to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            "Contents" => content,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page.into()],
                "Count" => 1i64,
            }),
        );
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
            "ViewerPreferences" => dictionary! { "HideToolbar" => true },
        });
        doc.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn fix_accessibility_sets_turkish_title_lang_display_title_and_preserves_prefs() {
        let opts = AccessibilityFixOptions {
            title: Some("Sözleşme Şablonu İĞDIR".into()),
            language: Some("tr-TR".into()),
            display_doc_title: true,
            mark_tagged_hint: true,
        };
        let (out, report) = fix_accessibility_bytes(&sample_pdf_with_prefs(), &opts).unwrap();
        assert!(report.title_set);
        assert!(report.language_set);
        assert!(report.display_doc_title_set);
        assert!(report.mark_info_set);
        assert!(!report.warnings.is_empty());

        let doc = Document::load_mem(&out).unwrap();
        let catalog = doc.catalog().unwrap();
        assert_eq!(catalog.get(b"Lang").unwrap().as_str().unwrap(), b"tr-TR");
        let prefs = catalog.get(b"ViewerPreferences").unwrap().as_dict().unwrap();
        assert!(prefs.get(b"DisplayDocTitle").unwrap().as_bool().unwrap());
        assert!(prefs.get(b"HideToolbar").unwrap().as_bool().unwrap());
        let mark_info = catalog.get(b"MarkInfo").unwrap().as_dict().unwrap();
        assert!(mark_info.get(b"Marked").unwrap().as_bool().unwrap());

        let info_id = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
        let title = doc.get_dictionary(info_id).unwrap().get(b"Title").ok().and_then(pdf_text_value).unwrap();
        assert_eq!(title, "Sözleşme Şablonu İĞDIR");
    }
}
