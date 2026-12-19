//! Native ODF text field and bookmark XML serialization and import helpers.

use super::escape;
use super::text_write::{run_style_xml, AutoStyles};
use crate::model::{Bookmark, FieldRef, Run};
use crate::xml::{escape_text, XmlNode, XmlWriter};

pub(super) fn field_xml(field: &FieldRef, display: &str) -> String {
    let text = if display.is_empty() { &field.cached } else { display };
    let escaped = escape_text(text);
    match field.kind.as_str() {
        "page" => format!("<text:page-number text:select-page=\"current\">{escaped}</text:page-number>"),
        "pages" => format!("<text:page-count>{escaped}</text:page-count>"),
        "date" => format!("<text:date text:fixed=\"true\">{escaped}</text:date>"),
        "time" => format!("<text:time text:fixed=\"true\">{escaped}</text:time>"),
        "title" => format!("<text:title>{escaped}</text:title>"),
        "author" => format!("<text:initial-creator>{escaped}</text:initial-creator>"),
        "refPage" => format!(
            "<text:bookmark-ref text:reference-format=\"page\" text:ref-name=\"{}\">{escaped}</text:bookmark-ref>",
            escape(&field.target)
        ),
        "footnote" => format!(
            "<text:note-ref text:note-class=\"footnote\" text:reference-format=\"text\" text:ref-name=\"{}\">{escaped}</text:note-ref>",
            escape(&field.target)
        ),
        "ref" | "bookmark" | "figure" | "table" => format!(
            "<text:bookmark-ref text:reference-format=\"text\" text:ref-name=\"{}\">{escaped}</text:bookmark-ref>",
            escape(&field.target)
        ),
        _ => escaped,
    }
}

pub(super) fn read_field_node(node: &XmlNode) -> Option<FieldRef> {
    let cached = node.deep_text();
    let (kind, target) = match node.local_name() {
        "page-number" => ("page", String::new()),
        "page-count" => ("pages", String::new()),
        "date" => ("date", String::new()),
        "time" => ("time", String::new()),
        "title" => ("title", String::new()),
        "initial-creator" | "creator" => ("author", String::new()),
        "bookmark-ref" => {
            let kind = if node.attr_any_ns("reference-format") == Some("page") { "refPage" } else { "ref" };
            (kind, node.attr_any_ns("ref-name").unwrap_or_default().to_string())
        }
        "note-ref" => ("footnote", node.attr_any_ns("ref-name").unwrap_or_default().to_string()),
        _ => return None,
    };
    Some(FieldRef { kind: kind.into(), target, cached })
}

pub(super) fn bookmark_name(node: &XmlNode) -> Option<&str> {
    node.attr_any_ns("name").filter(|name| !name.is_empty())
}

pub(super) fn bookmark_xml(name: &str) -> String {
    format!("<text:bookmark text:name=\"{}\"/>", escape(name))
}

pub(super) fn record_bookmark_into(pending: &mut Vec<(String, u32)>, node: &XmlNode, runs: &[Run]) {
    if let Some(name) = bookmark_name(node) {
        let offset = runs.iter().map(|run| run.text.chars().count() as u32).sum();
        pending.push((name.to_string(), offset));
    }
}

pub(super) fn flush_bookmarks_from(pending: &mut Vec<(String, u32)>, out: &mut Vec<Bookmark>, block: u32) {
    for (name, offset) in pending.drain(..) {
        let id = format!("bm-{}", out.len() + 1);
        out.push(Bookmark { id, name, block, offset });
    }
}

/// Splits `text` (whose first character sits at `base_offset` within the
/// paragraph) at interior bookmark offsets, returning `(slice, bookmarks_after)`
/// segments aligned to UTF-8 character boundaries.
pub(super) fn split_text_for_bookmarks<'a>(
    text: &'a str,
    base_offset: u32,
    bookmarks: &[&'a Bookmark],
) -> Vec<(&'a str, Vec<&'a str>)> {
    let char_offsets: Vec<usize> = text.char_indices().map(|(byte, _)| byte).chain(Some(text.len())).collect();
    let char_len = char_offsets.len().saturating_sub(1) as u32;
    let end_offset = base_offset.saturating_add(char_len);

    let mut split_points: Vec<u32> = Vec::new();
    for bm in bookmarks {
        let off = bm.offset;
        if off >= base_offset && off <= end_offset && !split_points.contains(&off) {
            split_points.push(off);
        }
    }
    split_points.sort_unstable();

    let mut out = Vec::new();
    let mut prev_rel = 0usize;
    let mut point_idx = 0usize;
    if split_points.first().copied() == Some(base_offset) {
        let at_start: Vec<&str> =
            bookmarks.iter().filter(|b| b.offset == base_offset).map(|b| b.name.as_str()).collect();
        out.push(("", at_start));
        point_idx = 1;
    }
    while point_idx < split_points.len() {
        let abs = split_points[point_idx];
        let rel = (abs - base_offset) as usize;
        let names: Vec<&str> = bookmarks.iter().filter(|b| b.offset == abs).map(|b| b.name.as_str()).collect();
        out.push((&text[char_offsets[prev_rel]..char_offsets[rel]], names));
        prev_rel = rel;
        point_idx += 1;
    }
    if prev_rel < char_offsets.len() - 1 || out.is_empty() {
        out.push((&text[char_offsets[prev_rel]..], Vec::new()));
    }
    out
}

fn is_styled_run(run: &Run) -> bool {
    run.link.is_some()
        || run.bold
        || run.italic
        || run.underline
        || run.strike
        || run.color.is_some()
        || run.highlight.is_some()
        || run.font.is_some()
        || run.size_pt.is_some()
        || run.superscript
        || run.subscript
}

pub(super) fn write_run_content(
    writer: &mut XmlWriter,
    run: &Run,
    styles: &mut AutoStyles,
    sorted: &[&Bookmark],
    bm_idx: &mut usize,
    cursor: &mut u32,
) {
    let styled = is_styled_run(run);
    let text = run.text.replace('\n', " ");
    let safe_link = run.link.as_deref().and_then(crate::model::safe_link_target);
    let open_a = safe_link
        .as_deref()
        .map(|url| format!("<text:a xlink:type=\"simple\" xlink:href=\"{}\">", escape(url)))
        .unwrap_or_default();
    let close_a = if safe_link.is_some() { "</text:a>" } else { "" };
    if let Some(field) = &run.field {
        let xml = field_xml(field, &text);
        if styled {
            let name = styles.text(run_style_xml(run));
            writer.raw(&format!("{open_a}<text:span text:style-name=\"{name}\">{xml}</text:span>{close_a}"));
        } else {
            writer.raw(&format!("{open_a}{xml}{close_a}"));
        }
        let adv = if text.is_empty() { field.cached.chars().count() } else { text.chars().count() } as u32;
        *cursor = cursor.saturating_add(adv);
    } else if !text.is_empty() {
        let text_chars = text.chars().count() as u32;
        let run_end = cursor.saturating_add(text_chars);
        let mut interior_end = *bm_idx;
        while interior_end < sorted.len() && sorted[interior_end].offset < run_end {
            interior_end += 1;
        }
        let style_name = styled.then(|| styles.text(run_style_xml(run)));
        for (chunk, names) in split_text_for_bookmarks(&text, *cursor, &sorted[*bm_idx..interior_end]) {
            if !chunk.is_empty() {
                let content = escape_text(chunk);
                if let Some(name) = &style_name {
                    writer
                        .raw(&format!("{open_a}<text:span text:style-name=\"{name}\">{content}</text:span>{close_a}"));
                } else {
                    writer.raw(&format!("{open_a}{content}{close_a}"));
                }
            }
            for name in names {
                writer.raw(&bookmark_xml(name));
            }
        }
        *bm_idx = interior_end;
        *cursor = run_end;
    }
}
