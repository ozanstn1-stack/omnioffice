//! Keeping `/PageLabels` in step with the pages a plan keeps.
//!
//! `/PageLabels` maps a page *index* to the label a reader shows (ISO 32000-1 12.4.2,
//! Table 159). The indexes are positions, so removing a page silently moves every
//! label after it: a document numbered i, ii, 1, 2, 3 shows i, 1, 2, 3 only if the
//! range that started at index 2 starts at index 1 now.

use lopdf::{Dictionary, Document, Object};

use crate::docutil::PagePlanItem;

/// Rebuilds `/PageLabels` so the surviving pages keep the labels they had.
pub fn remap_page_labels(doc: &mut Document, plan: &[PagePlanItem]) -> bool {
    let Some(labels) = doc.catalog().ok().and_then(|catalog| catalog.get(b"PageLabels").ok().cloned()) else {
        return false;
    };
    let ranges = match &labels {
        Object::Dictionary(dict) => dict.clone(),
        Object::Reference(id) => match doc.get_dictionary(*id) {
            Ok(dict) => dict.clone(),
            Err(_) => return false,
        },
        _ => return false,
    };
    let Some(nums) = ranges.get(b"Nums").and_then(Object::as_array).ok().cloned() else { return false };
    // (start index, label dictionary), oldest first.
    let mut entries: Vec<(usize, Dictionary)> = Vec::new();
    for pair in nums.chunks(2) {
        let [start, dict] = pair else { continue };
        let Ok(start) = start.as_i64() else { continue };
        let Ok(dict) = dict.as_dict() else { continue };
        entries.push((start.max(0) as usize, dict.clone()));
    }
    if entries.is_empty() {
        return false;
    }

    // Which old index each kept page had, and how many pages before it are gone.
    let mut kept: Vec<(usize, usize)> = Vec::new(); // (new index, old index)
    let mut removed_before = 0usize;
    for (new_index, item) in plan.iter().enumerate() {
        if item.blank {
            continue;
        }
        let old_index = item.source_page.saturating_sub(1) as usize;
        kept.push((new_index, old_index));
        let _ = &mut removed_before;
    }
    let mut rebuilt: Vec<Object> = Vec::new();
    let mut last: Option<(usize, Dictionary)> = None;
    for (new_index, old_index) in &kept {
        let Some((start, dict)) = entries.iter().rev().find(|(start, _)| start <= old_index).cloned() else {
            continue;
        };
        // The label value that page had: the style's start plus its offset in the range.
        let offset = old_index - start;
        let mut dict = dict;
        match dict.get(b"S").and_then(Object::as_name).unwrap_or(b"") {
            b"D" | b"r" | b"R" | b"a" | b"A" | b"" => {
                let base = dict.get(b"St").and_then(Object::as_i64).unwrap_or(1);
                dict.set("St", Object::Integer(base + offset as i64));
            }
            _ => {}
        }
        let continues = match &last {
            // The same range continues: no new entry, and no `/St` needed.
            Some((previous_start, previous_dict)) => {
                previous_dict.get(b"S").ok() == dict.get(b"S").ok() && *previous_start + 1 == *new_index
            }
            None => false,
        };
        if !continues || last.is_none() {
            rebuilt.push(Object::Integer(*new_index as i64));
            rebuilt.push(Object::Dictionary(dict.clone()));
            last = Some((*new_index, dict));
        } else {
            last = Some((*new_index, dict));
        }
    }
    if rebuilt.is_empty() {
        return false;
    }
    // The first entry never needs a start marker; some producers still write it.
    match &labels {
        Object::Dictionary(dict) => {
            if let Ok(catalog) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
                if let Ok(catalog) = doc.get_object_mut(catalog).and_then(Object::as_dict_mut) {
                    let mut new = dict.clone();
                    new.set("Nums", Object::Array(rebuilt));
                    catalog.set("PageLabels", Object::Dictionary(new));
                    return true;
                }
            }
        }
        Object::Reference(id) => {
            let id = *id;
            if let Ok(entry) = doc.get_object_mut(id).and_then(Object::as_dict_mut) {
                entry.set("Nums", Object::Array(rebuilt));
                return true;
            }
        }
        _ => {}
    }
    false
}

fn collect_number_tree(doc: &Document, node: &Object, out: &mut Vec<(usize, Dictionary)>, depth: u8) {
    if depth > 12 {
        return;
    }
    let dict = match node {
        Object::Dictionary(d) => d,
        Object::Reference(id) => match doc.get_dictionary(*id) {
            Ok(d) => d,
            Err(_) => return,
        },
        _ => return,
    };
    if let Ok(nums) = dict.get(b"Nums").and_then(Object::as_array) {
        for pair in nums.chunks(2) {
            let [start, val] = pair else { continue };
            let Ok(start) = start.as_i64() else { continue };
            if start < 0 {
                continue;
            }
            let entry = match val {
                Object::Dictionary(d) => d.clone(),
                Object::Reference(id) => match doc.get_dictionary(*id) {
                    Ok(d) => d.clone(),
                    Err(_) => continue,
                },
                _ => continue,
            };
            out.push((start as usize, entry));
        }
    }
    if let Ok(kids) = dict.get(b"Kids").and_then(Object::as_array) {
        for kid in kids {
            collect_number_tree(doc, kid, out, depth + 1);
        }
    }
}

fn to_roman(mut n: u32) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    const TABLE: &[(u32, &str)] = &[
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for &(val, sym) in TABLE {
        while n >= val {
            out.push_str(sym);
            n -= val;
        }
    }
    out
}

fn to_alpha(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    let idx = (n - 1) % 26;
    let count = ((n - 1) / 26) as usize + 1;
    let ch = (b'A' + idx as u8) as char;
    std::iter::repeat_n(ch, count.min(6)).collect()
}

fn format_page_label(dict: &Dictionary, offset: usize) -> String {
    let prefix = dict.get(b"P").ok().and_then(crate::docutil::pdf_text_value).unwrap_or_default();
    let style = dict.get(b"S").and_then(Object::as_name).unwrap_or(b"");
    let start = dict.get(b"St").and_then(Object::as_i64).unwrap_or(1).max(1) as u32;
    let num = start.saturating_add(offset as u32);
    let suffix = match style {
        b"D" => num.to_string(),
        b"R" => to_roman(num),
        b"r" => to_roman(num).to_ascii_lowercase(),
        b"A" => to_alpha(num),
        b"a" => to_alpha(num).to_ascii_lowercase(),
        _ => String::new(),
    };
    format!("{prefix}{suffix}")
}

/// Reads `/Catalog -> /PageLabels` (ISO 32000-1 12.4.2) into one label per
/// page. Returns an empty vector when the document defines no `/PageLabels`.
pub fn read_page_labels(doc: &Document) -> Vec<String> {
    let Some(root_labels) = doc.catalog().ok().and_then(|c| c.get(b"PageLabels").ok()) else {
        return Vec::new();
    };
    let page_count = doc.get_pages().len();
    if page_count == 0 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    collect_number_tree(doc, root_labels, &mut entries, 0);
    if entries.is_empty() {
        return Vec::new();
    }
    entries.sort_by_key(|(start, _)| *start);
    let mut labels = Vec::with_capacity(page_count);
    for page_idx in 0..page_count {
        if let Some((start, dict)) = entries.iter().rev().find(|(start, _)| *start <= page_idx) {
            labels.push(format_page_label(dict, page_idx - start));
        } else {
            labels.push((page_idx + 1).to_string());
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn make_doc_with_pages(count: usize) -> Document {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..count {
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count as i64 }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    #[test]
    fn read_page_labels_returns_empty_when_absent() {
        let doc = make_doc_with_pages(3);
        assert!(read_page_labels(&doc).is_empty());
    }

    #[test]
    fn read_page_labels_formats_roman_decimal_alpha_and_prefix() {
        let mut doc = make_doc_with_pages(7);
        let nums = vec![
            Object::Integer(0),
            Object::Dictionary(dictionary! { "S" => "r" }),
            Object::Integer(2),
            Object::Dictionary(dictionary! { "S" => "D", "St" => 1 }),
            Object::Integer(4),
            Object::Dictionary(dictionary! { "S" => "D", "P" => Object::string_literal("A-"), "St" => 10 }),
            Object::Integer(6),
            Object::Dictionary(dictionary! { "S" => "R", "St" => 9 }),
        ];
        let labels_id = doc.add_object(dictionary! { "Nums" => nums });
        let root_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        doc.get_object_mut(root_id).unwrap().as_dict_mut().unwrap().set("PageLabels", labels_id);

        let labels = read_page_labels(&doc);
        assert_eq!(labels, vec!["i", "ii", "1", "2", "A-10", "A-11", "IX"]);
        assert_eq!(to_alpha(1), "A");
        assert_eq!(to_alpha(27), "AA");
    }
}
