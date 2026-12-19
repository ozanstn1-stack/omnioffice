//! ODT multi-section page layouts and master pages round-trip support.

use super::text_write::{
    cm, escape, parse_cm, watermark_frame_xml, watermark_styles_xml, write_blocks, AutoStyles, Media, NoteContext,
};
use super::{read_blocks, NoteReadState, ReadStyles};
use crate::model::{Block, PageSetup, SectionProps, TextDocument};
use crate::xml::{XmlNode, XmlWriter};
use crate::zip::ZipReader;
use std::collections::HashMap;

fn page_layout_xml(name: &str, page: &PageSetup, columns: u32) -> String {
    let landscape = page.orientation == "landscape" || page.width_pt > page.height_pt;
    let (w, h) = if landscape {
        (page.width_pt.max(page.height_pt), page.width_pt.min(page.height_pt))
    } else {
        (page.width_pt.min(page.height_pt), page.width_pt.max(page.height_pt))
    };
    let mut xml = format!(
        "<style:page-layout style:name=\"{name}\"><style:page-layout-properties fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"",
        cm(w),
        cm(h),
        if landscape { "landscape" } else { "portrait" },
        cm(page.margin_top_pt),
        cm(page.margin_bottom_pt),
        cm(page.margin_left_pt),
        cm(page.margin_right_pt)
    );
    let cols = columns.max(page.columns);
    if cols > 1 {
        xml.push_str(&format!(
            "><style:columns fo:column-count=\"{cols}\" fo:column-gap=\"{}\"/></style:page-layout-properties></style:page-layout>",
            cm(page.column_spacing_pt.max(12.0))
        ));
    } else {
        xml.push_str("/></style:page-layout>");
    }
    xml
}

fn header_footer_xml(
    header: &[Block],
    footer: &[Block],
    watermark: &str,
    styles: &mut AutoStyles,
    media: &mut Media,
    notes: &NoteContext,
) -> String {
    let mut out = String::new();
    if !header.is_empty() || !watermark.is_empty() {
        let mut writer = XmlWriter::new();
        write_blocks(&mut writer, header, styles, media, notes, 0, false);
        writer.raw(watermark);
        out.push_str(&format!("<style:header>{}</style:header>", writer.finish()));
    }
    if !footer.is_empty() {
        let mut writer = XmlWriter::new();
        write_blocks(&mut writer, footer, styles, media, notes, 0, false);
        out.push_str(&format!("<style:footer>{}</style:footer>", writer.finish()));
    }
    out
}

/// Emits `<office:automatic-styles>` + `<office:master-styles>` with `Standard`
/// for section 0 and `PL_S{n}` / `MP_S{n}` for each `Block::SectionBreak`.
pub(super) fn write_master_styles(document: &TextDocument) -> String {
    let mut media = Media::default();
    let mut styles = AutoStyles::with_prefix("M");
    let notes = NoteContext::for_document(document);
    let watermark = document.watermark.as_ref().map(watermark_frame_xml).unwrap_or_default();

    let mut layouts = page_layout_xml("pm1", &document.page, document.page.columns);
    let base_hf = header_footer_xml(&document.header, &document.footer, &watermark, &mut styles, &mut media, &notes);
    let mut masters = format!(
        "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">{base_hf}</style:master-page>"
    );

    let mut sec_idx = 0usize;
    for block in &document.blocks {
        if let Block::SectionBreak { section } = block {
            sec_idx += 1;
            let pl = format!("PL_S{sec_idx}");
            let mp = format!("MP_S{sec_idx}");
            layouts.push_str(&page_layout_xml(&pl, &section.page, section.columns));
            let hf = header_footer_xml(&section.header, &section.footer, "", &mut styles, &mut media, &notes);
            masters.push_str(&format!(
                "<style:master-page style:name=\"{}\" style:page-layout-name=\"{}\">{hf}</style:master-page>",
                escape(&mp),
                escape(&pl)
            ));
        }
    }

    let mut auto_entries = document.watermark.as_ref().map(watermark_styles_xml).unwrap_or_default();
    auto_entries.push_str(&styles.entries_xml());
    let automatic = if auto_entries.is_empty() {
        String::new()
    } else {
        format!("<office:automatic-styles>{auto_entries}</office:automatic-styles>")
    };
    format!("{automatic}<office:master-styles>{layouts}{masters}</office:master-styles>")
}

fn read_page_layout(node: &XmlNode) -> (PageSetup, u32) {
    let mut page = PageSetup::default();
    let mut columns = 1u32;
    let mut props_list = Vec::new();
    node.find_all("page-layout-properties", &mut props_list);
    if let Some(props) = props_list.first() {
        if let Some(v) = props.attr_any_ns("page-width").and_then(parse_cm) {
            page.width_pt = v;
        }
        if let Some(v) = props.attr_any_ns("page-height").and_then(parse_cm) {
            page.height_pt = v;
        }
        if let Some(v) = props.attr_any_ns("margin-top").and_then(parse_cm) {
            page.margin_top_pt = v;
        }
        if let Some(v) = props.attr_any_ns("margin-bottom").and_then(parse_cm) {
            page.margin_bottom_pt = v;
        }
        if let Some(v) = props.attr_any_ns("margin-left").and_then(parse_cm) {
            page.margin_left_pt = v;
        }
        if let Some(v) = props.attr_any_ns("margin-right").and_then(parse_cm) {
            page.margin_right_pt = v;
        }
        page.orientation = match props.attr_any_ns("print-orientation") {
            Some("landscape") => "landscape".into(),
            Some("portrait") => "portrait".into(),
            _ => {
                if page.width_pt > page.height_pt {
                    "landscape".into()
                } else {
                    "portrait".into()
                }
            }
        };
        page.size = "custom".into();
        if let Some(col_node) = props.child("columns") {
            if let Some(cnt) = col_node.attr_any_ns("column-count").and_then(|v| v.parse::<u32>().ok()) {
                columns = cnt.max(1);
                page.columns = columns;
            }
            if let Some(gap) = col_node.attr_any_ns("column-gap").and_then(parse_cm) {
                page.column_spacing_pt = gap;
            }
        }
    }
    (page, columns)
}

/// Parses all `<style:page-layout>` and `<style:master-page>` definitions in `styles.xml`.
pub(super) fn read_master_sections(
    styles_root: &XmlNode,
    read_styles: &ReadStyles,
    reader: &ZipReader,
    warnings: &mut Vec<String>,
    note_state: &mut NoteReadState,
) -> (Option<PageSetup>, Vec<Block>, Vec<Block>, HashMap<String, SectionProps>) {
    let mut layout_nodes = Vec::new();
    styles_root.find_all("page-layout", &mut layout_nodes);
    let mut layouts: HashMap<String, (PageSetup, u32)> = HashMap::new();
    for node in layout_nodes {
        if let Some(name) = node.attr_any_ns("name") {
            layouts.insert(name.to_string(), read_page_layout(node));
        }
    }

    let mut master_nodes = Vec::new();
    styles_root.find_all("master-page", &mut master_nodes);
    let mut sections: HashMap<String, SectionProps> = HashMap::new();
    let mut default_page: Option<PageSetup> = None;
    let mut default_header: Vec<Block> = Vec::new();
    let mut default_footer: Vec<Block> = Vec::new();

    for (idx, mp) in master_nodes.iter().enumerate() {
        let Some(name) = mp.attr_any_ns("name") else { continue };
        let pl_name = mp.attr_any_ns("page-layout-name").unwrap_or_default();
        let (page, columns) = layouts.get(pl_name).cloned().unwrap_or_else(|| (PageSetup::default(), 1));
        let header =
            mp.child("header").map(|h| read_blocks(h, read_styles, reader, warnings, note_state)).unwrap_or_default();
        let footer =
            mp.child("footer").map(|f| read_blocks(f, read_styles, reader, warnings, note_state)).unwrap_or_default();
        if name == "Standard" || (idx == 0 && default_page.is_none()) {
            default_page = Some(page.clone());
            default_header = header.clone();
            default_footer = footer.clone();
        }
        sections.insert(name.to_string(), SectionProps { page, header, footer, columns, ..Default::default() });
    }
    if default_page.is_none() {
        if let Some((first_page, _)) = layouts.values().next() {
            default_page = Some(first_page.clone());
        }
    }
    (default_page, default_header, default_footer, sections)
}
