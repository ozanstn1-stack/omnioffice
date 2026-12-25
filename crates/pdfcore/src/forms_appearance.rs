//! AcroForm widget appearance stream generation helpers.

use super::*;

// ---------------------------------------------------------------------------
// Appearance stream generation
// ---------------------------------------------------------------------------

/// Ensures the AcroForm is an indirect object and returns its id.
pub(super) fn ensure_acroform(doc: &mut Document) -> PdfResult<ObjectId> {
    let catalog_id = doc
        .trailer
        .get(b"Root")
        .and_then(|value| value.as_reference())
        .map_err(|_| PdfError::CorruptPdf("document has no catalog".into()))?;
    let value = doc
        .get_dictionary(catalog_id)
        .map_err(PdfError::from)?
        .get(b"AcroForm")
        .ok()
        .cloned()
        .ok_or_else(|| PdfError::InvalidInput("the document has no AcroForm".into()))?;
    match value {
        Object::Reference(id) => Ok(id),
        Object::Dictionary(dict) => {
            let id = doc.add_object(Object::Dictionary(dict));
            doc.get_dictionary_mut(catalog_id).map_err(PdfError::from)?.set("AcroForm", Object::Reference(id));
            Ok(id)
        }
        _ => Err(PdfError::CorruptPdf("/AcroForm is not a dictionary".into())),
    }
}

/// Ensures `owner[key]` exists and is an indirect dictionary; returns its id.
pub(super) fn ensure_dict_entry(doc: &mut Document, owner: ObjectId, key: &[u8]) -> PdfResult<ObjectId> {
    let existing = doc.get_dictionary(owner).map_err(PdfError::from)?.get(key).ok().cloned();
    match existing {
        Some(Object::Reference(id)) => Ok(id),
        Some(Object::Dictionary(dict)) => {
            let id = doc.add_object(Object::Dictionary(dict));
            set_dict_entry(doc, owner, key, Object::Reference(id))?;
            Ok(id)
        }
        _ => {
            let id = doc.add_object(Object::Dictionary(Dictionary::new()));
            set_dict_entry(doc, owner, key, Object::Reference(id))?;
            Ok(id)
        }
    }
}

/// Registers the embedded appearance font in the AcroForm `/DR` (`/Font`).
/// `/DA` strings viewers replay say `/Helv`, so the Turkish-capable font is
/// registered under that name too; the generated appearance streams refer to
/// it as `/OmniTr` through their own resources.
pub(super) fn register_appearance_font(doc: &mut Document, font: &TextFont) -> PdfResult<()> {
    let acro = ensure_acroform(doc)?;
    let dr = ensure_dict_entry(doc, acro, b"DR")?;
    let fonts = ensure_dict_entry(doc, dr, b"Font")?;
    // Only add the /Helv alias when the document has none. Overwriting the
    // document's own Helvetica with a subset that covers only the field just
    // filled would blank every other field whose /DA says /Helv.
    if doc.get_dictionary(fonts).map_err(PdfError::from)?.get(b"Helv").is_err() {
        set_dict_entry(doc, fonts, b"Helv", font.reference())?;
    }
    set_dict_entry(doc, fonts, RESOURCE_NAME.as_bytes(), font.reference())
}

/// Adds a form XObject carrying a generated appearance.
pub(super) fn add_appearance_stream(
    doc: &mut Document,
    width: f64,
    height: f64,
    content: String,
    font: &TextFont,
) -> ObjectId {
    let stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "FormType" => 1i64,
            "BBox" => vec![0.into(), 0.into(), width.into(), height.into()],
            "Resources" => dictionary! {
                "Font" => dictionary! { RESOURCE_NAME => font.reference() },
            },
        },
        content.into_bytes(),
    );
    doc.add_object(Object::Stream(stream))
}

/// Font size from a `/DA` string (`/Helv 11 Tf`), clamped to something sane.
pub(super) fn parse_da_size(da: &Option<String>) -> f64 {
    let text = match da {
        Some(text) => text,
        None => return 11.0,
    };
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for index in 1..tokens.len() {
        if tokens[index] == "Tf" {
            if let Ok(size) = tokens[index - 1].parse::<f64>() {
                if size > 0.0 {
                    return size.clamp(4.0, 72.0);
                }
            }
        }
    }
    11.0
}

pub(super) fn format_pt(value: f64) -> String {
    format!("{:.2}", value)
}

/// Splits text into lines that fit an approximate character count.
pub(super) fn wrap_lines(text: &str, per_line: usize) -> Vec<String> {
    let per_line = per_line.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let line: Vec<char> = raw.chars().collect();
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut start = 0;
        while start < line.len() {
            let end = (start + per_line).min(line.len());
            out.push(line[start..end].iter().collect());
            start = end;
        }
    }
    out
}

/// Text field appearance: borderless text for single-line fields, wrapped
/// lines from the top for multiline fields.
pub(super) fn text_appearance_content(
    text: &str,
    width: f64,
    height: f64,
    size: f64,
    multiline: bool,
    font: &TextFont,
) -> String {
    let size = size.max(4.0);
    let usable = (width - 4.0).max(4.0);
    let per_line = (usable / (size * 0.5)).floor().max(1.0) as usize;
    let mut out = String::from("q\nBT\n");
    out.push_str(&format!("/{RESOURCE_NAME} {} Tf\n0 g\n", format_pt(size)));
    if multiline {
        let max_lines = (((height - 4.0).max(1.0)) / (size * 1.15)).floor().max(1.0) as usize;
        let start_y = (height - size - 2.0).max(2.0);
        out.push_str(&format!("2 {} Td\n{} TL\n", format_pt(start_y), format_pt(size * 1.15)));
        for (index, line) in wrap_lines(text, per_line).iter().take(max_lines).enumerate() {
            if index > 0 {
                out.push_str("T*\n");
            }
            out.push_str(&format!("{} Tj\n", font.encode(line)));
        }
    } else {
        let single = text.replace(['\r', '\n'], " ");
        let shown: String = single.chars().take(per_line).collect();
        let baseline = ((height - size) / 2.0 + size * 0.2).max(1.0);
        out.push_str(&format!("2 {} Td\n{} Tj\n", format_pt(baseline), font.encode(&shown)));
    }
    out.push_str("ET\nQ\n");
    out
}

/// Choice field appearance: text plus a dropdown arrow (combo) or the option
/// list with the selected entries highlighted (list box).
pub(super) fn choice_appearance_content(
    combo: bool,
    options: &[FieldOption],
    selected: &[String],
    width: f64,
    height: f64,
    size: f64,
    font: &TextFont,
) -> String {
    let size = size.max(4.0);
    let mut out = String::from("q\n");
    out.push_str(&format!(
        "0.97 0.98 1 rg\n0.5 0.5 {} {} re f\n",
        format_pt((width - 1.0).max(0.1)),
        format_pt((height - 1.0).max(0.1))
    ));
    out.push_str(&format!(
        "0.4 0.45 0.55 RG\n0.7 w\n0.5 0.5 {} {} re S\n",
        format_pt((width - 1.0).max(0.1)),
        format_pt((height - 1.0).max(0.1))
    ));
    if combo {
        let text = selected.join(", ");
        let per_line = (((width - 20.0).max(4.0)) / (size * 0.5)).floor().max(1.0) as usize;
        let shown: String = text.chars().take(per_line).collect();
        let baseline = ((height - size) / 2.0 + size * 0.2).max(1.0);
        out.push_str(&format!(
            "BT\n/{RESOURCE_NAME} {} Tf\n0 g\n2 {} Td\n{} Tj\nET\n",
            format_pt(size),
            format_pt(baseline),
            font.encode(&shown)
        ));
        out.push_str(&format!(
            "0.3 0.35 0.45 rg\n{} {} m\n{} {} l\n{} {} l\nf\n",
            format_pt(width - 12.0),
            format_pt(height / 2.0 + 2.0),
            format_pt(width - 6.0),
            format_pt(height / 2.0 + 2.0),
            format_pt(width - 9.0),
            format_pt(height / 2.0 - 2.0)
        ));
    } else {
        // List box: show the options that fit; selected rows get a tint.
        let line_height = size * 1.2;
        let max_lines = (((height - 4.0).max(1.0)) / line_height).floor().max(1.0) as usize;
        let mut y = height - size - 2.0;
        for option in options.iter().take(max_lines) {
            let is_selected = selected.iter().any(|value| value == &option.value);
            if is_selected {
                out.push_str(&format!(
                    "0.78 0.86 1 rg\n2 {} {} {} re f\n",
                    format_pt((y - size * 0.25).max(0.0)),
                    format_pt((width - 14.0).max(1.0)),
                    format_pt(line_height)
                ));
            }
            let shown: String = option
                .label
                .chars()
                .take((((width - 8.0).max(4.0)) / (size * 0.5)).floor().max(1.0) as usize)
                .collect();
            out.push_str(&format!(
                "BT\n/{RESOURCE_NAME} {} Tf\n0 g\n3 {} Td\n{} Tj\nET\n",
                format_pt(size),
                format_pt(y),
                font.encode(&shown)
            ));
            y -= line_height;
        }
    }
    out.push_str("Q\n");
    out
}

/// A checkbox/radio appearance: white box (square or circle), border, and a
/// check mark / dot when on.
pub(super) fn button_appearance_content(width: f64, height: f64, on: bool, round: bool) -> String {
    let side = width.min(height).max(4.0);
    let left = (width - side) / 2.0;
    let bottom = (height - side) / 2.0;
    let cx = width / 2.0;
    let cy = height / 2.0;
    let mut out = String::from("q\n1 1 1 rg\n");
    if round {
        let radius = (side - 3.0).max(1.0) / 2.0;
        let k = 0.5523 * radius;
        out.push_str(&circle_path(cx, cy, radius, k));
        out.push_str("f\n0.2 0.2 0.2 RG\n0.8 w\n");
        out.push_str(&circle_path(cx, cy, radius, k));
        out.push_str("S\n");
        if on {
            out.push_str("0.1 0.3 0.8 rg\n");
            out.push_str(&circle_path(cx, cy, radius * 0.5, k * 0.5));
            out.push_str("f\n");
        }
    } else {
        out.push_str(&format!(
            "{} {} {} {} re f\n0.2 0.2 0.2 RG\n0.8 w\n{} {} {} {} re S\n",
            format_pt(left + 0.5),
            format_pt(bottom + 0.5),
            format_pt((side - 1.0).max(0.1)),
            format_pt((side - 1.0).max(0.1)),
            format_pt(left + 0.5),
            format_pt(bottom + 0.5),
            format_pt((side - 1.0).max(0.1)),
            format_pt((side - 1.0).max(0.1))
        ));
        if on {
            out.push_str(&format!(
                "0.05 0.1 0.15 RG\n1.6 w\n1 J\n{} {} m\n{} {} l\n{} {} l\nS\n",
                format_pt(left + side * 0.22),
                format_pt(bottom + side * 0.52),
                format_pt(left + side * 0.42),
                format_pt(bottom + side * 0.28),
                format_pt(left + side * 0.78),
                format_pt(bottom + side * 0.72)
            ));
        }
    }
    out.push_str("Q\n");
    out
}

/// Four cubic Beziers around a circle, as a PDF path (caller draws/fills/Ss).
pub(super) fn circle_path(cx: f64, cy: f64, radius: f64, k: f64) -> String {
    format!(
        "{} {} m\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n",
        format_pt(cx + radius),
        format_pt(cy),
        format_pt(cx + radius),
        format_pt(cy + k),
        format_pt(cx + k),
        format_pt(cy + radius),
        format_pt(cx),
        format_pt(cy + radius),
        format_pt(cx - k),
        format_pt(cy + radius),
        format_pt(cx - radius),
        format_pt(cy + k),
        format_pt(cx - radius),
        format_pt(cy),
        format_pt(cx - radius),
        format_pt(cy - k),
        format_pt(cx - k),
        format_pt(cy - radius),
        format_pt(cx),
        format_pt(cy - radius),
        format_pt(cx + k),
        format_pt(cy - radius),
        format_pt(cx + radius),
        format_pt(cy - k),
        format_pt(cx + radius),
        format_pt(cy)
    )
}

/// Replaces a widget's `/AP` and sets its `/AS` (for button widgets).
pub(super) fn set_widget_ap(doc: &mut Document, widget_id: ObjectId, ap: Object) -> PdfResult<()> {
    with_object_dict(doc, widget_id, |dict| dict.set("AP", ap.clone()))
}

pub(super) fn set_widget_as(doc: &mut Document, widget_id: ObjectId, state: &str) -> PdfResult<()> {
    with_object_dict(doc, widget_id, |dict| dict.set("AS", Object::Name(state.as_bytes().to_vec())))
}

pub(super) fn widget_rect(doc: &Document, widget_id: ObjectId) -> Option<[f64; 4]> {
    let dict = doc.get_dictionary(widget_id).ok()?;
    rect_of(doc, dict)
}

/// Regenerates the appearance of a text or choice widget for its rect.
pub(super) fn regenerate_value_appearance(
    doc: &mut Document,
    widget_id: ObjectId,
    content: String,
    font: &TextFont,
) -> PdfResult<()> {
    let rect = widget_rect(doc, widget_id).unwrap_or([0.0, 0.0, 120.0, 20.0]);
    let (width, height) = rect_dims(rect);
    let stream_id = add_appearance_stream(doc, width, height, content, font);
    set_widget_ap(doc, widget_id, Object::Dictionary(dictionary! { "N" => Object::Reference(stream_id) }))
}

/// Regenerates checkbox/radio appearance streams: one per declared state plus
/// `/Off`, replacing any previous `/AP`.
pub(super) fn regenerate_button_appearance(
    doc: &mut Document,
    widget_id: ObjectId,
    on_states: &[String],
    on_state: Option<&str>,
    round: bool,
    font: &TextFont,
) -> PdfResult<()> {
    let rect = widget_rect(doc, widget_id).unwrap_or([0.0, 0.0, 14.0, 14.0]);
    let (width, height) = rect_dims(rect);
    let off_id =
        add_appearance_stream(doc, width, height, button_appearance_content(width, height, false, round), font);
    let on_id = add_appearance_stream(doc, width, height, button_appearance_content(width, height, true, round), font);
    let mut states = Dictionary::new();
    states.set(b"Off".to_vec(), Object::Reference(off_id));
    if on_states.is_empty() {
        states.set(b"Yes".to_vec(), Object::Reference(on_id));
    } else {
        for state in on_states {
            states.set(state.clone().into_bytes(), Object::Reference(on_id));
        }
    }
    let ap = dictionary! { "N" => Object::Dictionary(states) };
    set_widget_ap(doc, widget_id, Object::Dictionary(ap))?;
    match on_state {
        Some(state) if state != "Off" => set_widget_as(doc, widget_id, state)?,
        _ => set_widget_as(doc, widget_id, "Off")?,
    }
    Ok(())
}
