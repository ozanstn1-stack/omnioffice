//! Page object listing and transform editing (annotations, widgets, images).

use super::*;

// ---------------------------------------------------------------------------
// Page object listing
// ---------------------------------------------------------------------------

/// One annotation, widget or image placement on a page.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PageObjectInfo {
    pub page: u32,
    /// Stable position within the page's object list (annotations first, then
    /// drawn images in content order). This is the key `ObjectEdit` uses.
    pub index: u32,
    /// `annotation` | `widget` | `image`.
    pub kind: String,
    /// Annotation `/Subtype`, or `Image`.
    pub subtype: String,
    /// `"object generation"` for indirect annotations; `None` for inline ones.
    pub id: Option<String>,
    /// Page-space bounding box, bottom-left origin (`/Rect`, or the placed
    /// image's bounding box).
    #[cfg_attr(feature = "bindings", specta(type = [specta_typescript::Number; 4]))]
    pub rect: [f64; 4],
    /// Placement matrix for images (unit square -> page space).
    #[cfg_attr(feature = "bindings", specta(type = Option<[specta_typescript::Number; 6]>))]
    pub matrix: Option<[f64; 6]>,
    /// Resource name of the image (`/Im0`), when the object is an image.
    pub resource_name: Option<String>,
    /// Field name for widget annotations.
    pub field_name: Option<String>,
    /// Annotation `/Contents` (truncated).
    pub contents: String,
    /// Annotation `/F` flags.
    pub flags: i64,
    pub hidden: bool,
    pub tab_order: Option<u32>,
}

/// One `cm` + `/Name Do` placement of an image XObject.
#[derive(Debug, Clone)]
struct ImagePlacement {
    stream_id: ObjectId,
    name: String,
    /// Full CTM at `Do` time (unit square -> page space).
    matrix: Matrix,
    /// The `cm` that produced the current CTM, when it is patchable in place.
    last_cm: Option<(Matrix, Vec<(usize, usize)>)>,
    /// Byte range of the `Do` operator (and of the name token) in the stream.
    name_range: (usize, usize),
    do_range: (usize, usize),
}

#[derive(Debug, Clone, Copy)]
enum AnnotsStorage {
    Inline,
    Array(ObjectId),
}

fn annots_storage(doc: &Document, page_id: ObjectId) -> Option<(AnnotsStorage, Vec<Object>)> {
    let page = doc.get_dictionary(page_id).ok()?;
    match page.get(b"Annots").ok()? {
        Object::Array(items) => Some((AnnotsStorage::Inline, items.clone())),
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Array(items) => Some((AnnotsStorage::Array(*id), items.clone())),
            _ => None,
        },
        _ => None,
    }
}

/// Stable handle for one annotation entry (indirect or inline).
#[derive(Debug, Clone, Copy)]
enum AnnotHandle {
    Ref(ObjectId),
    Inline { page_id: ObjectId, position: usize },
}

#[derive(Debug, Clone)]
enum PageObjectEntry {
    Annot { handle: AnnotHandle, dict: Dictionary },
    Image { placement: ImagePlacement },
}

/// Enumerates objects on a page in the exact order `list_page_objects`
/// reports them, so `ObjectEdit.index` is stable across list and edit calls.
fn page_object_entries(doc: &Document, page_id: ObjectId) -> Vec<PageObjectEntry> {
    let mut out = Vec::new();
    if let Some((_, items)) = annots_storage(doc, page_id) {
        for (position, entry) in items.iter().enumerate() {
            match entry {
                Object::Reference(id) => {
                    if let Ok(dict) = doc.get_dictionary(*id) {
                        out.push(PageObjectEntry::Annot { handle: AnnotHandle::Ref(*id), dict: dict.clone() });
                    }
                }
                Object::Dictionary(dict) => {
                    // Inline dictionaries are addressed by their position in
                    // the page's annotation array, whichever way it is stored.
                    out.push(PageObjectEntry::Annot {
                        handle: AnnotHandle::Inline { page_id, position },
                        dict: dict.clone(),
                    });
                }
                _ => {}
            }
        }
    }
    for placement in image_placements(doc, page_id) {
        out.push(PageObjectEntry::Image { placement });
    }
    out
}

/// Lists every annotation, widget and drawn image on every page.
pub fn list_page_objects(doc: &Document) -> Vec<PageObjectInfo> {
    let pages = page_map(doc);
    let mut out = Vec::new();
    for (page_number, page_id) in &pages {
        let tabs = tab_order_map(doc, *page_id);
        for (index, entry) in page_object_entries(doc, *page_id).into_iter().enumerate() {
            match entry {
                PageObjectEntry::Annot { handle, dict } => {
                    let subtype = dict_name(&dict, b"Subtype")
                        .map(|name| String::from_utf8_lossy(&name).to_string())
                        .unwrap_or_else(|| "Annotation".to_string());
                    let flags = dict_i64(&dict, b"F").unwrap_or(0);
                    let id = match handle {
                        AnnotHandle::Ref(id) => Some(format!("{} {}", id.0, id.1)),
                        AnnotHandle::Inline { .. } => None,
                    };
                    let contents = dict_text(doc, &dict, b"Contents").unwrap_or_default();
                    out.push(PageObjectInfo {
                        page: *page_number,
                        index: index as u32,
                        kind: if subtype == "Widget" { "widget".into() } else { "annotation".into() },
                        subtype,
                        id,
                        rect: rect_of(doc, &dict).unwrap_or([0.0, 0.0, 0.0, 0.0]),
                        matrix: None,
                        resource_name: None,
                        field_name: dict_text(doc, &dict, b"T"),
                        contents: contents.chars().take(160).collect(),
                        flags,
                        hidden: flags & 2 != 0,
                        tab_order: match handle {
                            AnnotHandle::Ref(id) => tabs.get(&id).copied(),
                            AnnotHandle::Inline { .. } => None,
                        },
                    });
                }
                PageObjectEntry::Image { placement } => {
                    out.push(PageObjectInfo {
                        page: *page_number,
                        index: index as u32,
                        kind: "image".into(),
                        subtype: "Image".into(),
                        id: Some(format!("{} {}", placement.stream_id.0, placement.stream_id.1)),
                        rect: matrix_bbox(placement.matrix),
                        matrix: Some(placement.matrix.0),
                        resource_name: Some(placement.name.clone()),
                        field_name: None,
                        contents: String::new(),
                        flags: 0,
                        hidden: false,
                        tab_order: None,
                    });
                }
            }
        }
    }
    out
}

/// Loads `path` (mapping encryption to a clear error) and lists page objects.
pub fn list_page_objects_in_file(path: &Path, password: Option<&str>) -> PdfResult<Vec<PageObjectInfo>> {
    let doc = docutil::load_document(path, password)?;
    Ok(list_page_objects(&doc))
}

fn matrix_bbox(matrix: Matrix) -> [f64; 4] {
    let corners = [matrix.apply(0.0, 0.0), matrix.apply(1.0, 0.0), matrix.apply(0.0, 1.0), matrix.apply(1.0, 1.0)];
    let min_x = corners.iter().map(|corner| corner.0).fold(f64::MAX, f64::min);
    let max_x = corners.iter().map(|corner| corner.0).fold(f64::MIN, f64::max);
    let min_y = corners.iter().map(|corner| corner.1).fold(f64::MAX, f64::min);
    let max_y = corners.iter().map(|corner| corner.1).fold(f64::MIN, f64::max);
    [min_x, min_y, max_x, max_y]
}

// ---------------------------------------------------------------------------
// A tiny content-stream scanner
//
// Full content stream parsing is out of scope; this scanner understands just
// enough to follow the CTM through q/Q/cm and find `/Name Do`, while skipping
// strings, arrays and dictionaries so nothing inside them is mistaken for an
// operator. It never recurses and never allocates per byte.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Number(f64),
    Name(Vec<u8>),
    Operator(Vec<u8>),
    Other,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    start: usize,
    end: usize,
}

fn is_content_whitespace(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_content_delimiter(byte: u8) -> bool {
    is_content_whitespace(byte) || matches!(byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

fn skip_literal_string(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    let mut depth = 1i32;
    while index < bytes.len() && depth > 0 {
        match bytes[index] {
            b'\\' => index += 2,
            b'(' => {
                depth += 1;
                index += 1;
            }
            b')' => {
                depth -= 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    index.min(bytes.len())
}

fn skip_hex_string(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() && bytes[index] != b'>' {
        index += 1;
    }
    (index + 1).min(bytes.len())
}

/// Skips a balanced `[...]` or `<<...>>` construct.
fn skip_balanced(bytes: &[u8], start: usize) -> usize {
    let mut stack: Vec<u8> = Vec::new();
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            b'(' => {
                index = skip_literal_string(bytes, index);
                continue;
            }
            b'<' if bytes.get(index + 1) == Some(&b'<') => {
                stack.push(b'<');
                index += 2;
                continue;
            }
            b'<' => {
                index = skip_hex_string(bytes, index);
                continue;
            }
            b'[' => {
                stack.push(b'[');
                index += 1;
                continue;
            }
            b']' => {
                stack.pop();
                index += 1;
                if stack.is_empty() {
                    return index;
                }
                continue;
            }
            b'>' if bytes.get(index + 1) == Some(&b'>') => {
                stack.pop();
                index += 2;
                if stack.is_empty() {
                    return index;
                }
                continue;
            }
            b'%' => {
                while index < bytes.len() && bytes[index] != b'\n' && bytes[index] != b'\r' {
                    index += 1;
                }
                continue;
            }
            _ => index += 1,
        }
    }
    index.min(bytes.len())
}

fn scan_content(bytes: &[u8]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if is_content_whitespace(byte) {
            index += 1;
            continue;
        }
        if byte == b'%' {
            while index < bytes.len() && bytes[index] != b'\n' && bytes[index] != b'\r' {
                index += 1;
            }
            continue;
        }
        if byte == b'(' {
            let start = index;
            index = skip_literal_string(bytes, index);
            tokens.push(Token { kind: TokenKind::Other, start, end: index });
            continue;
        }
        if byte == b'[' || (byte == b'<' && bytes.get(index + 1) == Some(&b'<')) {
            let start = index;
            index = skip_balanced(bytes, index);
            tokens.push(Token { kind: TokenKind::Other, start, end: index });
            continue;
        }
        if byte == b'<' {
            let start = index;
            index = skip_hex_string(bytes, index);
            tokens.push(Token { kind: TokenKind::Other, start, end: index });
            continue;
        }
        if byte == b'/' {
            let start = index;
            index += 1;
            while index < bytes.len() && !is_content_delimiter(bytes[index]) {
                index += 1;
            }
            tokens.push(Token { kind: TokenKind::Name(bytes[start + 1..index].to_vec()), start, end: index });
            continue;
        }
        if byte.is_ascii_digit() || byte == b'+' || byte == b'-' || byte == b'.' {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_digit() || matches!(bytes[index], b'+' | b'-' | b'.' | b'e' | b'E'))
            {
                index += 1;
            }
            let parsed = std::str::from_utf8(&bytes[start..index]).ok().and_then(|text| text.parse::<f64>().ok());
            match parsed {
                Some(value) => tokens.push(Token { kind: TokenKind::Number(value), start, end: index }),
                None => tokens.push(Token { kind: TokenKind::Other, start, end: index }),
            }
            continue;
        }
        if !is_content_delimiter(byte) {
            let start = index;
            while index < bytes.len() && !is_content_delimiter(bytes[index]) {
                index += 1;
            }
            tokens.push(Token { kind: TokenKind::Operator(bytes[start..index].to_vec()), start, end: index });
            continue;
        }
        index += 1;
    }
    // Drop inline image payloads (`BI ... ID <binary> EI`): the binary bytes
    // between ID and EI are not content stream syntax and must never be
    // interpreted as `/Name Do` or `cm` operands.
    let mut filtered = Vec::with_capacity(tokens.len());
    let mut inline = false;
    for token in tokens {
        if inline {
            if let TokenKind::Operator(operator) = &token.kind {
                if operator == b"EI" {
                    inline = false;
                }
            }
            continue;
        }
        if let TokenKind::Operator(operator) = &token.kind {
            if operator == b"BI" {
                inline = true;
                continue;
            }
        }
        filtered.push(token);
    }
    filtered
}

/// Resource names of image XObjects referenced by a page.
fn page_image_xobjects(doc: &Document, page_id: ObjectId) -> Vec<(String, ObjectId)> {
    let resources = match doc.get_page_resources(page_id) {
        Ok((Some(resources), _)) => resources.clone(),
        _ => match doc.get_dictionary(page_id) {
            Ok(page) => match resolve_dict(doc, page.get(b"Resources").ok()) {
                Some(resources) => resources,
                None => return Vec::new(),
            },
            Err(_) => return Vec::new(),
        },
    };
    let xobjects = match resolve_dict(doc, resources.get(b"XObject").ok()) {
        Some(xobjects) => xobjects,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for (key, value) in xobjects.iter() {
        let id = match value {
            Object::Reference(id) => *id,
            _ => continue,
        };
        let is_image = matches!(
            doc.get_object(id),
            Ok(Object::Stream(stream))
                if stream.dict.get(b"Subtype").ok().and_then(|value| value.as_name().ok()) == Some(b"Image".as_slice())
        );
        if is_image {
            out.push((String::from_utf8_lossy(key).to_string(), id));
        }
    }
    out
}

fn decoded_stream_bytes(doc: &Document, stream_id: ObjectId) -> Option<Vec<u8>> {
    match doc.get_object(stream_id) {
        Ok(Object::Stream(stream)) => stream.decompressed_content().ok(),
        _ => None,
    }
}

/// Finds every image draw in a page's content streams, tracking the CTM.
fn image_placements(doc: &Document, page_id: ObjectId) -> Vec<ImagePlacement> {
    let images: HashMap<String, ObjectId> = page_image_xobjects(doc, page_id).into_iter().collect();
    if images.is_empty() {
        return Vec::new();
    }
    let stream_ids = doc.get_page_contents(page_id);
    let mut out = Vec::new();
    let mut ctm = Matrix::IDENTITY;
    let mut last_cm: Option<(Matrix, Vec<(usize, usize)>)> = None;
    let mut stack: Vec<(Matrix, Option<(Matrix, Vec<(usize, usize)>)>)> = Vec::new();

    for stream_id in stream_ids {
        let bytes = match decoded_stream_bytes(doc, stream_id) {
            Some(bytes) => bytes,
            None => continue,
        };
        let tokens = scan_content(&bytes);
        for (index, token) in tokens.iter().enumerate() {
            let operator = match &token.kind {
                TokenKind::Operator(operator) => operator.as_slice(),
                _ => continue,
            };
            match operator {
                b"q" => stack.push((ctm, last_cm.clone())),
                b"Q" => {
                    if let Some((previous, previous_cm)) = stack.pop() {
                        ctm = previous;
                        last_cm = previous_cm;
                    }
                }
                b"cm" => {
                    if index >= 6 {
                        let operands = &tokens[index - 6..index];
                        let values: Option<Vec<f64>> = operands
                            .iter()
                            .map(|operand| match operand.kind {
                                TokenKind::Number(value) => Some(value),
                                _ => None,
                            })
                            .collect();
                        if let Some(values) = values {
                            let matrix = Matrix([values[0], values[1], values[2], values[3], values[4], values[5]]);
                            ctm = matrix.mul(ctm);
                            last_cm =
                                Some((matrix, operands.iter().map(|operand| (operand.start, operand.end)).collect()));
                        }
                    }
                }
                b"Do" if index >= 1 => {
                    if let TokenKind::Name(name) = &tokens[index - 1].kind {
                        let name = String::from_utf8_lossy(name).to_string();
                        if images.contains_key(&name) {
                            out.push(ImagePlacement {
                                stream_id,
                                name,
                                matrix: ctm,
                                last_cm: last_cm.clone(),
                                name_range: (tokens[index - 1].start, tokens[index - 1].end),
                                do_range: (token.start, token.end),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn format_number(value: f64) -> String {
    let rounded = value.round();
    if (value - rounded).abs() < 1e-9 {
        return format!("{}", rounded as i64);
    }
    let text = format!("{value:.4}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Replaces the six matrix operands with new values, byte-identical elsewhere.
fn rewrite_matrix_bytes(bytes: &[u8], ranges: &[(usize, usize)], values: [f64; 6]) -> Option<Vec<u8>> {
    if ranges.len() != 6 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() + 32);
    let mut cursor = 0usize;
    for (index, (start, end)) in ranges.iter().enumerate() {
        if *start < cursor || *end > bytes.len() || start >= end {
            return None;
        }
        out.extend_from_slice(&bytes[cursor..*start]);
        out.extend_from_slice(format_number(values[index]).as_bytes());
        cursor = *end;
    }
    out.extend_from_slice(&bytes[cursor..]);
    Some(out)
}

fn insert_matrix_bytes(bytes: &[u8], at: usize, values: [f64; 6]) -> Option<Vec<u8>> {
    if at > bytes.len() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() + 64);
    out.extend_from_slice(&bytes[..at]);
    out.extend_from_slice(
        format!(
            "{} {} {} {} {} {} cm\n",
            format_number(values[0]),
            format_number(values[1]),
            format_number(values[2]),
            format_number(values[3]),
            format_number(values[4]),
            format_number(values[5])
        )
        .as_bytes(),
    );
    out.extend_from_slice(&bytes[at..]);
    Some(out)
}

// ---------------------------------------------------------------------------
// Object editing
// ---------------------------------------------------------------------------

/// One edit requested for an object listed by `list_page_objects`.
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum ObjectAction {
    /// Translate by (dx, dy) page points.
    Move {
        #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
        dx: f64,
        #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
        dy: f64,
    },
    /// New page-space rectangle `[x0, y0, x1, y1]` (bottom-left origin).
    Resize {
        #[cfg_attr(feature = "bindings", specta(type = [specta_typescript::Number; 4]))]
        rect: [f64; 4],
    },
    Delete,
    /// Rotate around the object's center, in degrees.
    Rotate {
        #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
        degrees: f64,
    },
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEdit {
    pub page: u32,
    pub index: u32,
    /// Flattened: the front end sends `{ page, index, action: "move", dx, dy }`,
    /// the action's tag and fields beside the object's address.
    #[serde(flatten)]
    pub action: ObjectAction,
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EditReport {
    pub edited: u32,
    pub deleted: u32,
    pub warnings: Vec<String>,
}

/// What the caller asked for on an image placement. Matrix intents compose
/// across edits; a Delete intent is terminal (further edits are ignored).
enum ImageIntent {
    Matrix(ImagePlacement, Matrix),
    Delete(ImagePlacement),
}

/// One byte-level operation on a content stream, anchored to offsets in the
/// original decoded stream. Applied from the highest offset downwards.
enum StreamOp {
    Replace { ranges: Vec<(usize, usize)>, values: [f64; 6] },
    Insert { at: usize, values: [f64; 6] },
    Blank { start: usize, end: usize },
}

/// Applies `edits` to `doc` in place.
///
/// Targets are resolved against a snapshot of the original object lists, so
/// edits never shift under each other: deleting object 1 does not make a
/// later edit of object 3 hit the wrong annotation.
pub fn apply_object_edits(doc: &mut Document, edits: &[ObjectEdit]) -> PdfResult<EditReport> {
    let mut report = EditReport::default();
    if edits.is_empty() {
        return Ok(report);
    }
    let pages = page_map(doc);
    // Snapshot the target lists before mutating anything.
    let mut snapshots: HashMap<u32, Vec<PageObjectEntry>> = HashMap::new();
    for edit in edits {
        if let std::collections::hash_map::Entry::Vacant(e) = snapshots.entry(edit.page) {
            let page_id = pages.get(&edit.page).copied().ok_or(PdfError::RangeOutOfBounds)?;
            e.insert(page_object_entries(doc, page_id));
        }
    }
    // Validate all indexes and parameters before writing.
    for edit in edits {
        let entries = &snapshots[&edit.page];
        if entries.get(edit.index as usize).is_none() {
            return Err(PdfError::InvalidInput(format!("page {} has no object at index {}", edit.page, edit.index)));
        }
        validate_action(&edit.action)?;
    }

    let mut image_intents: HashMap<(u32, u32), ImageIntent> = HashMap::new();
    let mut deletions: Vec<(AnnotHandle, Vec<ObjectId>)> = Vec::new();

    for edit in edits {
        let entries = snapshots.get(&edit.page).cloned().unwrap_or_default();
        let entry = match entries.get(edit.index as usize) {
            Some(entry) => entry.clone(),
            None => continue,
        };
        let key = (edit.page, edit.index);
        match entry {
            PageObjectEntry::Annot { handle, dict } => match &edit.action {
                ObjectAction::Move { dx, dy } => {
                    // Read the *current* rect, not the snapshot: two moves in
                    // one request must compose.
                    let fresh = annot_dict_snapshot(doc, handle).unwrap_or_else(|| dict.clone());
                    let rect = rect_of(doc, &fresh).unwrap_or([0.0, 0.0, 0.0, 0.0]);
                    let moved = [rect[0] + dx, rect[1] + dy, rect[2] + dx, rect[3] + dy];
                    with_annot_dict(doc, handle, |target| target.set("Rect", rect_to_object(moved)))?;
                    report.edited += 1;
                }
                ObjectAction::Resize { rect } => {
                    let normalized = rect_normalize(*rect);
                    if normalized[2] - normalized[0] < 1.0 || normalized[3] - normalized[1] < 1.0 {
                        return Err(PdfError::InvalidInput("resize rectangle is degenerate".into()));
                    }
                    with_annot_dict(doc, handle, |target| target.set("Rect", rect_to_object(normalized)))?;
                    report.edited += 1;
                }
                ObjectAction::Rotate { degrees } => {
                    rotate_annotation(doc, handle, *degrees)?;
                    report.edited += 1;
                }
                ObjectAction::Delete => {
                    let ids = match handle {
                        AnnotHandle::Ref(id) => vec![id],
                        AnnotHandle::Inline { .. } => Vec::new(),
                    };
                    deletions.push((handle, ids));
                    report.deleted += 1;
                }
            },
            PageObjectEntry::Image { placement } => {
                if matches!(image_intents.get(&key), Some(ImageIntent::Delete(_))) {
                    // The draw is already marked for removal; later requests
                    // for the same object have nothing left to act on.
                    continue;
                }
                let mut desired = match image_intents.get(&key) {
                    Some(ImageIntent::Matrix(_, desired)) => *desired,
                    _ => placement.matrix,
                };
                match &edit.action {
                    ObjectAction::Move { dx, dy } => {
                        desired = Matrix::translate(*dx, *dy).mul(desired);
                        image_intents.insert(key, ImageIntent::Matrix(placement, desired));
                        report.edited += 1;
                    }
                    ObjectAction::Resize { rect } => {
                        let normalized = rect_normalize(*rect);
                        let width = normalized[2] - normalized[0];
                        let height = normalized[3] - normalized[1];
                        if width < 1.0 || height < 1.0 {
                            return Err(PdfError::InvalidInput("resize rectangle is degenerate".into()));
                        }
                        // Resize re-places the image axis-aligned into the new
                        // rectangle; any previous rotation in the placement is
                        // dropped, which is what "set this rectangle" means.
                        desired = Matrix::translate(normalized[0], normalized[1]).mul(Matrix::scale(width, height));
                        image_intents.insert(key, ImageIntent::Matrix(placement, desired));
                        report.edited += 1;
                    }
                    ObjectAction::Rotate { degrees } => {
                        let bbox = matrix_bbox(desired);
                        let cx = (bbox[0] + bbox[2]) / 2.0;
                        let cy = (bbox[1] + bbox[3]) / 2.0;
                        desired = Matrix::translate(cx, cy)
                            .mul(Matrix::rotate_deg(*degrees))
                            .mul(Matrix::translate(-cx, -cy))
                            .mul(desired);
                        image_intents.insert(key, ImageIntent::Matrix(placement, desired));
                        report.edited += 1;
                    }
                    ObjectAction::Delete => {
                        // A drawn image has no object to remove from a list;
                        // its `/Name Do` sequence is blanked out instead.
                        // Images left in the resources that are no longer
                        // drawn stay in the file (cleaning those up is the
                        // compressor's/sanitizer's job, not this editor's).
                        image_intents.insert(key, ImageIntent::Delete(placement));
                        report.deleted += 1;
                    }
                }
            }
        }
    }

    // Flush stream operations grouped per stream. All offsets anchor on the
    // original decoded stream; applying them from the highest offset down
    // keeps every earlier offset valid even when a patch changes byte length.
    let mut ops_by_stream: HashMap<ObjectId, Vec<(usize, StreamOp)>> = HashMap::new();
    for intent in image_intents.into_values() {
        match intent {
            ImageIntent::Matrix(placement, desired) => {
                let inverse = match placement.matrix.inverse() {
                    Some(inverse) => inverse,
                    None => {
                        report.warnings.push(format!("image '{}' has a degenerate placement matrix", placement.name));
                        continue;
                    }
                };
                match &placement.last_cm {
                    Some((last_cm, ranges)) if ranges.len() == 6 => {
                        // New value for the last `cm`: desired ∘ CTM⁻¹ ∘ M_last.
                        let new_matrix = desired.mul(inverse).mul(*last_cm);
                        ops_by_stream
                            .entry(placement.stream_id)
                            .or_default()
                            .push((ranges[0].0, StreamOp::Replace { ranges: ranges.clone(), values: new_matrix.0 }));
                    }
                    _ => {
                        // No single patchable `cm`: insert one before `Do`.
                        let new_matrix = desired.mul(inverse);
                        ops_by_stream.entry(placement.stream_id).or_default().push((
                            placement.do_range.0,
                            StreamOp::Insert { at: placement.do_range.0, values: new_matrix.0 },
                        ));
                    }
                }
            }
            ImageIntent::Delete(placement) => {
                ops_by_stream.entry(placement.stream_id).or_default().push((
                    placement.name_range.0,
                    StreamOp::Blank { start: placement.name_range.0, end: placement.do_range.1 },
                ));
            }
        }
    }
    for (stream_id, mut ops) in ops_by_stream {
        let mut buffer = match decoded_stream_bytes(doc, stream_id) {
            Some(bytes) => bytes,
            None => {
                report.warnings.push(format!("stream {} could not be decoded; image edit skipped", stream_id.0));
                continue;
            }
        };
        ops.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        for (_, op) in ops {
            match op {
                StreamOp::Replace { ranges, values } => match rewrite_matrix_bytes(&buffer, &ranges, values) {
                    Some(next) => buffer = next,
                    None => report.warnings.push("an image matrix could not be patched".into()),
                },
                StreamOp::Insert { at, values } => match insert_matrix_bytes(&buffer, at, values) {
                    Some(next) => buffer = next,
                    None => report.warnings.push("an image matrix could not be inserted".into()),
                },
                StreamOp::Blank { start, end } => {
                    if start < end && end <= buffer.len() {
                        for byte in buffer[start..end].iter_mut() {
                            *byte = b' ';
                        }
                    }
                }
            }
        }
        if let Err(error) = replace_stream_bytes(doc, stream_id, buffer) {
            report.warnings.push(format!("stream {} could not be updated: {error}", stream_id.0));
        }
    }

    // Deletions last: inline annotation positions were snapshot before any
    // mutation, so process them back to front within each page.
    deletions.sort_by(|a, b| {
        let key = |handle: &AnnotHandle| match handle {
            AnnotHandle::Inline { page_id, position } => (*page_id, *position, 0usize),
            AnnotHandle::Ref(id) => (*id, 0usize, 1usize),
        };
        let (page_a, pos_a, kind_a) = key(&a.0);
        let (page_b, pos_b, kind_b) = key(&b.0);
        (page_a, pos_a, kind_a).cmp(&(page_b, pos_b, kind_b))
    });
    deletions.reverse();
    let mut delete_ids: HashSet<ObjectId> = HashSet::new();
    for (handle, ids) in &deletions {
        for id in ids {
            delete_ids.insert(*id);
        }
        remove_annot_handle(doc, *handle)?;
    }
    if !delete_ids.is_empty() {
        remove_field_references(doc, &delete_ids);
        prune_empty_field_nodes(doc);
        for id in &delete_ids {
            doc.objects.remove(id);
        }
        drop_empty_acroform(doc);
    }

    Ok(report)
}

/// Removes the `/AcroForm` entry when no fields are left, matching what the
/// flatten module does after removing widgets.
fn drop_empty_acroform(doc: &mut Document) {
    let catalog_id = match doc.trailer.get(b"Root").and_then(|value| value.as_reference()) {
        Ok(id) => id,
        Err(_) => return,
    };
    let value = match doc.get_dictionary(catalog_id).ok().and_then(|catalog| catalog.get(b"AcroForm").ok().cloned()) {
        Some(value) => value,
        None => return,
    };
    let empty = match &value {
        Object::Reference(id) => doc
            .get_dictionary(*id)
            .ok()
            .map(|acro| resolve_array(doc, acro.get(b"Fields").ok()).map(|fields| fields.is_empty()).unwrap_or(true))
            .unwrap_or(true),
        Object::Dictionary(acro) => {
            resolve_array(doc, acro.get(b"Fields").ok()).map(|fields| fields.is_empty()).unwrap_or(true)
        }
        _ => return,
    };
    if !empty {
        return;
    }
    if let Object::Reference(id) = value {
        doc.objects.remove(&id);
    }
    if let Ok(catalog) = doc.get_dictionary_mut(catalog_id) {
        catalog.remove(b"AcroForm");
    }
}

fn validate_action(action: &ObjectAction) -> PdfResult<()> {
    match action {
        ObjectAction::Move { dx, dy } => {
            if !dx.is_finite() || !dy.is_finite() {
                return Err(PdfError::InvalidInput("move delta is not finite".into()));
            }
        }
        ObjectAction::Resize { rect } => {
            if rect.iter().any(|value| !value.is_finite()) {
                return Err(PdfError::InvalidInput("resize rectangle is not finite".into()));
            }
        }
        ObjectAction::Rotate { degrees } => {
            if !degrees.is_finite() {
                return Err(PdfError::InvalidInput("rotation is not finite".into()));
            }
        }
        ObjectAction::Delete => {}
    }
    Ok(())
}

/// Rotates an annotation: the appearance stream's `/Matrix` is rotated about
/// the `/BBox` center, and for quarter turns the `/Rect` is reshaped so the
/// rotated content is not clipped by the old box.
fn rotate_annotation(doc: &mut Document, handle: AnnotHandle, degrees: f64) -> PdfResult<()> {
    let normalized = ((degrees % 360.0) + 360.0) % 360.0;
    if normalized.abs() < 1e-9 {
        return Ok(());
    }
    // Read the live dictionary: previous edits in the same request may have
    // already changed the rect or appearance.
    let dict = annot_dict_snapshot(doc, handle).unwrap_or_default();
    if (normalized - 90.0).abs() < 1e-6 || (normalized - 270.0).abs() < 1e-6 {
        if let Some(rect) = rect_of(doc, &dict) {
            let r = rect_normalize(rect);
            let cx = (r[0] + r[2]) / 2.0;
            let cy = (r[1] + r[3]) / 2.0;
            let width = r[2] - r[0];
            let height = r[3] - r[1];
            let rotated = rect_to_object([cx - height / 2.0, cy - width / 2.0, cx + height / 2.0, cy + width / 2.0]);
            with_annot_dict(doc, handle, |target| target.set("Rect", rotated.clone()))?;
        }
    }
    // Rotate every appearance stream (all states) about its own BBox center.
    let ap = resolve_dict(doc, dict.get(b"AP").ok());
    let normal = ap.and_then(|ap| ap.get(b"N").ok().cloned());
    let stream_ids: Vec<ObjectId> = match normal {
        Some(Object::Reference(id)) => vec![id],
        Some(Object::Dictionary(states)) => states.iter().filter_map(|(_, value)| value.as_reference().ok()).collect(),
        _ => Vec::new(),
    };
    for stream_id in stream_ids {
        if let Ok(Object::Stream(stream)) = doc.get_object_mut(stream_id) {
            let bbox = stream
                .dict
                .get(b"BBox")
                .ok()
                .and_then(numbers_from_object)
                .filter(|values| values.len() >= 4)
                .map(|values| [values[0], values[1], values[2], values[3]])
                .unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let old = stream.dict.get(b"Matrix").ok().and_then(matrix_from_object).unwrap_or(Matrix::IDENTITY);
            let cx = (bbox[0] + bbox[2]) / 2.0;
            let cy = (bbox[1] + bbox[3]) / 2.0;
            let rotated =
                Matrix::translate(cx, cy).mul(Matrix::rotate_deg(normalized)).mul(Matrix::translate(-cx, -cy)).mul(old);
            stream.dict.set("Matrix", matrix_to_object(rotated));
        }
    }
    Ok(())
}

fn replace_stream_bytes(doc: &mut Document, stream_id: ObjectId, bytes: Vec<u8>) -> PdfResult<()> {
    let stream = doc.get_object_mut(stream_id).map_err(PdfError::from)?.as_stream_mut().map_err(PdfError::from)?;
    // The patched bytes are plain content: dropping the filters keeps them
    // readable. The writer re-compresses streams on save when asked to.
    stream.dict.remove(b"Filter");
    stream.dict.remove(b"DecodeParms");
    stream.content = bytes;
    Ok(())
}

/// Reads the live dictionary of an annotation entry (indirect or inline).
fn annot_dict_snapshot(doc: &Document, handle: AnnotHandle) -> Option<Dictionary> {
    match handle {
        AnnotHandle::Ref(id) => doc.get_dictionary(id).ok().cloned(),
        AnnotHandle::Inline { page_id, position } => {
            let (_, items) = annots_storage(doc, page_id)?;
            match items.get(position)? {
                Object::Dictionary(dict) => Some(dict.clone()),
                _ => None,
            }
        }
    }
}

/// Applies a closure to an annotation dictionary, indirect or inline.
fn with_annot_dict(doc: &mut Document, handle: AnnotHandle, f: impl FnOnce(&mut Dictionary)) -> PdfResult<()> {
    match handle {
        AnnotHandle::Ref(id) => with_object_dict(doc, id, f),
        AnnotHandle::Inline { page_id, position } => {
            let storage =
                annots_storage(doc, page_id).ok_or_else(|| PdfError::CorruptPdf("page has no /Annots".into()))?;
            let mut items = storage.1;
            let mut dict = match items.get(position) {
                Some(Object::Dictionary(dict)) => dict.clone(),
                _ => return Err(PdfError::InvalidInput("inline annotation is no longer present".into())),
            };
            f(&mut dict);
            if let Some(slot) = items.get_mut(position) {
                *slot = Object::Dictionary(dict);
            }
            write_annot_array(doc, page_id, storage.0, items)
        }
    }
}

fn write_annot_array(
    doc: &mut Document,
    page_id: ObjectId,
    storage: AnnotsStorage,
    items: Vec<Object>,
) -> PdfResult<()> {
    match storage {
        AnnotsStorage::Inline => {
            let page = doc.get_object_mut(page_id).map_err(PdfError::from)?.as_dict_mut().map_err(PdfError::from)?;
            page.set("Annots", Object::Array(items));
            Ok(())
        }
        AnnotsStorage::Array(id) => {
            *doc.get_object_mut(id).map_err(PdfError::from)?.as_array_mut().map_err(PdfError::from)? = items;
            Ok(())
        }
    }
}

/// Removes an annotation entry from its page's `/Annots` array.
fn remove_annot_handle(doc: &mut Document, handle: AnnotHandle) -> PdfResult<()> {
    match handle {
        AnnotHandle::Ref(id) => {
            let pages = page_map(doc);
            for (_, page_id) in pages {
                if let Some((storage, mut items)) = annots_storage(doc, page_id) {
                    let before = items.len();
                    items.retain(|entry| entry.as_reference().map(|entry_id| entry_id != id).unwrap_or(true));
                    if items.len() != before {
                        write_annot_array(doc, page_id, storage, items)?;
                    }
                }
            }
            Ok(())
        }
        AnnotHandle::Inline { page_id, position } => {
            if let Some((storage, mut items)) = annots_storage(doc, page_id) {
                if position < items.len() && matches!(items.get(position), Some(Object::Dictionary(_))) {
                    items.remove(position);
                    write_annot_array(doc, page_id, storage, items)?;
                }
            }
            Ok(())
        }
    }
}

/// Removes references to deleted widget ids from every `/Fields` and `/Kids`
/// array in the document (the same walk flattening uses).
fn remove_field_references(doc: &mut Document, remove: &HashSet<ObjectId>) {
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        for key in [b"Fields".as_slice(), b"Kids"] {
            if let Ok(Object::Array(items)) = dict.get_mut(key) {
                items.retain(|entry| match entry.as_reference() {
                    Ok(id) => !remove.contains(&id),
                    Err(_) => true,
                });
            }
        }
    }
}

/// Drops field nodes left with an empty `/Kids` array after a widget delete.
fn prune_empty_field_nodes(doc: &mut Document) {
    for _ in 0..4 {
        let mut empty: HashSet<ObjectId> = HashSet::new();
        for (id, object) in &doc.objects {
            let dict = match object {
                Object::Dictionary(dict) => dict,
                Object::Stream(stream) => &stream.dict,
                _ => continue,
            };
            if !dict.has(b"FT") {
                continue;
            }
            if let Some(kids) = resolve_array(doc, dict.get(b"Kids").ok()) {
                if kids.is_empty() {
                    empty.insert(*id);
                }
            }
        }
        if empty.is_empty() {
            return;
        }
        remove_field_references(doc, &empty);
    }
}

/// Byte-level entry point: parse `pdf`, apply `edits`, serialize.
///
/// For password protected inputs, load through `docutil::load_document` and
/// call `apply_object_edits` instead.
pub fn transform_objects(pdf: &[u8], edits: &[ObjectEdit]) -> PdfResult<Vec<u8>> {
    let mut doc = Document::load_mem(pdf).map_err(|error| PdfError::from_lopdf(error, None))?;
    apply_object_edits(&mut doc, edits)?;
    doc.prune_objects();
    doc.renumber_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(PdfError::from_io)?;
    Ok(out)
}
