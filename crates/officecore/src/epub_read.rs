//! Pure-Rust EPUB 3 reader (quick-xml 0.42) extracted from `epub.rs`.

use crate::epub::safe_href;
use crate::error::{OfficeError, OfficeResult};
use crate::model::{Block, ImageData, ListInfo, ParaProps, Run, TableCell, TableData, TableRow, TextDocument};
use crate::zip::{ZipLimits, ZipReader};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::path::Path;

pub struct EpubRead {
    pub document: TextDocument,
    pub warnings: Vec<String>,
}

fn local_name(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_ascii_lowercase()
}

fn normalize_zip_path(base_dir: &str, href: &str) -> Option<String> {
    let raw = href.split('#').next().unwrap_or(href).split('?').next().unwrap_or(href).trim();
    if raw.is_empty() || raw.starts_with('/') || raw.starts_with('\\') {
        return None;
    }
    if raw.len() >= 2 && raw.as_bytes()[1] == b':' {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in base_dir.split('/') {
        if !seg.is_empty() {
            parts.push(seg);
        }
    }
    for seg in normalized.split('/') {
        match seg {
            "" | "." => continue,
            ".." => return None,
            other => {
                if other.contains(':') {
                    return None;
                }
                parts.push(other);
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn parse_container_opf(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) if local_name(e.name().as_ref()) == "rootfile" => {
                for attr in e.attributes().flatten() {
                    if local_name(attr.key.as_ref()) == "full-path" {
                        return Some(attr.value.into_owned());
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

struct OpfData {
    title: String,
    author: String,
    lang: Option<String>,
    manifest: HashMap<String, String>,
    spine: Vec<String>,
}

fn parse_opf(xml: &str) -> OpfData {
    let mut data = OpfData {
        title: String::new(),
        author: String::new(),
        lang: None,
        manifest: HashMap::new(),
        spine: Vec::new(),
    };
    let mut reader = Reader::from_str(xml);
    let mut in_meta: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let tag = local_name(e.name().as_ref());
                if matches!(tag.as_str(), "title" | "creator" | "language") {
                    in_meta = Some(tag);
                } else if tag == "item" {
                    let (mut id, mut href) = (String::new(), String::new());
                    for attr in e.attributes().flatten() {
                        match local_name(attr.key.as_ref()).as_str() {
                            "id" => id = attr.value.into_owned(),
                            "href" => href = attr.value.into_owned(),
                            _ => {}
                        }
                    }
                    if !id.is_empty() && !href.is_empty() {
                        data.manifest.insert(id, href);
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = local_name(e.name().as_ref());
                if tag == "item" {
                    let (mut id, mut href) = (String::new(), String::new());
                    for attr in e.attributes().flatten() {
                        match local_name(attr.key.as_ref()).as_str() {
                            "id" => id = attr.value.into_owned(),
                            "href" => href = attr.value.into_owned(),
                            _ => {}
                        }
                    }
                    if !id.is_empty() && !href.is_empty() {
                        data.manifest.insert(id, href);
                    }
                } else if tag == "itemref" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == "idref" {
                            data.spine.push(attr.value.into_owned());
                        }
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(tag) = in_meta.as_deref() {
                    let raw = e.into_inner();
                    let text =
                        quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or_else(|_| raw.into_owned());
                    let text = text.trim();
                    if !text.is_empty() {
                        match tag {
                            "title" if data.title.is_empty() => data.title = text.to_string(),
                            "creator" if data.author.is_empty() => data.author = text.to_string(),
                            "language" if data.lang.is_none() => data.lang = Some(text.to_string()),
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                if in_meta.as_deref() == Some(local_name(e.name().as_ref()).as_str()) {
                    in_meta = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    data
}

#[derive(Default)]
struct InlineState {
    bold: u32,
    italic: u32,
    underline: u32,
    strike: u32,
    sup: u32,
    sub: u32,
    links: Vec<Option<String>>,
}

impl InlineState {
    fn to_run(&self, text: String, lang: Option<&str>) -> Run {
        Run {
            text,
            bold: self.bold > 0,
            italic: self.italic > 0,
            underline: self.underline > 0,
            strike: self.strike > 0,
            superscript: self.sup > 0,
            subscript: self.sub > 0,
            link: self.links.iter().rev().flatten().next().cloned(),
            lang: lang.map(str::to_string),
            ..Default::default()
        }
    }
}

fn parse_chapter_xhtml(
    xml: &str,
    chapter_dir: &str,
    zip: &ZipReader,
    lang: Option<&str>,
    warnings: &mut Vec<String>,
) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut skip_depth: u32 = 0;
    let mut inline = InlineState::default();
    let mut active_para: Option<(ParaProps, Vec<Run>)> = None;
    let mut list_stack: Vec<&'static str> = Vec::new();
    let mut table_rows: Option<Vec<TableRow>> = None;
    let mut active_row: Option<(bool, Vec<TableCell>)> = None;
    let mut active_cell: Option<Vec<Run>> = None;

    let flush = |blocks: &mut Vec<Block>, active_para: &mut Option<(ParaProps, Vec<Run>)>| {
        if let Some((props, runs)) = active_para.take() {
            if !runs.is_empty() {
                blocks.push(Block::Paragraph { props, runs });
            }
        }
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let tag = local_name(e.name().as_ref());
                if skip_depth > 0 || matches!(tag.as_str(), "head" | "script" | "style") {
                    skip_depth += 1;
                    continue;
                }
                match tag.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush(&mut blocks, &mut active_para);
                        let style = format!("Heading{}", &tag[1..]);
                        active_para = Some((ParaProps { style, ..Default::default() }, Vec::new()));
                    }
                    "p" | "div" | "blockquote" if active_cell.is_none() => {
                        flush(&mut blocks, &mut active_para);
                        active_para = Some((ParaProps::default(), Vec::new()));
                    }
                    "ul" => {
                        flush(&mut blocks, &mut active_para);
                        list_stack.push("bullet");
                    }
                    "ol" => {
                        flush(&mut blocks, &mut active_para);
                        list_stack.push("number");
                    }
                    "li" => {
                        flush(&mut blocks, &mut active_para);
                        let kind = list_stack.last().copied().unwrap_or("bullet");
                        let list = ListInfo {
                            kind: kind.into(),
                            level: list_stack.len().saturating_sub(1) as u32,
                            start: 1,
                            marker: if kind == "number" { "1.".into() } else { "•".into() },
                        };
                        active_para = Some((ParaProps { list: Some(list), ..Default::default() }, Vec::new()));
                    }
                    "table" => {
                        flush(&mut blocks, &mut active_para);
                        table_rows = Some(Vec::new());
                    }
                    "tr" if table_rows.is_some() => active_row = Some((false, Vec::new())),
                    "th" | "td" => {
                        if let Some((is_hdr, _)) = active_row.as_mut() {
                            if tag == "th" {
                                *is_hdr = true;
                            }
                            active_cell = Some(Vec::new());
                        }
                    }
                    "strong" | "b" => inline.bold += 1,
                    "em" | "i" => inline.italic += 1,
                    "u" => inline.underline += 1,
                    "s" | "del" => inline.strike += 1,
                    "sup" => inline.sup += 1,
                    "sub" => inline.sub += 1,
                    "a" => {
                        let mut href = None;
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == "href" {
                                href = safe_href(attr.value.as_ref()).map(str::to_string);
                            }
                        }
                        inline.links.push(href);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) if skip_depth == 0 => {
                let tag = local_name(e.name().as_ref());
                if tag == "hr" {
                    flush(&mut blocks, &mut active_para);
                    blocks.push(Block::Rule);
                } else if tag == "img" {
                    let (mut src, mut alt) = (String::new(), String::new());
                    for attr in e.attributes().flatten() {
                        match local_name(attr.key.as_ref()).as_str() {
                            "src" => src = attr.value.into_owned(),
                            "alt" => alt = attr.value.into_owned(),
                            _ => {}
                        }
                    }
                    if let Some(zip_path) = normalize_zip_path(chapter_dir, &src) {
                        if let Ok(bytes) = zip.read(&zip_path) {
                            let mut image = ImageData::from_bytes(&zip_path, &bytes);
                            image.alt = alt;
                            flush(&mut blocks, &mut active_para);
                            blocks.push(Block::Image {
                                image,
                                width_pt: 240.0,
                                height_pt: 180.0,
                                align: "center".into(),
                                caption: String::new(),
                                wrap: "topBottom".into(),
                            });
                        }
                    } else if !src.is_empty() {
                        warnings.push(format!("Skipped unsafe or unsupported image path: {src}"));
                    }
                }
            }
            Ok(Event::Text(e)) if skip_depth == 0 => {
                let raw = e.into_inner();
                let unescaped =
                    quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or_else(|_| raw.into_owned());
                let cleaned = unescaped.replace(['\r', '\n'], " ");
                if !cleaned.trim().is_empty() || active_para.is_some() || active_cell.is_some() {
                    let run = inline.to_run(cleaned, lang);
                    if let Some(cell_runs) = active_cell.as_mut() {
                        cell_runs.push(run);
                    } else if let Some((_, runs)) = active_para.as_mut() {
                        runs.push(run);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = local_name(e.name().as_ref());
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                match tag.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" => flush(&mut blocks, &mut active_para),
                    "p" | "div" | "blockquote" if active_cell.is_none() => flush(&mut blocks, &mut active_para),
                    "ul" | "ol" => {
                        flush(&mut blocks, &mut active_para);
                        list_stack.pop();
                    }
                    "th" | "td" => {
                        if let (Some(runs), Some((_, cells))) = (active_cell.take(), active_row.as_mut()) {
                            cells.push(TableCell {
                                blocks: vec![Block::Paragraph { props: ParaProps::default(), runs }],
                                ..Default::default()
                            });
                        }
                    }
                    "tr" => {
                        if let (Some((header, cells)), Some(rows)) = (active_row.take(), table_rows.as_mut()) {
                            rows.push(TableRow { cells, header, height_pt: None });
                        }
                    }
                    "table" => {
                        if let Some(rows) = table_rows.take() {
                            let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
                            if !rows.is_empty() {
                                blocks.push(Block::Table {
                                    table: TableData {
                                        rows,
                                        column_widths_pt: vec![120.0; cols],
                                        borders: true,
                                        border_color: "#CBD5E1".into(),
                                        align: "left".into(),
                                    },
                                });
                            }
                        }
                    }
                    "strong" | "b" => inline.bold = inline.bold.saturating_sub(1),
                    "em" | "i" => inline.italic = inline.italic.saturating_sub(1),
                    "u" => inline.underline = inline.underline.saturating_sub(1),
                    "s" | "del" => inline.strike = inline.strike.saturating_sub(1),
                    "sup" => inline.sup = inline.sup.saturating_sub(1),
                    "sub" => inline.sub = inline.sub.saturating_sub(1),
                    "a" => {
                        inline.links.pop();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    flush(&mut blocks, &mut active_para);
    blocks
}

/// Parses an EPUB 3 package from raw bytes into a `TextDocument`.
pub fn read_epub_bytes(bytes: &[u8]) -> OfficeResult<EpubRead> {
    let zip = ZipReader::open_with_limits(bytes.to_vec(), ZipLimits::default())?;
    let mut warnings = Vec::new();
    let container_xml = zip
        .read_text("META-INF/container.xml")
        .map_err(|_| OfficeError::corrupt("EPUB is missing META-INF/container.xml"))?;
    let opf_raw = parse_container_opf(&container_xml)
        .ok_or_else(|| OfficeError::corrupt("EPUB container.xml has no valid rootfile"))?;
    let opf_path = normalize_zip_path("", &opf_raw)
        .ok_or_else(|| OfficeError::corrupt("EPUB rootfile path is unsafe or invalid"))?;
    let opf_dir = opf_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let opf = parse_opf(&zip.read_text(&opf_path)?);

    let title = if opf.title.is_empty() { "EPUB Document" } else { &opf.title };
    let mut document = TextDocument::new_blank(title);
    document.metadata.title = title.to_string();
    document.metadata.author = opf.author;
    document.blocks.clear();

    for idref in &opf.spine {
        let Some(href) = opf.manifest.get(idref) else {
            warnings.push(format!("Spine item missing from manifest: {idref}"));
            continue;
        };
        let Some(chapter_path) = normalize_zip_path(opf_dir, href) else {
            warnings.push(format!("Rejected unsafe spine path: {href}"));
            continue;
        };
        let chapter_dir = chapter_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        match zip.read_text(&chapter_path) {
            Ok(xhtml) => document.blocks.extend(parse_chapter_xhtml(
                &xhtml,
                chapter_dir,
                &zip,
                opf.lang.as_deref(),
                &mut warnings,
            )),
            Err(err) => warnings.push(format!("Could not read chapter {chapter_path}: {err}")),
        }
    }
    if document.blocks.is_empty() {
        document.blocks.push(Block::paragraph(""));
    }
    Ok(EpubRead { document, warnings })
}

pub fn read_epub_file(path: &Path) -> OfficeResult<EpubRead> {
    read_epub_bytes(&crate::io::read_bytes(path)?)
}
