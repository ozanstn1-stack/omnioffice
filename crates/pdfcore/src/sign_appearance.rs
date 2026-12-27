//! Visible signature widget appearance and annotation helpers.

use super::*;

/// Payload length of the `/ByteRange` placeholder literal string. The final
/// array is space padded to the same length so every offset stays stable.
pub(super) const BYTE_RANGE_SLOT: usize = 64;

/// The lines shown inside the widget appearance stream. The text is kept intact
/// (Turkish letters included) and drawn with the embedded Type0 font.
pub(super) fn appearance_lines(name: &str, moment: &SigningMoment, options: &SignOptions) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let signer = if name.trim().is_empty() {
        "Digitally signed".to_string()
    } else {
        format!("Digitally signed by {}", name.trim())
    };
    lines.push(signer);
    lines.push(format!("Date: {}", moment.display));
    if !options.reason.trim().is_empty() {
        lines.push(format!("Reason: {}", options.reason.trim()));
    }
    if !options.location.trim().is_empty() {
        lines.push(format!("Location: {}", options.location.trim()));
    }
    lines
}

pub(super) fn appearance_content(
    lines: &[String],
    font: &crate::textfont::TextFont,
    width: f32,
    height: f32,
    qr_payload: Option<&str>,
) -> Vec<u8> {
    let mut out = String::new();
    out.push_str("q\n");
    out.push_str("0.6 0.6 0.6 RG\n0.5 w\n");
    out.push_str(&format!("0.25 0.25 {:.2} {:.2} re S\n", (width - 0.5).max(0.0), (height - 0.5).max(0.0)));
    if let Some(payload) = qr_payload.filter(|_| width >= 96.0 && height >= 42.0) {
        if let Ok((cols, rows, modules)) = crate::qr::encode_qr_bool_matrix(payload) {
            if cols > 0 && rows > 0 {
                let side = (height - 8.0).min(width * 0.34).clamp(28.0, 64.0);
                let qr_x = (width - side - 4.0).max(4.0);
                let qr_y = ((height - side) * 0.5).max(4.0);
                let cell_w = side / cols as f32;
                let cell_h = side / rows as f32;
                out.push_str("1 1 1 rg\n");
                out.push_str(&format!("{qr_x:.2} {qr_y:.2} {side:.2} {side:.2} re f\n"));
                out.push_str("0 0 0 rg\n");
                for row in 0..rows {
                    for col in 0..cols {
                        if modules[row * cols + col] {
                            let rx = qr_x + col as f32 * cell_w;
                            let ry = qr_y + (rows - 1 - row) as f32 * cell_h;
                            out.push_str(&format!("{rx:.2} {ry:.2} {:.2} {:.2} re f\n", cell_w + 0.05, cell_h + 0.05));
                        }
                    }
                }
            }
        }
    }
    out.push_str("0 0 0 rg\nBT\n");
    out.push_str(&format!("/{} 8 Tf\n", crate::textfont::RESOURCE_NAME));
    let mut y = height - 12.0;
    for line in lines {
        if y < 4.0 {
            break;
        }
        out.push_str(&format!("1 0 0 1 8 {y:.2} Tm\n{} Tj\n", font.encode(line)));
        y -= 11.0;
    }
    out.push_str("ET\nQ\n");
    out.into_bytes()
}

/// Clones the target of an indirect reference into the new revision so it can
/// be modified without touching the original revision.
fn clone_reference(inc: &mut IncrementalDocument, object: Option<&Object>) -> PdfResult<Option<lopdf::ObjectId>> {
    match object.and_then(|value| value.as_reference().ok()) {
        Some(id) => {
            inc.opt_clone_object_to_new_document(id)?;
            Ok(Some(id))
        }
        None => Ok(None),
    }
}

/// Appends the widget to the page's `/Annots` array (cloning the array first
/// when it is indirect).
pub(super) fn append_page_annotation(
    inc: &mut IncrementalDocument,
    page_id: lopdf::ObjectId,
    widget_id: lopdf::ObjectId,
) -> PdfResult<()> {
    let annots = inc.new_document.get_dictionary(page_id)?.get(b"Annots").ok().cloned();
    let array_id = clone_reference(inc, annots.as_ref())?;
    let mut array: Vec<Object> = match (&array_id, &annots) {
        (Some(id), _) => inc.new_document.get_object(*id)?.as_array()?.clone(),
        (None, Some(Object::Array(items))) => items.clone(),
        _ => Vec::new(),
    };
    array.push(Object::Reference(widget_id));
    if let Some(id) = array_id {
        *inc.new_document.get_object_mut(id)?.as_array_mut()? = array;
        inc.new_document.get_dictionary_mut(page_id)?.set("Annots", Object::Reference(id));
    } else {
        inc.new_document.get_dictionary_mut(page_id)?.set("Annots", Object::Array(array));
    }
    Ok(())
}

/// Adds the signature field to the catalog's AcroForm, creating the AcroForm
/// when the document has none. Existing fields and resources are preserved.
pub(super) fn attach_signature_field(
    inc: &mut IncrementalDocument,
    catalog_id: lopdf::ObjectId,
    field_id: lopdf::ObjectId,
    appearance_font: Option<&crate::textfont::TextFont>,
) -> PdfResult<()> {
    let acroform = inc.new_document.get_dictionary(catalog_id)?.get(b"AcroForm").ok().cloned();
    let acroform_id = clone_reference(inc, acroform.as_ref())?;

    let mut form: Dictionary = match (&acroform_id, &acroform) {
        (Some(id), _) => inc.new_document.get_dictionary(*id)?.clone(),
        (None, Some(Object::Dictionary(dict))) => dict.clone(),
        _ => Dictionary::new(),
    };

    let fields = form.get(b"Fields").ok().cloned();
    let fields_id = clone_reference(inc, fields.as_ref())?;
    let mut field_array: Vec<Object> = match (&fields_id, &fields) {
        (Some(id), _) => inc.new_document.get_object(*id)?.as_array()?.clone(),
        (None, Some(Object::Array(items))) => items.clone(),
        _ => Vec::new(),
    };
    field_array.push(Object::Reference(field_id));
    if let Some(id) = fields_id {
        *inc.new_document.get_object_mut(id)?.as_array_mut()? = field_array;
        form.set("Fields", Object::Reference(id));
    } else {
        form.set("Fields", Object::Array(field_array));
    }
    // SignaturesExist | AppendOnly.
    form.set("SigFlags", 3i64);
    // Provide default resources only when the AcroForm has none; an existing
    // DR belongs to other fields and is left alone. The embedded appearance
    // font is registered as /Helv (a base-14 Helvetica cannot write Turkish).
    if !form.has(b"DR") {
        let font = match appearance_font {
            Some(font) => font.reference(),
            None => Object::Reference(inc.new_document.add_object(Object::Dictionary(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Helvetica",
                "Encoding" => "WinAnsiEncoding",
            }))),
        };
        form.set(
            "DR",
            Object::Dictionary(dictionary! {
                "Font" => Object::Dictionary(dictionary! {
                    "Helv" => font,
                }),
            }),
        );
    }

    if let Some(id) = acroform_id {
        *inc.new_document.get_dictionary_mut(id)? = form;
    } else {
        inc.new_document.get_dictionary_mut(catalog_id)?.set("AcroForm", Object::Dictionary(form));
    }
    Ok(())
}

pub(super) fn existing_field_names(doc: &Document) -> HashSet<String> {
    let mut names = HashSet::new();
    for object in doc.objects.values() {
        if let Ok(dict) = object.as_dict() {
            if let Ok(name) = dict.get(b"T") {
                if let Some(text) = crate::docutil::pdf_text_value(name) {
                    names.insert(text);
                }
            }
        }
    }
    names
}
