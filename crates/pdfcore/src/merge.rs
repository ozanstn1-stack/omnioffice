//! Merging documents and combining page selections from several files.

use crate::docutil::*;
use crate::error::{PdfError, PdfResult};
use crate::progress::{CancelToken, ProgressCallback, ProgressEvent};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MergeOptions {
    /// Copy the Info dictionary of the first input into the merged output.
    #[serde(default = "default_true")]
    pub preserve_metadata: bool,
    /// Prepend a clickable A4 table of contents page listing every source file.
    #[serde(default)]
    pub generate_toc: bool,
    /// Optional heading for the generated table of contents page.
    #[serde(default)]
    pub toc_title: Option<String>,
    /// Add root `/Outlines` bookmarks pointing to the first page of each source file.
    #[serde(default)]
    pub add_bookmarks: bool,
}

fn default_true() -> bool {
    true
}

fn display_stem(path: &str) -> String {
    let base = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
    base.strip_suffix(".pdf").or_else(|| base.strip_suffix(".PDF")).unwrap_or(base).to_string()
}

fn winansi_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let mapped = match ch {
            'ğ' => 'g',
            'Ğ' => 'G',
            'ş' => 's',
            'Ş' => 'S',
            'ı' => 'i',
            'İ' => 'I',
            _ => ch,
        };
        if mapped == '(' || mapped == ')' || mapped == '\\' {
            out.push('\\');
            out.push(mapped);
        } else if (0x20..=0x7E).contains(&(mapped as u32)) {
            out.push(mapped);
        } else if let Some(byte) = latin1_byte(mapped) {
            out.push_str(&format!("\\{byte:03o}"));
        } else {
            out.push('?');
        }
    }
    out
}

fn latin1_byte(ch: char) -> Option<u8> {
    let code = ch as u32;
    if (0xA0..=0xFF).contains(&code) {
        Some(code as u8)
    } else {
        None
    }
}

fn add_toc_pages(out: &mut Document, entries: &[(String, ObjectId, usize)], title: &str) -> PdfResult<Vec<ObjectId>> {
    const PAGE_W: f32 = 595.28;
    const PAGE_H: f32 = 841.89;
    const MARGIN_X: f32 = 48.0;
    const ROW_H: f32 = 22.0;
    const ROWS_PER_PAGE: usize = 30;
    let font_regular = out.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let font_bold = out.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica-Bold",
        "Encoding" => "WinAnsiEncoding",
    });
    let resources_id = out.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_regular,
            "F2" => font_bold,
        },
    });
    let chunks: Vec<&[(String, ObjectId, usize)]> = entries.chunks(ROWS_PER_PAGE).collect();
    let total_toc = chunks.len();
    let mut toc_page_ids = Vec::with_capacity(total_toc);
    for (chunk_idx, chunk) in chunks.iter().enumerate() {
        let mut content = String::new();
        let mut annots: Vec<Object> = Vec::new();
        let heading =
            if chunk_idx == 0 { title.to_string() } else { format!("{title} ({}/{total_toc})", chunk_idx + 1) };
        content.push_str(&format!(
            "BT /F2 18 Tf {MARGIN_X:.2} {:.2} Td ({}) Tj ET\n",
            PAGE_H - 64.0,
            winansi_escape(&heading)
        ));
        content.push_str(&format!(
            "0.75 0.78 0.82 RG 0.75 w {MARGIN_X:.2} {:.2} m {:.2} {:.2} l S\n",
            PAGE_H - 76.0,
            PAGE_W - MARGIN_X,
            PAGE_H - 76.0
        ));
        for (row_idx, (label, target_id, target_page)) in chunk.iter().enumerate() {
            let y = PAGE_H - 104.0 - (row_idx as f32) * ROW_H;
            let shifted_page = target_page + total_toc;
            let trimmed: String = if label.chars().count() > 68 {
                let mut s: String = label.chars().take(65).collect();
                s.push_str("...");
                s
            } else {
                label.clone()
            };
            let page_num_str = shifted_page.to_string();
            content.push_str(&format!(
                "BT /F1 11 Tf 0.10 0.16 0.25 rg {MARGIN_X:.2} {y:.2} Td ({}) Tj ET\n",
                winansi_escape(&trimmed)
            ));
            let num_x = PAGE_W - MARGIN_X - (page_num_str.len() as f32 * 6.5);
            content.push_str(&format!("BT /F2 11 Tf 0.15 0.39 0.92 rg {num_x:.2} {y:.2} Td ({page_num_str}) Tj ET\n"));
            let link_id = out.add_object(dictionary! {
                "Type" => "Annot",
                "Subtype" => "Link",
                "Rect" => vec![
                    Object::Real(MARGIN_X),
                    Object::Real(y - 4.0),
                    Object::Real(PAGE_W - MARGIN_X),
                    Object::Real(y + 13.0),
                ],
                "Border" => vec![0.into(), 0.into(), 0.into()],
                "Dest" => vec![Object::Reference(*target_id), Object::Name(b"Fit".to_vec())],
            });
            annots.push(Object::Reference(link_id));
        }
        let stream_id = out.add_object(lopdf::Stream::new(dictionary! {}, content.into_bytes()));
        let page_id = out.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(PAGE_W), Object::Real(PAGE_H)],
            "Resources" => resources_id,
            "Contents" => stream_id,
            "Annots" => annots,
        });
        toc_page_ids.push(page_id);
    }
    Ok(toc_page_ids)
}

fn attach_bookmarks(out: &mut Document, catalog: &mut Dictionary, entries: &[(String, ObjectId, usize)]) {
    if entries.is_empty() {
        return;
    }
    let outlines_id = out.new_object_id();
    let item_ids: Vec<ObjectId> = entries.iter().map(|_| out.new_object_id()).collect();
    for (idx, (label, target_id, _)) in entries.iter().enumerate() {
        let mut dict = dictionary! {
            "Title" => pdf_text_object(label),
            "Parent" => outlines_id,
            "Dest" => vec![Object::Reference(*target_id), Object::Name(b"Fit".to_vec())],
        };
        if idx > 0 {
            dict.set("Prev", Object::Reference(item_ids[idx - 1]));
        }
        if idx + 1 < item_ids.len() {
            dict.set("Next", Object::Reference(item_ids[idx + 1]));
        }
        out.objects.insert(item_ids[idx], Object::Dictionary(dict));
    }
    let outlines_dict = dictionary! {
        "Type" => "Outlines",
        "First" => item_ids[0],
        "Last" => item_ids[item_ids.len() - 1],
        "Count" => entries.len() as i64,
    };
    out.objects.insert(outlines_id, Object::Dictionary(outlines_dict));
    catalog.set("Outlines", Object::Reference(outlines_id));
    catalog.set("PageMode", Object::Name(b"UseOutlines".to_vec()));
}

/// Merges already loaded documents (in the given order) into one new document.
pub fn merge_documents(sources: Vec<(String, Document)>, options: &MergeOptions) -> PdfResult<Document> {
    if sources.is_empty() {
        return Err(PdfError::InvalidInput("no documents to merge".into()));
    }
    let mut out = Document::new();
    out.version = "1.7".to_string();
    let mut page_ids: Vec<ObjectId> = Vec::new();
    let mut toc_entries: Vec<(String, ObjectId, usize)> = Vec::new();
    let mut offset: u32 = 1;
    let mut first_info: Option<Dictionary> = None;

    for (path, mut src) in sources {
        materialize_all_pages(&mut src).map_err(|e| PdfError::ProcessingFailed(format!("{path}: {e}")))?;
        let pages_in_order: Vec<ObjectId> = src.get_pages().values().copied().collect();
        if pages_in_order.is_empty() {
            continue;
        }
        if first_info.is_none() && options.preserve_metadata {
            first_info = src
                .trailer
                .get(b"Info")
                .ok()
                .and_then(|o| o.as_reference().ok())
                .and_then(|id| src.get_dictionary(id).ok())
                .cloned();
        }
        let mut rename: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
        let mut max_old: u32 = 0;
        for id in src.objects.keys() {
            max_old = max_old.max(id.0);
        }
        for id in src.objects.keys() {
            rename.insert(*id, (id.0 + offset, id.1));
        }
        for (id, obj) in src.objects.iter() {
            let mut copy = obj.clone();
            rename_refs(&mut copy, &rename);
            out.objects.insert(rename[id], copy);
        }
        out.max_id = out.max_id.max(offset + max_old);
        offset += max_old + 1;
        let start_page = page_ids.len() + 1;
        let first_new_page_id = rename[&pages_in_order[0]];
        toc_entries.push((display_stem(&path), first_new_page_id, start_page));
        for pid in pages_in_order {
            page_ids.push(rename[&pid]);
        }
    }
    if page_ids.is_empty() {
        return Err(PdfError::InvalidPdf("inputs contain no pages".into()));
    }

    if options.generate_toc {
        let title =
            options.toc_title.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Table of Contents");
        let toc_ids = add_toc_pages(&mut out, &toc_entries, title)?;
        let mut combined = toc_ids;
        combined.extend(page_ids);
        page_ids = combined;
    }

    let pages_id = out.add_object(Object::Dictionary(dictionary! {
        "Type" => "Pages",
        "Kids" => Vec::<Object>::new(),
        "Count" => 0i64,
    }));
    let kids: Vec<Object> = page_ids.iter().map(|id| Object::Reference(*id)).collect();
    {
        let pages = out.get_object_mut(pages_id)?.as_dict_mut()?;
        pages.set("Kids", Object::Array(kids.clone()));
        pages.set("Count", Object::Integer(kids.len() as i64));
    }
    for id in &page_ids {
        if let Ok(dict) = out.get_object_mut(*id).and_then(Object::as_dict_mut) {
            dict.set("Parent", Object::Reference(pages_id));
        }
    }
    let mut catalog = dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    };
    catalog.set("PageMode", Object::Name(b"UseNone".to_vec()));
    if options.add_bookmarks {
        attach_bookmarks(&mut out, &mut catalog, &toc_entries);
    }
    let catalog_id = out.add_object(Object::Dictionary(catalog));
    out.trailer.set("Root", Object::Reference(catalog_id));
    if let Some(mut info) = first_info {
        info.set("Producer", pdf_text_object("OmniOffice"));
        info.set("ModDate", pdf_text_object(&lopdf_date_now()));
        let info_id = out.add_object(Object::Dictionary(info));
        out.trailer.set("Info", Object::Reference(info_id));
    } else {
        let info_id = out.add_object(Object::Dictionary(dictionary! {
            "Producer" => pdf_text_object("OmniOffice"),
            "ModDate" => pdf_text_object(&lopdf_date_now()),
        }));
        out.trailer.set("Info", Object::Reference(info_id));
    }
    out.trailer.set("Size", Object::Integer((out.max_id + 1) as i64));
    Ok(out)
}

pub fn lopdf_date_now() -> String {
    // PDF date string: D:YYYYMMDDHHmmSS+HH'mm'
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (y, mo, d, h, mi, s) = civil_from_unix(now as i64);
    format!("D:{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z")
}

/// Days-from-civil algorithm (Howard Hinnant), UTC.
fn civil_from_unix(unix: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = unix.div_euclid(86400);
    let secs = unix.rem_euclid(86400);
    let h = (secs / 3600) as u32;
    let mi = ((secs % 3600) / 60) as u32;
    let s = (secs % 60) as u32;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, h, mi, s)
}

fn rename_refs(obj: &mut Object, rename: &BTreeMap<ObjectId, ObjectId>) {
    match obj {
        Object::Reference(id) => {
            if let Some(new_id) = rename.get(id) {
                *id = *new_id;
            } else {
                *obj = Object::Null;
            }
        }
        Object::Array(items) => {
            for item in items.iter_mut() {
                rename_refs(item, rename);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                rename_refs(value, rename);
            }
        }
        Object::Stream(stream) => {
            for (_, value) in stream.dict.iter_mut() {
                rename_refs(value, rename);
            }
        }
        _ => {}
    }
}

/// Merges PDF files from disk in the given order.
pub fn merge_files(
    inputs: &[PathBuf],
    output: &Path,
    options: &MergeOptions,
    policy: OverwritePolicy,
    progress: &ProgressCallback,
    cancel: &CancelToken,
) -> PdfResult<(PathBuf, u32)> {
    if inputs.len() < 2 {
        return Err(PdfError::InvalidInput("select at least two PDF files".into()));
    }
    let mut sources = Vec::with_capacity(inputs.len());
    for (index, path) in inputs.iter().enumerate() {
        cancel.check()?;
        progress(ProgressEvent::new("merge.load", index as u64, inputs.len() as u64));
        let doc = load_document(path, None)?;
        sources.push((path.display().to_string(), doc));
    }
    cancel.check()?;
    progress(ProgressEvent::new("merge.write", 0, 1));
    let mut merged = merge_documents(sources, options)?;
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut merged, &final_path, true)?;
    let pages = merged.get_pages().len() as u32;
    progress(ProgressEvent::new("merge.write", 1, 1));
    Ok((final_path, pages))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::Stream;

    fn sample_doc(page_count: usize) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..page_count {
            let content = doc.add_object(Stream::new(dictionary! {}, b"BT ET".to_vec()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
                "Contents" => content,
            });
            kids.push(Object::Reference(page));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => page_count as i64 }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc
    }

    #[test]
    fn merge_with_toc_and_bookmarks_shifts_page_count_and_adds_links() {
        let merged = merge_documents(
            vec![("C:/docs/Dilekçe.pdf".into(), sample_doc(2)), ("C:/docs/Şirket Raporu.pdf".into(), sample_doc(1))],
            &MergeOptions {
                preserve_metadata: true,
                generate_toc: true,
                toc_title: Some("İçindekiler".into()),
                add_bookmarks: true,
            },
        )
        .unwrap();
        let pages = merged.get_pages();
        assert_eq!(pages.len(), 4, "1 TOC cover page + 3 source pages");
        let toc_page = merged.get_dictionary(pages[&1]).unwrap();
        let annots = toc_page.get(b"Annots").unwrap().as_array().unwrap();
        assert_eq!(annots.len(), 2, "one clickable link per source file");
        let first_link = merged.get_dictionary(annots[0].as_reference().unwrap()).unwrap();
        assert_eq!(first_link.get(b"Subtype").unwrap().as_name().unwrap(), b"Link");
        let first_dest = first_link.get(b"Dest").unwrap().as_array().unwrap();
        assert_eq!(first_dest[0].as_reference().unwrap(), pages[&2]);
        let second_link = merged.get_dictionary(annots[1].as_reference().unwrap()).unwrap();
        let second_dest = second_link.get(b"Dest").unwrap().as_array().unwrap();
        assert_eq!(second_dest[0].as_reference().unwrap(), pages[&4]);

        let catalog = merged.catalog().unwrap();
        let outlines_id = catalog.get(b"Outlines").unwrap().as_reference().unwrap();
        let outlines = merged.get_dictionary(outlines_id).unwrap();
        assert_eq!(outlines.get(b"Count").unwrap().as_i64().unwrap(), 2);
        let first_bm = merged.get_dictionary(outlines.get(b"First").unwrap().as_reference().unwrap()).unwrap();
        let title_bytes = first_bm.get(b"Title").unwrap().as_str().unwrap();
        assert!(title_bytes.starts_with(&[0xFE, 0xFF]), "UTF-16BE BOM preserves Turkish chars");
        assert_eq!(catalog.get(b"PageMode").unwrap().as_name().unwrap(), b"UseOutlines");
    }
}
