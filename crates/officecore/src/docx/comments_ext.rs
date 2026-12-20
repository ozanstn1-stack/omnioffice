//! Native OOXML threaded comments (`word/commentsExtended.xml`, Word 2012+).
//!
//! Emits deterministic `w14:paraId` identifiers on every comment paragraph in
//! `word/comments.xml`, writes replies as separate `<w:comment>` entries linked
//! via `<w15:commentEx w15:paraId="..." w15:paraIdParent="..." w15:done="0|1"/>`,
//! and reads them back while preserving legacy `Re: Author: text` fallback.

use crate::model::{Comment, CommentReply, TextDocument};
use crate::xml::{escape_attr, escape_text, parse_xml, XmlWriter};
use crate::zip::ZipReader;
use std::collections::HashMap;

const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

fn initials(author: &str) -> String {
    author.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect::<String>().to_uppercase()
}

/// Builds `(comments_xml, comments_extended_xml)` when comments exist.
pub(super) fn write_comments_threaded(
    comment_ids: &HashMap<String, u32>,
    document: &TextDocument,
) -> Option<(String, String)> {
    if comment_ids.is_empty() || document.comments.is_empty() {
        return None;
    }
    let mut cw = XmlWriter::new();
    cw.declaration();
    cw.raw(&format!(
        "<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"{W14_NS}\">"
    ));

    let mut ew = XmlWriter::new();
    ew.declaration();
    ew.raw(&format!("<w15:commentsEx xmlns:w15=\"{W15_NS}\">"));

    let mut next_para_id: u32 = 0x1000_0001;
    let mut next_reply_id: u32 = comment_ids.values().copied().max().unwrap_or(0) + 1;

    for comment in &document.comments {
        let Some(&number) = comment_ids.get(&comment.id) else { continue };
        let parent_para = format!("{next_para_id:08X}");
        next_para_id += 1;
        let date = if comment.created.is_empty() { "1970-01-01T00:00:00Z" } else { comment.created.as_str() };
        cw.raw(&format!(
            "<w:comment w:id=\"{number}\" w:author=\"{}\" w:date=\"{}\" w:initials=\"{}\">",
            escape_attr(&comment.author),
            escape_attr(date),
            escape_attr(&initials(&comment.author))
        ));
        cw.raw(&format!(
            "<w:p w14:paraId=\"{parent_para}\"><w:pPr><w:pStyle w:val=\"CommentText\"/></w:pPr><w:r><w:annotationRef/></w:r><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:comment>",
            escape_text(&comment.text)
        ));
        let done = if comment.resolved { "1" } else { "0" };
        ew.raw(&format!("<w15:commentEx w15:paraId=\"{parent_para}\" w15:done=\"{done}\"/>"));

        for reply in &comment.replies {
            let reply_id = next_reply_id;
            next_reply_id += 1;
            let reply_para = format!("{next_para_id:08X}");
            next_para_id += 1;
            let rdate = if reply.created.is_empty() { date } else { reply.created.as_str() };
            cw.raw(&format!(
                "<w:comment w:id=\"{reply_id}\" w:author=\"{}\" w:date=\"{}\" w:initials=\"{}\">",
                escape_attr(&reply.author),
                escape_attr(rdate),
                escape_attr(&initials(&reply.author))
            ));
            cw.raw(&format!(
                "<w:p w14:paraId=\"{reply_para}\"><w:pPr><w:pStyle w:val=\"CommentText\"/></w:pPr><w:r><w:annotationRef/></w:r><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:comment>",
                escape_text(&reply.text)
            ));
            ew.raw(&format!(
                "<w15:commentEx w15:paraId=\"{reply_para}\" w15:paraIdParent=\"{parent_para}\" w15:done=\"{done}\"/>"
            ));
        }
    }

    cw.raw("</w:comments>");
    ew.raw("</w15:commentsEx>");
    Some((cw.finish(), ew.finish()))
}

/// Reads `word/comments.xml` plus optional `word/commentsExtended.xml` to
/// restore threaded replies and `resolved` (`w15:done="1"`).
pub(super) fn read_comments_threaded(reader: &ZipReader) -> Vec<Comment> {
    let Ok(text) = reader.read_text("word/comments.xml") else {
        return Vec::new();
    };
    let Ok(root) = parse_xml(&text) else {
        return Vec::new();
    };

    // Map paraId -> (Option<paraIdParent>, done)
    let mut ext_map: HashMap<String, (Option<String>, bool)> = HashMap::new();
    if let Ok(ext_xml) = reader.read_text("word/commentsExtended.xml") {
        if let Ok(ext_root) = parse_xml(&ext_xml) {
            for node in ext_root.children_named("commentEx") {
                if let Some(pid) = node.attr_any_ns("paraId") {
                    let parent = node.attr_any_ns("paraIdParent").map(str::to_string).filter(|s| !s.is_empty());
                    let done = node.attr_any_ns("done").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                    ext_map.insert(pid.to_ascii_uppercase(), (parent, done));
                }
            }
        }
    }

    struct RawComment {
        comment: Comment,
        para_id: Option<String>,
    }

    let mut raw: Vec<RawComment> = Vec::new();
    for node in root.children_named("comment") {
        let Some(id) = node.attr_any_ns("id") else { continue };
        let author = node.attr_any_ns("author").unwrap_or("Unknown").to_string();
        let created = node.attr_any_ns("date").unwrap_or_default().to_string();
        let mut para_id = None;
        let mut comment = Comment {
            id: id.to_string(),
            author,
            text: String::new(),
            created: created.clone(),
            resolved: false,
            modified: created,
            replies: Vec::new(),
        };
        for paragraph in node.children_named("p") {
            if para_id.is_none() {
                para_id = paragraph.attr_any_ns("paraId").map(|s| s.to_ascii_uppercase());
            }
            let cleaned = paragraph.deep_text().trim().to_string();
            if cleaned.is_empty() {
                continue;
            }
            // Legacy flat `Re: Author: text` fallback for older files.
            if let Some(rest) = cleaned.strip_prefix("Re: ") {
                if let Some((ra, rt)) = rest.split_once(": ") {
                    comment.replies.push(CommentReply { author: ra.into(), text: rt.into(), created: String::new() });
                    continue;
                }
            }
            if !comment.text.is_empty() {
                comment.text.push('\n');
            }
            comment.text.push_str(&cleaned);
        }
        if let Some(ref pid) = para_id {
            if let Some((_, done)) = ext_map.get(pid) {
                comment.resolved = *done;
            }
        }
        raw.push(RawComment { comment, para_id });
    }

    // Group threaded replies under their parent by paraIdParent.
    let mut parent_index_by_pid: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Comment> = Vec::new();
    let mut pending_replies: Vec<(String, CommentReply)> = Vec::new();

    for item in raw {
        let parent_pid = item.para_id.as_ref().and_then(|pid| ext_map.get(pid)).and_then(|(p, _)| p.clone());
        if let Some(parent) = parent_pid {
            pending_replies.push((
                parent,
                CommentReply { author: item.comment.author, text: item.comment.text, created: item.comment.created },
            ));
        } else {
            let idx = out.len();
            if let Some(pid) = item.para_id {
                parent_index_by_pid.insert(pid, idx);
            }
            out.push(item.comment);
        }
    }
    for (parent_pid, reply) in pending_replies {
        if let Some(&idx) = parent_index_by_pid.get(&parent_pid) {
            out[idx].replies.push(reply);
        }
    }
    out
}
