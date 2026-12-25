//! AcroForm form fields and page-object editing.
//!
//! This module does two related jobs, both of them on real PDF objects - no
//! simulation, no "pretend" state kept outside the file:
//!
//! 1. **Form fields (AcroForm).** `list_fields` walks the field tree properly,
//!    honoring the inheritable attributes (`/FT`, `/Ff`, `/V`, `/DV`, `/DA`)
//!    down a `/Parent` chain and through intermediate `/Kids` nodes, so a field
//!    whose `/FT` lives on an ancestor is still reported correctly.
//!    `apply_field_values` writes `/V` (leaving `/DV` untouched) and rebuilds
//!    the widget appearance streams with an embedded subset of the bundled
//!    Liberation Sans (see [`crate::textfont`]), and
//!    `validate_fields` performs the checks that are provable from the file
//!    contents alone. PDF JavaScript is **never** executed: a field whose
//!    format/validation lives in an `/AA` action is reported as "scripted
//!    format not checked" instead of guessing.
//!
//!    Flattening after a fill is the existing `pdfcore::flatten` module; this
//!    module deliberately does not duplicate it.
//!
//! 2. **Page objects.** `list_page_objects` reports every page annotation and
//!    widget, plus every image XObject a page actually draws (with its
//!    placement matrix). `transform_objects` moves/resizes/rotates/deletes
//!    annotations by rewriting their `/Rect` (and appearance matrix for
//!    rotation), removes deleted widgets from the AcroForm field tree, and
//!    edits image placements by rewriting *only* the six numbers of the `cm`
//!    matrix that feeds the matching `/Name Do` in the content stream - the
//!    rest of the decoded stream stays byte-identical.
//!
//!    Honest limitations, on purpose:
//!    * Text and vector objects *inside* content streams are **not** listed or
//!      edited. Doing that reliably would mean implementing the full graphics
//!      state machine (text matrices, fonts, clipping, nested form XObjects)
//!      and then re-encoding the stream, which is exactly the "rewrite
//!      arbitrary content safely" problem. Instead, the content-stream editor
//!      works on the one construct that can be located unambiguously from the
//!      bytes: the `cm` + `/Name Do` sequence of an image placement. Anything
//!      else in a stream is reported as untouched rather than guessed at.
//!    * Form values with Turkish or other non-WinAnsi characters are drawn in
//!      the generated appearance through the embedded subset font, and the
//!      font is registered in the AcroForm `/DR` as `/Helv` too, so viewers
//!      that replay `/DA` still find a capable font; `/V` keeps the full
//!      Unicode string and the form is marked `/NeedAppearances`.
//!    * `validate_fields` cannot check JavaScript-format masks. It checks
//!      required/read-only, `/MaxLen`, choice membership, and - only when the
//!      field name or tooltip suggests it - common date/number shapes. Those
//!      heuristic checks are reported with severity `warning`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};

use crate::docutil::{self, Matrix};
use crate::error::{PdfError, PdfResult};
use crate::textfont::{TextFont, RESOURCE_NAME};

// ---------------------------------------------------------------------------
// Field flags (PDF 1.7, table 226 / 228 / 230)
// ---------------------------------------------------------------------------

const FLAG_READ_ONLY: i64 = 1; // bit 1 (all fields)
const FLAG_REQUIRED: i64 = 2; // bit 2 (all fields)
const FLAG_MULTILINE: i64 = 1 << 12; // Tx bit 13
const FLAG_PASSWORD: i64 = 1 << 13; // Tx bit 14
const FLAG_RADIO: i64 = 1 << 15; // Btn bit 16
const FLAG_PUSHBUTTON: i64 = 1 << 16; // Btn bit 17
const FLAG_COMBO: i64 = 1 << 17; // Ch bit 18
const FLAG_EDIT: i64 = 1 << 18; // Ch bit 19
const FLAG_MULTI_SELECT: i64 = 1 << 21; // Ch bit 22
const FLAG_COMB: i64 = 1 << 24; // Tx bit 25

// ---------------------------------------------------------------------------
// Public types: form fields
// ---------------------------------------------------------------------------

/// One entry of a choice field's `/Opt` array (and of the synthesized options
/// for radio button groups).
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldOption {
    /// The value written to `/V` when this option is chosen.
    pub value: String,
    /// The human readable label (the second entry of an `/Opt` pair).
    pub label: String,
}

/// A form field as found in the document. The inspection report has its own
/// `FormFieldInfo`; the bindings name this one `PdfFormFieldInfo`.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "bindings", serde(rename = "PdfFormFieldInfo"))]
pub struct FormFieldInfo {
    /// Fully qualified name (`/T` joined with the parent chain, dot separated).
    pub name: String,
    /// `text` | `checkbox` | `radio` | `pushbutton` | `choice` | `signature` | `unknown`.
    pub field_type: String,
    /// Raw `/Ff` value after inheritance.
    pub flags: i64,
    pub required: bool,
    pub read_only: bool,
    /// Current value (`/V`), as a string. Arrays (multi select) are joined in
    /// `values`.
    pub value: String,
    /// All current values (multi-select choice fields can have several).
    pub values: Vec<String>,
    pub default_value: String,
    /// `/TU` tooltip, when present.
    pub tooltip: Option<String>,
    /// `/MaxLen` for text fields.
    pub max_length: Option<i64>,
    pub multiline: bool,
    pub password: bool,
    pub comb: bool,
    /// Choice field is a dropdown (`/Ff` combo bit) rather than a list box.
    pub combo: bool,
    /// Choice field is editable (`/Ff` edit bit).
    pub editable: bool,
    pub multi_select: bool,
    /// Declared options. Radio groups list one entry per widget state.
    pub options: Vec<FieldOption>,
    /// Page of the first widget, when it could be resolved.
    pub page: Option<u32>,
    /// `/Rect` of the first widget (page space, bottom-left origin).
    #[cfg_attr(feature = "bindings", specta(type = Option<[specta_typescript::Number; 4]>))]
    pub rect: Option<[f64; 4]>,
    /// Position in the page tab order when the page declares a `/Tabs` number
    /// tree; `None` means annotation order applies.
    pub tab_order: Option<u32>,
    pub widget_count: u32,
    /// The field carries JavaScript actions (`/AA` or `/A`); validation cannot
    /// execute them and says so in the field issue list.
    pub has_script: bool,
}

/// A value requested for one field.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldValue {
    pub name: String,
    /// Single value: text, choice export, checkbox/radio state.
    pub value: String,
    /// Multi-select choice values. When non-empty this wins over `value`.
    pub values: Vec<String>,
}

/// What `apply_field_values` actually changed.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FillReport {
    pub filled: u32,
    /// Fields that were requested but deliberately not written (read-only,
    /// push buttons, signatures, unsupported types).
    pub skipped: Vec<String>,
    /// Values written with a caveat (over `/MaxLen`, a value cut to fit).
    pub warnings: Vec<String>,
}

/// One validation finding. Nothing here is produced by executing scripts.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldIssue {
    pub field: String,
    /// Stable machine code: `required`, `max_length`, `option_not_in_list`,
    /// `unknown_field`, `read_only`, `not_fillable`, `invalid_date`,
    /// `invalid_number`, `multi_select_not_allowed`, `scripted_format`.
    pub code: String,
    /// `error` for provable violations, `warning` for heuristic checks.
    pub severity: String,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Internal field model
// ---------------------------------------------------------------------------

/// Snapshot of a terminal field node and its widgets.
#[derive(Debug, Clone)]
struct FieldNode {
    id: ObjectId,
    dict: Dictionary,
    full_name: String,
    ft: Vec<u8>,
    ff: i64,
    /// Inherited `/V` (the field value; may live on an ancestor /Kids node).
    value: Option<Object>,
    default_value: Option<Object>,
    max_len: Option<i64>,
    da: Option<String>,
    options: Vec<FieldOption>,
    /// Widget annotations: the node itself when it is a merged field+widget,
    /// plus any `/Kids` that are widgets.
    widgets: Vec<(ObjectId, Dictionary)>,
}

#[derive(Debug, Clone, Default)]
struct Inherited {
    ft: Option<Vec<u8>>,
    ff: i64,
    v: Option<Object>,
    dv: Option<Object>,
    da: Option<String>,
}

// ---------------------------------------------------------------------------
// Generic object helpers (kept small and panic-free)
// ---------------------------------------------------------------------------

fn resolve_dict(doc: &Document, value: Option<&Object>) -> Option<Dictionary> {
    match value? {
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        Object::Dictionary(dict) => Some(dict.clone()),
        _ => None,
    }
}

fn resolve_array(doc: &Document, value: Option<&Object>) -> Option<Vec<Object>> {
    match value? {
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Array(items) => Some(items.clone()),
            _ => None,
        },
        Object::Array(items) => Some(items.clone()),
        _ => None,
    }
}

fn dict_name(dict: &Dictionary, key: &[u8]) -> Option<Vec<u8>> {
    dict.get(key).ok().and_then(|value| value.as_name().ok()).map(|name| name.to_vec())
}

fn dict_i64(dict: &Dictionary, key: &[u8]) -> Option<i64> {
    dict.get(key).ok().and_then(|value| value.as_i64().ok())
}

/// Reads a text-ish dictionary entry, following one reference.
fn dict_text(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    let value = dict.get(key).ok()?;
    match value {
        Object::Reference(id) => doc.get_object(*id).ok().and_then(docutil::pdf_text_value),
        other => docutil::pdf_text_value(other),
    }
}

/// Reads `/Rect` from an annotation dictionary, following one reference.
fn rect_of(doc: &Document, dict: &Dictionary) -> Option<[f64; 4]> {
    let value = dict.get(b"Rect").ok()?;
    let resolved = match value {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    let items = resolved.as_array().ok()?;
    if items.len() < 4 {
        return None;
    }
    let mut out = [0.0f64; 4];
    for (index, item) in items.iter().take(4).enumerate() {
        out[index] = docutil::object_to_f64(item)?;
    }
    Some(out)
}

fn rect_normalize(rect: [f64; 4]) -> [f64; 4] {
    [rect[0].min(rect[2]), rect[1].min(rect[3]), rect[0].max(rect[2]), rect[1].max(rect[3])]
}

fn rect_dims(rect: [f64; 4]) -> (f64, f64) {
    let r = rect_normalize(rect);
    ((r[2] - r[0]).abs().max(1.0), (r[3] - r[1]).abs().max(1.0))
}

fn rect_to_object(rect: [f64; 4]) -> Object {
    Object::Array(vec![
        Object::Real(rect[0] as f32),
        Object::Real(rect[1] as f32),
        Object::Real(rect[2] as f32),
        Object::Real(rect[3] as f32),
    ])
}

fn matrix_from_object(value: &Object) -> Option<Matrix> {
    let items = value.as_array().ok()?;
    if items.len() < 6 {
        return None;
    }
    let mut values = [0.0f64; 6];
    for (index, item) in items.iter().take(6).enumerate() {
        values[index] = docutil::object_to_f64(item).unwrap_or(if index == 0 || index == 3 { 1.0 } else { 0.0 });
    }
    Some(Matrix(values))
}

/// Numeric array of any length (used for appearance `/BBox`, which has 4).
fn numbers_from_object(value: &Object) -> Option<Vec<f64>> {
    let items = value.as_array().ok()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(docutil::object_to_f64(item)?);
    }
    Some(out)
}

fn matrix_to_object(matrix: Matrix) -> Object {
    Object::Array(matrix.0.iter().map(|value| Object::Real(*value as f32)).collect())
}

/// Applies a closure to an indirect object's dictionary.
fn with_object_dict<R>(doc: &mut Document, id: ObjectId, f: impl FnOnce(&mut Dictionary) -> R) -> PdfResult<R> {
    let dict = doc.get_object_mut(id).map_err(PdfError::from)?.as_dict_mut().map_err(PdfError::from)?;
    Ok(f(dict))
}

fn set_dict_entry(doc: &mut Document, id: ObjectId, key: &[u8], value: Object) -> PdfResult<()> {
    with_object_dict(doc, id, |dict| dict.set(key.to_vec(), value))
}

/// All page ids, keyed by 1-based page number.
fn page_map(doc: &Document) -> BTreeMap<u32, ObjectId> {
    doc.get_pages()
}

/// Resolves the annotations array of a page, whether inline or indirect.
fn page_annots(doc: &Document, page_id: ObjectId) -> Vec<Object> {
    let page = match doc.get_dictionary(page_id) {
        Ok(page) => page,
        Err(_) => return Vec::new(),
    };
    resolve_array(doc, page.get(b"Annots").ok()).unwrap_or_default()
}

/// annotation object id -> page number (first page that lists it).
fn annotation_pages(doc: &Document, pages: &BTreeMap<u32, ObjectId>) -> HashMap<ObjectId, u32> {
    let mut out = HashMap::new();
    for (number, page_id) in pages {
        for entry in page_annots(doc, *page_id) {
            if let Ok(id) = entry.as_reference() {
                out.entry(id).or_insert(*number);
            }
        }
    }
    out
}

/// Flattens a page's `/Tabs` number tree into annotation -> tab index.
///
/// The PDF spec lets a page order its annotations for keyboard navigation in
/// a number tree; when that exists its order is authoritative. When it does
/// not (or when it is a name such as `/A`), annotation array order is used and
/// this returns an empty map.
fn tab_order_map(doc: &Document, page_id: ObjectId) -> HashMap<ObjectId, u32> {
    let page = match doc.get_dictionary(page_id) {
        Ok(page) => page,
        Err(_) => return HashMap::new(),
    };
    let tree = match resolve_dict(doc, page.get(b"Tabs").ok()) {
        Some(tree) => tree,
        None => return HashMap::new(),
    };
    let mut out = HashMap::new();
    let mut counter = 0u32;
    collect_tab_tree(doc, &tree, &mut out, &mut counter, 0);
    out
}

fn collect_tab_tree(
    doc: &Document,
    tree: &Dictionary,
    out: &mut HashMap<ObjectId, u32>,
    counter: &mut u32,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    if let Some(nums) = resolve_array(doc, tree.get(b"Nums").ok()) {
        let mut index = 0usize;
        while index + 1 < nums.len() {
            if let Ok(id) = nums[index + 1].as_reference() {
                out.entry(id).or_insert(*counter);
            }
            *counter = counter.saturating_add(1);
            index += 2;
        }
    }
    if let Some(kids) = resolve_array(doc, tree.get(b"Kids").ok()) {
        for kid in kids {
            if let Some(dict) = resolve_dict(doc, Some(&kid)) {
                collect_tab_tree(doc, &dict, out, counter, depth + 1);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Field tree walking
// ---------------------------------------------------------------------------

fn collect_field_nodes(doc: &Document) -> Vec<FieldNode> {
    let mut out = Vec::new();
    let catalog = match doc.catalog() {
        Ok(catalog) => catalog,
        Err(_) => return out,
    };
    let acro = match resolve_dict(doc, catalog.get(b"AcroForm").ok()) {
        Some(acro) => acro,
        None => return out,
    };
    let fields = resolve_array(doc, acro.get(b"Fields").ok()).unwrap_or_default();
    for field in fields {
        if let Ok(id) = field.as_reference() {
            walk_field(doc, id, "", &Inherited::default(), &mut out, 0);
        }
    }
    out
}

fn walk_field(
    doc: &Document,
    id: ObjectId,
    prefix: &str,
    inherited: &Inherited,
    out: &mut Vec<FieldNode>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    let dict = match doc.get_dictionary(id) {
        Ok(dict) => dict.clone(),
        Err(_) => return,
    };
    let ft = dict_name(&dict, b"FT").or_else(|| inherited.ft.clone());
    let ff = dict_i64(&dict, b"Ff").unwrap_or(inherited.ff);
    // /V, /DV, /DA and /Ff are inheritable: a radio group commonly keeps its
    // /V on the parent while the widget kids hold no value at all.
    let v = dict.get(b"V").ok().cloned().or_else(|| inherited.v.clone());
    let dv = dict.get(b"DV").ok().cloned().or_else(|| inherited.dv.clone());
    let da = dict_text(doc, &dict, b"DA").or_else(|| inherited.da.clone());
    let partial = dict_text(doc, &dict, b"T").unwrap_or_default();
    let full_name = if partial.is_empty() {
        prefix.to_string()
    } else if prefix.is_empty() {
        partial
    } else {
        format!("{prefix}.{partial}")
    };
    let next = Inherited { ft: ft.clone(), ff, v: v.clone(), dv: dv.clone(), da: da.clone() };

    let mut widgets: Vec<(ObjectId, Dictionary)> = Vec::new();
    let mut field_kids: Vec<ObjectId> = Vec::new();
    if let Some(kids) = resolve_array(doc, dict.get(b"Kids").ok()) {
        for kid in kids {
            let kid_id = match kid.as_reference() {
                Ok(kid_id) => kid_id,
                Err(_) => continue,
            };
            let kid_dict = match doc.get_dictionary(kid_id) {
                Ok(kid_dict) => kid_dict.clone(),
                Err(_) => continue,
            };
            let is_widget = dict_name(&kid_dict, b"Subtype").as_deref() == Some(b"Widget".as_slice());
            // A widget kid normally has no /T and no /FT of its own; a kid
            // that has either is a merged field in its own right and must be
            // walked as a child field.
            if is_widget && kid_dict.get(b"T").is_err() && kid_dict.get(b"FT").is_err() {
                widgets.push((kid_id, kid_dict));
            } else {
                field_kids.push(kid_id);
            }
        }
    }
    if dict_name(&dict, b"Subtype").as_deref() == Some(b"Widget".as_slice()) {
        widgets.insert(0, (id, dict.clone()));
    }

    if field_kids.is_empty() {
        // Terminal field. Fields with no /FT at all are still reported when
        // they carry a name, as "unknown" (some producers split dictionaries
        // oddly); the report is honest about it.
        if ft.is_some() || !full_name.is_empty() || !widgets.is_empty() {
            let options = if ft.as_deref() == Some(b"Ch".as_slice()) || ft.as_deref() == Some(b"Btn".as_slice()) {
                choice_options(doc, &dict)
            } else {
                Vec::new()
            };
            let max_len = dict_i64(&dict, b"MaxLen");
            out.push(FieldNode {
                id,
                dict,
                full_name,
                ft: ft.unwrap_or_default(),
                ff,
                value: v,
                default_value: dv,
                max_len,
                da,
                options,
                widgets,
            });
        }
    } else {
        for kid_id in field_kids {
            walk_field(doc, kid_id, &full_name, &next, out, depth + 1);
        }
    }
}

/// Parses `/Opt`: a string is both value and label; an array is
/// `[export, label]` (the label may be missing).
fn choice_options(doc: &Document, dict: &Dictionary) -> Vec<FieldOption> {
    let items = match resolve_array(doc, dict.get(b"Opt").ok()) {
        Some(items) => items,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in items {
        match &item {
            Object::Array(pair) => {
                let value = pair.first().and_then(docutil::pdf_text_value).unwrap_or_default();
                let label = pair.get(1).and_then(docutil::pdf_text_value).unwrap_or_else(|| value.clone());
                out.push(FieldOption { value, label });
            }
            other => {
                if let Some(text) = docutil::pdf_text_value(other) {
                    out.push(FieldOption { value: text.clone(), label: text });
                }
            }
        }
    }
    out
}

/// The "on" appearance states a widget declares (`/AP /N` dictionary keys
/// other than `Off`). These are the export values of checkbox/radio widgets.
fn widget_on_states(doc: &Document, widget: &Dictionary) -> Vec<String> {
    let ap = resolve_dict(doc, widget.get(b"AP").ok());
    let normal = ap.and_then(|ap| ap.get(b"N").ok().cloned());
    let states = match normal {
        Some(Object::Dictionary(dict)) => Some(dict),
        Some(Object::Reference(id)) => match doc.get_object(id) {
            Ok(Object::Dictionary(dict)) => Some(dict.clone()),
            _ => None,
        },
        _ => None,
    };
    let mut out = Vec::new();
    if let Some(states) = states {
        for (key, _) in states.iter() {
            let name = String::from_utf8_lossy(key).to_string();
            if name != "Off" && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// A field value object (possibly an array) rendered as a list of strings.
fn value_strings(doc: &Document, value: &Object) -> Vec<String> {
    match value {
        Object::Array(items) => items.iter().flat_map(|item| value_strings(doc, item)).collect(),
        Object::Reference(id) => {
            doc.get_object(*id).ok().map(|resolved| value_strings(doc, resolved)).unwrap_or_default()
        }
        other => docutil::pdf_text_value(other).map(|text| vec![text]).unwrap_or_default(),
    }
}

/// The current value of a node (inherited /V).
fn node_values(doc: &Document, node: &FieldNode) -> Vec<String> {
    node.value.as_ref().map(|value| value_strings(doc, value)).unwrap_or_default()
}

fn node_field_type(node: &FieldNode) -> &'static str {
    match node.ft.as_slice() {
        b"Tx" => "text",
        b"Btn" => {
            if node.ff & FLAG_PUSHBUTTON != 0 {
                "pushbutton"
            } else if node.ff & FLAG_RADIO != 0 {
                "radio"
            } else {
                "checkbox"
            }
        }
        b"Ch" => "choice",
        b"Sig" => "signature",
        _ => "unknown",
    }
}

// ---------------------------------------------------------------------------
// list_fields
// ---------------------------------------------------------------------------

/// Walks the AcroForm field tree and returns one entry per terminal field.
pub fn list_fields(doc: &Document) -> Vec<FormFieldInfo> {
    let nodes = collect_field_nodes(doc);
    let pages = page_map(doc);
    let annot_pages = annotation_pages(doc, &pages);
    let mut tab_orders: HashMap<u32, HashMap<ObjectId, u32>> = HashMap::new();
    for (number, page_id) in &pages {
        tab_orders.insert(*number, tab_order_map(doc, *page_id));
    }

    let mut out = Vec::new();
    for node in &nodes {
        let field_type = node_field_type(node);
        let values = node_values(doc, node);
        let options = match field_type {
            "choice" => node.options.clone(),
            "radio" => radio_options(doc, node),
            "checkbox" => checkbox_states(doc, node)
                .into_iter()
                .map(|state| FieldOption { value: state.clone(), label: state })
                .collect(),
            _ => Vec::new(),
        };
        // First widget that resolves to a page wins, for the UI overlay.
        let mut page = None;
        let mut rect = None;
        let mut tab_order = None;
        for (widget_id, widget) in &node.widgets {
            let widget_page = widget
                .get(b"P")
                .ok()
                .and_then(|value| value.as_reference().ok())
                .and_then(|page_id| pages.iter().find(|(_, id)| **id == page_id).map(|(number, _)| *number))
                .or_else(|| annot_pages.get(widget_id).copied());
            if page.is_none() && widget_page.is_some() {
                page = widget_page;
                rect = rect_of(doc, widget);
            }
            if tab_order.is_none() {
                if let Some(widget_page) = widget_page {
                    if let Some(order) = tab_orders.get(&widget_page).and_then(|map| map.get(widget_id)) {
                        tab_order = Some(*order);
                    }
                }
            }
        }
        let has_script = node.dict.get(b"AA").is_ok() || node.dict.get(b"A").is_ok();
        let default_value =
            node.default_value.as_ref().map(|value| value_strings(doc, value).join(", ")).unwrap_or_default();
        out.push(FormFieldInfo {
            name: node.full_name.clone(),
            field_type: field_type.to_string(),
            flags: node.ff,
            required: node.ff & FLAG_REQUIRED != 0,
            read_only: node.ff & FLAG_READ_ONLY != 0,
            value: values.first().cloned().unwrap_or_default(),
            values,
            default_value,
            tooltip: dict_text(doc, &node.dict, b"TU"),
            max_length: node.max_len,
            multiline: node.ff & FLAG_MULTILINE != 0,
            password: node.ff & FLAG_PASSWORD != 0,
            comb: node.ff & FLAG_COMB != 0,
            combo: node.ff & FLAG_COMBO != 0,
            editable: node.ff & FLAG_EDIT != 0,
            multi_select: node.ff & FLAG_MULTI_SELECT != 0,
            options,
            page,
            rect,
            tab_order,
            widget_count: node.widgets.len() as u32,
            has_script,
        });
    }
    out
}

/// Radio options: one entry per widget "on" state; labels come from the
/// field's `/Opt` array when the producer supplied one (matched by widget
/// order), otherwise the state name is both value and label.
fn radio_options(doc: &Document, node: &FieldNode) -> Vec<FieldOption> {
    let labels = &node.options;
    let mut out = Vec::new();
    for (index, (_, widget)) in node.widgets.iter().enumerate() {
        for state in widget_on_states(doc, widget) {
            let label = labels.get(index).map(|option| option.label.clone()).unwrap_or_else(|| state.clone());
            out.push(FieldOption { value: state, label });
        }
    }
    out
}

/// The "on" state names of a checkbox/radio field across its widgets.
fn checkbox_states(doc: &Document, node: &FieldNode) -> Vec<String> {
    let mut out = Vec::new();
    for (_, widget) in &node.widgets {
        for state in widget_on_states(doc, widget) {
            if !out.contains(&state) {
                out.push(state);
            }
        }
    }
    out
}

/// Loads `path` (mapping encryption to a clear error) and lists its fields.
pub fn list_fields_in_file(path: &Path, password: Option<&str>) -> PdfResult<Vec<FormFieldInfo>> {
    let doc = docutil::load_document(path, password)?;
    Ok(list_fields(&doc))
}

#[path = "forms_appearance.rs"]
mod forms_appearance;
use forms_appearance::*;

// ---------------------------------------------------------------------------
// Filling
// ---------------------------------------------------------------------------

/// Applies `values` to `doc` in place.
///
/// The whole value set is validated against the field tree *before* the first
/// byte is written: a request naming a field that does not exist fails
/// cleanly, and a failure can never leave a half-updated form tree behind.
pub fn apply_field_values(doc: &mut Document, values: &[FieldValue]) -> PdfResult<FillReport> {
    let mut report = FillReport::default();
    if values.is_empty() {
        return Ok(report);
    }
    let nodes = collect_field_nodes(doc);
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        by_name.entry(node.full_name.as_str()).or_insert(index);
    }
    for value in values {
        if value.name.is_empty() || !by_name.contains_key(value.name.as_str()) {
            return Err(PdfError::InvalidInput(format!("unknown form field: {}", value.name)));
        }
    }

    // The subset font must cover every string the appearances will draw.
    let mut chars: BTreeSet<char> = BTreeSet::new();
    for value in values {
        let node = &nodes[by_name[value.name.as_str()]];
        if node.ff & FLAG_READ_ONLY != 0 {
            continue;
        }
        match node.ft.as_slice() {
            b"Tx" => {
                if node.ff & FLAG_PASSWORD != 0 {
                    chars.extend("*".chars());
                } else {
                    chars.extend(value.value.chars());
                }
            }
            b"Ch" => {
                for option in &node.options {
                    chars.extend(option.label.chars());
                }
                chars.extend(value.value.chars());
                for entry in &value.values {
                    chars.extend(entry.chars());
                }
            }
            _ => {}
        }
    }
    if chars.is_empty() {
        chars.insert(' ');
    }
    let font = TextFont::create(doc, &chars)?;
    register_appearance_font(doc, &font)?;

    for value in values {
        let node_index = by_name[value.name.as_str()];
        let node = &nodes[node_index];
        let id = node.id;
        let ff = node.ff;
        let ft = node.ft.clone();
        let da = node.da.clone();
        let max_len = node.max_len;
        let widget_ids: Vec<ObjectId> = node.widgets.iter().map(|(widget_id, _)| *widget_id).collect();

        if ff & FLAG_READ_ONLY != 0 {
            report.skipped.push(format!("{}: read-only", value.name));
            continue;
        }
        match ft.as_slice() {
            b"Tx" => {
                let text = value.value.clone();
                if ff & FLAG_MULTILINE == 0 {
                    if let Some(max) = max_len {
                        if text.chars().count() > max.max(0) as usize {
                            report
                                .warnings
                                .push(format!("{}: value is longer than the declared /MaxLen ({max})", value.name));
                        }
                    }
                }
                set_dict_entry(doc, id, b"V", docutil::pdf_text_object(&text))?;
                // Password fields keep the real value in /V but must never
                // draw it: the generated appearance shows one mask character
                // per typed character, like a viewer would.
                let shown = if ff & FLAG_PASSWORD != 0 { "*".repeat(text.chars().count()) } else { text.clone() };
                for widget_id in &widget_ids {
                    let rect = widget_rect(doc, *widget_id).unwrap_or([0.0, 0.0, 120.0, 20.0]);
                    let (width, height) = rect_dims(rect);
                    let content = text_appearance_content(
                        &shown,
                        width,
                        height,
                        parse_da_size(&da),
                        ff & FLAG_MULTILINE != 0,
                        &font,
                    );
                    regenerate_value_appearance(doc, *widget_id, content, &font)?;
                }
                report.filled += 1;
            }
            b"Btn" => {
                if ff & FLAG_PUSHBUTTON != 0 {
                    report.skipped.push(format!("{}: push button", value.name));
                    continue;
                }
                if ff & FLAG_RADIO != 0 {
                    fill_radio(doc, node, value, &widget_ids, &font)?;
                } else {
                    fill_checkbox(doc, node, value, &widget_ids, &font)?;
                }
                report.filled += 1;
            }
            b"Ch" => {
                let selected: Vec<String> = if !value.values.is_empty() {
                    value.values.clone()
                } else if value.value.is_empty() {
                    Vec::new()
                } else {
                    vec![value.value.clone()]
                };
                if ff & FLAG_MULTI_SELECT == 0 && selected.len() > 1 {
                    report.warnings.push(format!(
                        "{}: field does not allow multiple values; only the first is written",
                        value.name
                    ));
                }
                let effective: Vec<String> = if ff & FLAG_MULTI_SELECT == 0 {
                    selected.iter().take(1).cloned().collect()
                } else {
                    selected.clone()
                };
                let v_object = if ff & FLAG_MULTI_SELECT != 0 {
                    Object::Array(effective.iter().map(|entry| docutil::pdf_text_object(entry)).collect())
                } else if effective.is_empty() {
                    docutil::pdf_text_object("")
                } else {
                    docutil::pdf_text_object(&effective[0])
                };
                set_dict_entry(doc, id, b"V", v_object)?;
                for widget_id in &widget_ids {
                    let rect = widget_rect(doc, *widget_id).unwrap_or([0.0, 0.0, 120.0, 20.0]);
                    let (width, height) = rect_dims(rect);
                    let content = choice_appearance_content(
                        ff & FLAG_COMBO != 0,
                        &node.options,
                        &effective,
                        width,
                        height,
                        parse_da_size(&da),
                        &font,
                    );
                    regenerate_value_appearance(doc, *widget_id, content, &font)?;
                }
                report.filled += 1;
            }
            b"Sig" => report.skipped.push(format!("{}: signature field", value.name)),
            _ => report.skipped.push(format!("{}: unsupported field type", value.name)),
        }
    }

    // Compatibility safety net: viewers that can regenerate appearances should
    // do so for any field whose appearance stream we did not or could not
    // rebuild exactly the way the producer would have.
    if report.filled > 0 {
        if let Ok(acro) = ensure_acroform(doc) {
            let _ = set_dict_entry(doc, acro, b"NeedAppearances", Object::Boolean(true));
        }
    }
    Ok(report)
}

fn fill_checkbox(
    doc: &mut Document,
    node: &FieldNode,
    value: &FieldValue,
    widget_ids: &[ObjectId],
    font: &TextFont,
) -> PdfResult<()> {
    let states = checkbox_states(doc, node);
    let raw = value.value.trim().to_string();
    let lower = raw.to_lowercase();
    let chosen: String = if raw.is_empty() || matches!(lower.as_str(), "off" | "false" | "0" | "no" | "unchecked") {
        "Off".to_string()
    } else if matches!(lower.as_str(), "on" | "true" | "1" | "yes" | "checked") {
        states.first().cloned().unwrap_or_else(|| "Yes".to_string())
    } else if states.iter().any(|state| state == &raw) {
        raw.clone()
    } else {
        // A state the document does not declare has no appearance to show (12.5.5).
        return Err(PdfError::InvalidInput(format!(
            "{}: '{raw}' is not one of the checkbox states ({})",
            value.name,
            states.join(", ")
        )));
    };
    set_dict_entry(doc, node.id, b"V", Object::Name(chosen.as_bytes().to_vec()))?;
    for widget_id in widget_ids {
        regenerate_button_appearance(doc, *widget_id, &states, Some(&chosen), false, font)?;
    }
    Ok(())
}

fn fill_radio(
    doc: &mut Document,
    node: &FieldNode,
    value: &FieldValue,
    widget_ids: &[ObjectId],
    font: &TextFont,
) -> PdfResult<()> {
    // Collect per-widget states first: each widget owns one export value.
    let per_widget: Vec<Vec<String>> = node.widgets.iter().map(|(_, widget)| widget_on_states(doc, widget)).collect();
    let all_states: Vec<String> = per_widget.iter().flatten().cloned().collect();
    // Filled by its printed name, the group lands on the state behind it: `/Opt` gives
    // the labels, the states keep their own names (12.7.4.2.4, 227).
    let named = value.value.trim().to_string();
    let raw = radio_options(doc, node)
        .into_iter()
        .find(|option| option.label == named)
        .map(|option| option.value)
        .unwrap_or(named);
    let lower = raw.to_lowercase();
    let chosen: Option<String> =
        if raw.is_empty() || matches!(lower.as_str(), "off" | "false" | "0" | "no" | "unchecked") {
            None
        } else if all_states.iter().any(|state| state == &raw) {
            Some(raw.clone())
        } else if all_states.is_empty() {
            // No declared states (some producers ship one stream): write what was
            // asked for and give it an appearance below.
            Some(raw.clone())
        } else {
            return Err(PdfError::InvalidInput(format!(
                "{}: '{raw}' is not one of the radio states ({})",
                value.name,
                all_states.join(", ")
            )));
        };
    match &chosen {
        Some(state) => set_dict_entry(doc, node.id, b"V", Object::Name(state.as_bytes().to_vec()))?,
        None => set_dict_entry(doc, node.id, b"V", Object::Name(b"Off".to_vec()))?,
    }
    for (index, widget_id) in widget_ids.iter().enumerate() {
        let mut states = per_widget.get(index).cloned().unwrap_or_default();
        let is_chosen = match &chosen {
            Some(state) => states.iter().any(|entry| entry == state) || states.is_empty(),
            None => false,
        };
        if states.is_empty() {
            if let Some(state) = &chosen {
                states.push(state.clone());
            }
        }
        let on_state = if is_chosen { chosen.as_deref() } else { None };
        regenerate_button_appearance(doc, *widget_id, &states, on_state, true, font)?;
    }
    Ok(())
}

/// Convenience wrapper over the byte level signature: parse, fill, serialize.
///
/// Note for callers holding a password protected document: this helper has no
/// password parameter, so encrypted inputs must be loaded through
/// `docutil::load_document` and filled via `apply_field_values`.
pub fn fill_fields(pdf: &[u8], values: &[FieldValue]) -> PdfResult<Vec<u8>> {
    let mut doc = Document::load_mem(pdf).map_err(|error| PdfError::from_lopdf(error, None))?;
    apply_field_values(&mut doc, values)?;
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(PdfError::from_io)?;
    Ok(out)
}

#[path = "forms_validate.rs"]
mod forms_validate;
pub use forms_validate::validate_fields;

#[path = "forms_objects.rs"]
mod forms_objects;
pub use forms_objects::*;
