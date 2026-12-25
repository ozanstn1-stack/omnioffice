//! Citations and bibliography formatting (APA, IEEE, MLA) for Writer documents.

use crate::model::{Block, CitationEntry, ParaProps, Run};

/// Extracts the primary author's surname for in-text APA/MLA citations.
fn primary_surname(authors: &str) -> String {
    let first = authors.split([';', '&']).next().unwrap_or(authors).split(" and ").next().unwrap_or(authors).trim();
    if let Some((last, _)) = first.split_once(',') {
        let trimmed = last.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    first.split_whitespace().last().unwrap_or(first).trim().to_string()
}

/// Formats an in-text citation marker according to `apa`, `ieee`, or `mla`.
pub fn format_in_text(entry: &CitationEntry, index_1based: usize, style: &str) -> String {
    let style_lc = style.trim().to_ascii_lowercase();
    let surname = primary_surname(&entry.authors);
    let has_multiple = entry.authors.contains(';') || entry.authors.contains('&') || entry.authors.contains(" and ");
    let author_label = if surname.is_empty() {
        entry.key.trim().to_string()
    } else if has_multiple && style_lc == "apa" {
        format!("{surname} et al.")
    } else {
        surname
    };
    let year = entry.year.trim();
    match style_lc.as_str() {
        "ieee" => format!("[{index_1based}]"),
        "mla" => format!("({author_label})"),
        _ => {
            if year.is_empty() {
                format!("({author_label})")
            } else {
                format!("({author_label}, {year})")
            }
        }
    }
}

/// Formats one bibliography line according to `apa`, `ieee`, or `mla`.
pub fn format_bibliography_entry(entry: &CitationEntry, index_1based: usize, style: &str) -> String {
    let authors = entry.authors.trim();
    let title = entry.title.trim();
    let year = entry.year.trim();
    let venue = entry.venue.trim();
    let url = entry.url.trim();
    let mut parts: Vec<String> = Vec::new();
    match style.trim().to_ascii_lowercase().as_str() {
        "ieee" => {
            let mut head = format!("[{index_1based}]");
            if !authors.is_empty() {
                head.push(' ');
                head.push_str(authors);
                head.push(',');
            }
            if !title.is_empty() {
                head.push_str(&format!(" \"{title},\""));
            }
            if !venue.is_empty() {
                head.push_str(&format!(" {venue},"));
            }
            if !year.is_empty() {
                head.push_str(&format!(" {year}."));
            }
            if !url.is_empty() {
                head.push_str(&format!(" {url}"));
            }
            return head;
        }
        "mla" => {
            if !authors.is_empty() {
                parts.push(format!("{authors}."));
            }
            if !title.is_empty() {
                parts.push(format!("\"{title}.\""));
            }
            if !venue.is_empty() {
                parts.push(format!("{venue},"));
            }
            if !year.is_empty() {
                parts.push(format!("{year}."));
            }
            if !url.is_empty() {
                parts.push(url.to_string());
            }
        }
        _ => {
            if !authors.is_empty() {
                parts.push(format!("{authors}."));
            }
            if !year.is_empty() {
                parts.push(format!("({year})."));
            }
            if !title.is_empty() {
                parts.push(format!("{title}."));
            }
            if !venue.is_empty() {
                parts.push(format!("{venue}."));
            }
            if !url.is_empty() {
                parts.push(url.to_string());
            }
        }
    }
    parts.join(" ")
}

/// Builds a heading block followed by formatted bibliography paragraphs.
pub fn bibliography_blocks(entries: &[CitationEntry], style: &str, heading: &str) -> Vec<Block> {
    if entries.is_empty() {
        return Vec::new();
    }
    let mut blocks = Vec::with_capacity(entries.len() + 1);
    let label = if heading.trim().is_empty() { "References" } else { heading.trim() };
    blocks.push(Block::heading(label, 1));
    for (idx, entry) in entries.iter().enumerate() {
        let line = format_bibliography_entry(entry, idx + 1, style);
        let props = ParaProps { indent_left_pt: 24.0, first_line_pt: -24.0, space_after_pt: 4.0, ..Default::default() };
        blocks.push(Block::Paragraph { props, runs: vec![Run { text: line, ..Default::default() }] });
    }
    blocks
}
