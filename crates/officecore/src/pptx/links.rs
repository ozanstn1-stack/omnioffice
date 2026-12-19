//! Hyperlink helpers for PPTX slide relationships (`<a:hlinkClick>`).

use super::writer::REL_SLIDE;
use crate::model::safe_link_target;
use crate::xml::{escape_attr, XmlNode};
use std::collections::HashMap;

pub(super) struct RelSet {
    next: usize,
    entries: Vec<(String, String, String, bool)>,
}

impl RelSet {
    pub(super) fn new() -> Self {
        Self { next: 1, entries: Vec::new() }
    }

    pub(super) fn add(&mut self, kind: &str, target: &str) -> String {
        let id = format!("rId{}", self.next);
        self.next += 1;
        self.entries.push((id.clone(), kind.to_string(), target.to_string(), false));
        id
    }

    pub(super) fn add_external(&mut self, kind: &str, target: &str) -> String {
        let id = format!("rId{}", self.next);
        self.next += 1;
        self.entries.push((id.clone(), kind.to_string(), target.to_string(), true));
        id
    }

    pub(super) fn xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (id, kind, target, external) in &self.entries {
            let mode = if *external { " TargetMode=\"External\"" } else { "" };
            out.push_str(&format!(
                "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
                escape_attr(target)
            ));
        }
        out.push_str("</Relationships>");
        out
    }
}

pub(super) const REL_HYPERLINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";

/// Parses internal slide jump anchors like `#slide-2` into a 1-based slide index.
pub(super) fn parse_slide_jump(target: &str) -> Option<usize> {
    let rest = target.trim().strip_prefix("#slide-")?;
    let n = rest.parse::<usize>().ok()?;
    (n >= 1).then_some(n)
}

fn slide_num_from_target(target: &str) -> Option<usize> {
    let file = target.rsplit('/').next().unwrap_or(target);
    let stem = file.strip_prefix("slide")?.strip_suffix(".xml")?;
    let n = stem.parse::<usize>().ok()?;
    (n >= 1).then_some(n)
}

/// Resolves an `<a:hlinkClick>` element into a safe URL or `#slide-N` anchor.
pub(super) fn resolve_read_link(hlink: &XmlNode, rels: &HashMap<String, String>) -> Option<String> {
    let rid = hlink.attr_any_ns("id")?;
    let target = rels.get(rid)?;
    let action = hlink.attr("action").unwrap_or_default();
    if action == "ppaction://hlinksldjump" {
        if let Some(n) = slide_num_from_target(target) {
            return Some(format!("#slide-{n}"));
        }
    }
    if let Some(n) = slide_num_from_target(target) {
        if !target.contains("://") {
            return Some(format!("#slide-{n}"));
        }
    }
    safe_link_target(target)
}

/// Registers a slide or external hyperlink relationship and returns `<a:hlinkClick .../>`.
pub(super) fn write_run_hlink(link: Option<&str>, rels: &mut RelSet) -> String {
    let Some(safe) = link.and_then(safe_link_target) else {
        return String::new();
    };
    if let Some(n) = parse_slide_jump(&safe) {
        let rid = rels.add(REL_SLIDE, &format!("../slides/slide{n}.xml"));
        format!("<a:hlinkClick r:id=\"{}\" action=\"ppaction://hlinksldjump\"/>", escape_attr(&rid))
    } else {
        let rid = rels.add_external(REL_HYPERLINK, &safe);
        format!("<a:hlinkClick r:id=\"{}\"/>", escape_attr(&rid))
    }
}
