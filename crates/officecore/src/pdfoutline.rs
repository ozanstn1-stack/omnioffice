//! PDF outline (/Outlines) tree and link-annotation (/URI and internal /Dest) helpers.

use crate::pdfcanvas::{BuiltPage, LinkAnnot};
use lopdf::{dictionary, Document, Object, ObjectId};

/// One entry in the PDF document outline (bookmarks pane).
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page_index: usize,
    pub y_pt: f64,
    pub depth: u8,
}

/// Destination of a PDF clickable link annotation.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    Uri(String),
    Internal { page_index: usize, y_pt: f64 },
}

struct OutlineNode {
    id: ObjectId,
    title: String,
    page_id: ObjectId,
    dest_y: f64,
    parent: ObjectId,
    prev: Option<ObjectId>,
    next: Option<ObjectId>,
    first: Option<ObjectId>,
    last: Option<ObjectId>,
    last_child_idx: Option<usize>,
    descendants: i64,
}

/// Builds a PDF 1.7 `/Outlines` object hierarchy and returns the root outline dictionary ID.
pub fn write_outlines(
    doc: &mut Document,
    page_ids: &[ObjectId],
    pages: &[BuiltPage],
    items: &[OutlineItem],
) -> Option<ObjectId> {
    let valid: Vec<(&str, usize, f64, u8)> = items
        .iter()
        .filter_map(|item| {
            let trimmed = item.title.trim();
            (!trimmed.is_empty() && item.page_index < page_ids.len()).then_some((
                trimmed,
                item.page_index,
                item.y_pt,
                item.depth,
            ))
        })
        .collect();
    if valid.is_empty() {
        return None;
    }

    let outlines_id = doc.new_object_id();
    let mut nodes: Vec<OutlineNode> = Vec::with_capacity(valid.len());
    let mut stack: Vec<(u8, usize)> = Vec::new();
    let mut root_first: Option<ObjectId> = None;
    let mut root_last: Option<(usize, ObjectId)> = None;

    for (title, page_index, y_pt, requested_depth) in valid {
        while stack.last().is_some_and(|(depth, _)| *depth >= requested_depth) {
            stack.pop();
        }
        let depth = stack.last().map_or(0, |(depth, _)| depth.saturating_add(1));
        let parent_idx = stack.last().map(|(_, idx)| *idx);
        let parent_id = parent_idx.map_or(outlines_id, |idx| nodes[idx].id);
        let node_id = doc.new_object_id();
        let node_idx = nodes.len();

        let prev_idx = match parent_idx {
            Some(p_idx) => {
                if nodes[p_idx].first.is_none() {
                    nodes[p_idx].first = Some(node_id);
                }
                let prev = nodes[p_idx].last_child_idx;
                nodes[p_idx].last = Some(node_id);
                nodes[p_idx].last_child_idx = Some(node_idx);
                prev
            }
            None => {
                if root_first.is_none() {
                    root_first = Some(node_id);
                }
                let prev = root_last.map(|(idx, _)| idx);
                root_last = Some((node_idx, node_id));
                prev
            }
        };

        let prev_id = prev_idx.map(|idx| nodes[idx].id);
        if let Some(p_idx) = prev_idx {
            nodes[p_idx].next = Some(node_id);
        }

        let page_h = pages.get(page_index).map_or(842.0, |page| page.height);
        let dest_y = (page_h - y_pt).clamp(0.0, page_h);

        nodes.push(OutlineNode {
            id: node_id,
            title: title.to_string(),
            page_id: page_ids[page_index],
            dest_y,
            parent: parent_id,
            prev: prev_id,
            next: None,
            first: None,
            last: None,
            last_child_idx: None,
            descendants: 0,
        });

        for &(_, ancestor_idx) in &stack {
            nodes[ancestor_idx].descendants += 1;
        }
        stack.push((depth, node_idx));
    }

    let total_count = nodes.len() as i64;
    for node in nodes {
        let mut dict = dictionary! {
            "Title" => crate::pdfstruct::pdf_text_object(&node.title),
            "Parent" => Object::Reference(node.parent),
            "Dest" => vec![
                Object::Reference(node.page_id),
                Object::Name(b"XYZ".to_vec()),
                0.into(),
                node.dest_y.into(),
                Object::Null,
            ],
        };
        if let Some(prev) = node.prev {
            dict.set("Prev", Object::Reference(prev));
        }
        if let Some(next) = node.next {
            dict.set("Next", Object::Reference(next));
        }
        if let (Some(first), Some(last)) = (node.first, node.last) {
            dict.set("First", Object::Reference(first));
            dict.set("Last", Object::Reference(last));
            dict.set("Count", node.descendants);
        }
        doc.objects.insert(node.id, Object::Dictionary(dict));
    }

    let mut root_dict = dictionary! {
        "Type" => "Outlines",
        "Count" => total_count,
    };
    if let (Some(first), Some((_, last))) = (root_first, root_last) {
        root_dict.set("First", Object::Reference(first));
        root_dict.set("Last", Object::Reference(last));
    }
    doc.objects.insert(outlines_id, Object::Dictionary(root_dict));
    Some(outlines_id)
}

/// Converts a [`LinkAnnot`] into a PDF `/Link` annotation object.
pub fn link_annot_dict(
    link: &LinkAnnot,
    page_height: f64,
    page_ids: &[ObjectId],
    pages: &[BuiltPage],
) -> Option<Object> {
    let rect = vec![
        link.x.into(),
        (page_height - link.y - link.h).into(),
        (link.x + link.w).into(),
        (page_height - link.y).into(),
    ];
    let mut dict = dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => rect,
        "Border" => vec![0.into(), 0.into(), 0.into()],
    };
    match &link.target {
        LinkTarget::Uri(url) => {
            dict.set(
                "A",
                dictionary! {
                    "Type" => "Action",
                    "S" => "URI",
                    "URI" => Object::string_literal(url.clone()),
                },
            );
        }
        LinkTarget::Internal { page_index, y_pt } => {
            let page_id = *page_ids.get(*page_index)?;
            let target_h = pages.get(*page_index).map_or(842.0, |page| page.height);
            let dest_y = (target_h - *y_pt).clamp(0.0, target_h);
            dict.set(
                "Dest",
                vec![Object::Reference(page_id), Object::Name(b"XYZ".to_vec()), 0.into(), dest_y.into(), Object::Null],
            );
        }
    }
    Some(Object::Dictionary(dict))
}

/// Extracts plain collapsed text from a slide text frame for PDF outline titles.
pub(crate) fn frame_plain_text(frame: &crate::model::TextFrame) -> String {
    let mut parts: Vec<String> = Vec::new();
    for para in &frame.paragraphs {
        let text = if para.runs.is_empty() {
            para.text.clone()
        } else {
            para.runs.iter().map(|run| run.text.as_str()).collect::<String>()
        };
        let normalized: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !normalized.is_empty() {
            parts.push(normalized);
        }
    }
    parts.join(" ")
}

/// Picks the display outline title for an exported Impress slide.
pub(crate) fn slide_outline_title(objects: &[&crate::model::SlideObject], visible_index: usize) -> String {
    let mut first_text: Option<String> = None;
    for object in objects {
        if matches!(object.placeholder.as_deref(), Some("footer" | "date" | "slideNumber")) {
            continue;
        }
        if let Some(frame) = &object.text {
            let text = frame_plain_text(frame);
            if text.is_empty() {
                continue;
            }
            if matches!(object.placeholder.as_deref(), Some("title" | "ctrTitle")) {
                return text.chars().take(120).collect();
            }
            if first_text.is_none() {
                first_text = Some(text);
            }
        }
    }
    first_text.map(|t| t.chars().take(120).collect()).unwrap_or_else(|| format!("Slide {}", visible_index + 1))
}

/// Serializes a page's `LinkAnnot` items into `/Annots` on `page_dict` when non-empty.
pub(crate) fn attach_page_links(
    page_dict: &mut lopdf::Dictionary,
    page: &BuiltPage,
    page_ids: &[ObjectId],
    pages: &[BuiltPage],
) {
    if page.links.is_empty() {
        return;
    }
    let annots: Vec<Object> =
        page.links.iter().filter_map(|l| link_annot_dict(l, page.height, page_ids, pages)).collect();
    if !annots.is_empty() {
        page_dict.set("Annots", Object::Array(annots));
    }
}
