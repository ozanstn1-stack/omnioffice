//! Pure-Rust EPUB 3 export and import built on `crate::zip` and `quick-xml`.
//!
//! Export writes an OCF-compliant EPUB 3 container whose first entry is the
//! uncompressed `mimetype` file (`application/epub+zip`), splitting chapters at
//! `Heading1` boundaries and embedding images as manifest resources. Import
//! lives in `epub_read.rs` (strips `<head>`, `<script>`, `<style>`, and rejects
//! ZIP path traversal).

use crate::error::OfficeResult;
use crate::io::write_atomic;
use crate::model::{Block, Run, TextDocument};
use crate::zip::ZipWriter;
use std::path::Path;

pub use crate::epub_read::{read_epub_bytes, read_epub_file, EpubRead};

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn safe_href(href: &str) -> Option<&str> {
    let trimmed = href.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        Some(trimmed)
    } else {
        None
    }
}

fn first_doc_lang(document: &TextDocument) -> &str {
    for block in &document.blocks {
        if let Block::Paragraph { runs, .. } = block {
            for run in runs {
                if let Some(lang) = run.lang.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
                    return lang;
                }
            }
        }
    }
    "tr"
}

fn render_runs_xhtml(runs: &[Run]) -> String {
    let mut out = String::new();
    for run in runs {
        let mut inner = escape_xml(&run.text);
        if run.superscript {
            inner = format!("<sup>{inner}</sup>");
        } else if run.subscript {
            inner = format!("<sub>{inner}</sub>");
        }
        if run.strike {
            inner = format!("<s>{inner}</s>");
        }
        if run.underline {
            inner = format!("<u>{inner}</u>");
        }
        if run.italic {
            inner = format!("<em>{inner}</em>");
        }
        if run.bold {
            inner = format!("<strong>{inner}</strong>");
        }
        if let Some(link) = run.link.as_deref().and_then(safe_href) {
            inner = format!("<a href=\"{}\">{inner}</a>", escape_xml(link));
        }
        out.push_str(&inner);
    }
    out
}

fn render_blocks_xhtml(blocks: &[Block], images: &mut Vec<(String, String, Vec<u8>)>) -> String {
    let mut out = String::new();
    let mut open_list: Option<&'static str> = None;
    let close_list = |out: &mut String, open: &mut Option<&'static str>| {
        if let Some(tag) = open.take() {
            out.push_str(&format!("</{tag}>\n"));
        }
    };

    for block in blocks {
        match block {
            Block::Paragraph { props, runs } => {
                if let Some(list) = props.list.as_ref() {
                    let tag = if list.kind == "number" { "ol" } else { "ul" };
                    if open_list != Some(tag) {
                        close_list(&mut out, &mut open_list);
                        out.push_str(&format!("<{tag}>\n"));
                        open_list = Some(tag);
                    }
                    out.push_str(&format!("<li>{}</li>\n", render_runs_xhtml(runs)));
                } else {
                    close_list(&mut out, &mut open_list);
                    let style = props.style.as_str();
                    let body = render_runs_xhtml(runs);
                    if let Some(lvl) = style.strip_prefix("Heading").and_then(|s| s.parse::<u8>().ok()) {
                        let clamped = lvl.clamp(1, 6);
                        out.push_str(&format!("<h{clamped}>{body}</h{clamped}>\n"));
                    } else if style == "Title" {
                        out.push_str(&format!("<h1>{body}</h1>\n"));
                    } else {
                        out.push_str(&format!("<p>{body}</p>\n"));
                    }
                }
            }
            Block::Table { table } => {
                close_list(&mut out, &mut open_list);
                out.push_str("<table>\n");
                for row in &table.rows {
                    out.push_str("<tr>");
                    let tag = if row.header { "th" } else { "td" };
                    for cell in &row.cells {
                        out.push_str(&format!("<{tag}>{}</{tag}>", render_blocks_xhtml(&cell.blocks, images)));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Block::Image { image, .. } => {
                close_list(&mut out, &mut open_list);
                let idx = images.len() + 1;
                let fname = format!("images/img-{idx}.{}", image.extension());
                let mime = if image.mime.is_empty() { "image/png".to_string() } else { image.mime.clone() };
                images.push((fname.clone(), mime, image.bytes()));
                out.push_str(&format!(
                    "<p><img src=\"{}\" alt=\"{}\" /></p>\n",
                    escape_xml(&fname),
                    escape_xml(&image.alt)
                ));
            }
            Block::Rule => {
                close_list(&mut out, &mut open_list);
                out.push_str("<hr />\n");
            }
            Block::PageBreak | Block::SectionBreak { .. } => {
                close_list(&mut out, &mut open_list);
            }
            Block::Toc { .. } | Block::Chart { .. } | Block::Equation { .. } => {
                close_list(&mut out, &mut open_list);
                let summary = block.plain_text();
                if !summary.is_empty() {
                    out.push_str(&format!("<p>{}</p>\n", escape_xml(&summary)));
                }
            }
        }
    }
    close_list(&mut out, &mut open_list);
    out
}

/// Serializes a `TextDocument` into an OCF-compliant EPUB 3 archive.
pub fn write_epub(document: &TextDocument) -> OfficeResult<Vec<u8>> {
    let mut writer = ZipWriter::new();
    // EPUB OCF requirement: `mimetype` must be the very first entry, uncompressed.
    writer.add_stored("mimetype", b"application/epub+zip");
    writer.add_text(
        "META-INF/container.xml",
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n",
            "  <rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles>\n",
            "</container>\n",
        ),
    );

    let title = if document.metadata.title.trim().is_empty() {
        if document.title.trim().is_empty() {
            "Untitled"
        } else {
            document.title.trim()
        }
    } else {
        document.metadata.title.trim()
    };
    let author = document.metadata.author.trim();
    let lang = first_doc_lang(document);

    let mut chapters: Vec<(String, Vec<&Block>)> = Vec::new();
    for block in &document.blocks {
        let is_h1 = matches!(block, Block::Paragraph { props, .. } if props.style == "Heading1");
        if is_h1 {
            let heading = block.plain_text().trim().to_string();
            let ch_title = if heading.is_empty() { format!("Chapter {}", chapters.len() + 1) } else { heading };
            chapters.push((ch_title, vec![block]));
        } else if let Some(last) = chapters.last_mut() {
            last.1.push(block);
        } else {
            chapters.push((title.to_string(), vec![block]));
        }
    }
    if chapters.is_empty() {
        chapters.push((title.to_string(), Vec::new()));
    }

    let mut images: Vec<(String, String, Vec<u8>)> = Vec::new();
    let mut manifest = vec![
        r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#.to_string(),
        r#"<item id="css" href="styles.css" media-type="text/css"/>"#.to_string(),
    ];
    let mut spine = Vec::new();
    let mut nav_links = Vec::new();

    for (idx, (ch_title, blocks)) in chapters.iter().enumerate() {
        let owned: Vec<Block> = blocks.iter().map(|b| (*b).clone()).collect();
        let body = render_blocks_xhtml(&owned, &mut images);
        let file = format!("chapter-{}.xhtml", idx + 1);
        let id = format!("ch{}", idx + 1);
        let xhtml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\">\n\
<head><meta charset=\"utf-8\"/><title>{title}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"styles.css\"/></head>\n\
<body>\n{body}</body>\n</html>\n",
            lang = escape_xml(lang),
            title = escape_xml(ch_title),
        );
        writer.add_text(&format!("OEBPS/{file}"), &xhtml);
        manifest.push(format!("<item id=\"{id}\" href=\"{file}\" media-type=\"application/xhtml+xml\"/>"));
        spine.push(format!("<itemref idref=\"{id}\"/>"));
        nav_links.push(format!("<li><a href=\"{file}\">{}</a></li>", escape_xml(ch_title)));
    }
    for (idx, (fname, mime, bytes)) in images.iter().enumerate() {
        writer.add(&format!("OEBPS/{fname}"), bytes);
        manifest.push(format!(
            "<item id=\"img{}\" href=\"{}\" media-type=\"{}\"/>",
            idx + 1,
            escape_xml(fname),
            escape_xml(mime)
        ));
    }
    writer.add_text(
        "OEBPS/styles.css",
        "body{font-family:serif;line-height:1.5;margin:1.2em}table{border-collapse:collapse;width:100%}th,td{border:1px solid #999;padding:4px 6px}img{max-width:100%;height:auto}\n",
    );
    writer.add_text(
        "OEBPS/nav.xhtml",
        &format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\">\n\
<head><meta charset=\"utf-8\"/><title>{title}</title></head>\n\
<body><nav epub:type=\"toc\" id=\"toc\"><h1>{title}</h1><ol>\n{links}\n</ol></nav></body>\n</html>\n",
            lang = escape_xml(lang),
            title = escape_xml(title),
            links = nav_links.join("\n"),
        ),
    );
    let uid = uuid::Uuid::new_v4();
    let creator = if author.is_empty() {
        String::new()
    } else {
        format!("\n    <dc:creator>{}</dc:creator>", escape_xml(author))
    };
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\">\n\
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
    <dc:identifier id=\"bookid\">urn:uuid:{uid}</dc:identifier>\n\
    <dc:title>{title}</dc:title>{creator}\n\
    <dc:language>{lang}</dc:language>\n\
    <meta property=\"dcterms:modified\">2026-12-25T00:00:00Z</meta>\n\
  </metadata>\n  <manifest>\n    {manifest}\n  </manifest>\n  <spine>\n    {spine}\n  </spine>\n</package>\n",
        title = escape_xml(title),
        lang = escape_xml(lang),
        manifest = manifest.join("\n    "),
        spine = spine.join("\n    "),
    );
    writer.add_text("OEBPS/content.opf", &opf);
    Ok(writer.finish())
}

pub fn write_epub_file(path: &Path, document: &TextDocument) -> OfficeResult<()> {
    write_atomic(path, &write_epub(document)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ImageData, ListInfo, ParaProps, TableData};

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
        0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn epub_roundtrip_and_uncompressed_mimetype() {
        let mut doc = TextDocument::new_blank("Deneme Kitap");
        doc.metadata.title = "Deneme Kitap".into();
        doc.metadata.author = "Ayşe Yazar".into();
        doc.blocks = vec![
            Block::heading("Bölüm 1", 1),
            Block::Paragraph {
                props: ParaProps::default(),
                runs: vec![
                    Run { text: "Merhaba ".into(), lang: Some("tr".into()), ..Default::default() },
                    Run { text: "dünya".into(), bold: true, italic: true, ..Default::default() },
                    Run { text: " link".into(), link: Some("https://example.com".into()), ..Default::default() },
                ],
            },
            Block::Paragraph {
                props: ParaProps { list: Some(ListInfo::default()), ..Default::default() },
                runs: vec![Run { text: "Madde bir".into(), ..Default::default() }],
            },
            Block::Rule,
            Block::Table { table: TableData::simple(2, 2, 240.0) },
            Block::Image {
                image: ImageData::from_bytes("dot.png", TINY_PNG),
                width_pt: 20.0,
                height_pt: 20.0,
                align: "center".into(),
                caption: String::new(),
                wrap: "topBottom".into(),
            },
        ];

        let bytes = write_epub(&doc).unwrap();
        assert_eq!(&bytes[0..4], &[0x50, 0x4B, 0x03, 0x04]);
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0, "mimetype must be stored uncompressed");
        let name_len = u16::from_le_bytes([bytes[26], bytes[27]]) as usize;
        assert_eq!(&bytes[30..30 + name_len], b"mimetype");

        let back = read_epub_bytes(&bytes).unwrap();
        assert_eq!(back.document.metadata.title, "Deneme Kitap");
        assert_eq!(back.document.metadata.author, "Ayşe Yazar");
        assert!(back.document.blocks.iter().any(|b| b.plain_text().contains("Bölüm 1")));
        assert!(back.document.blocks.iter().any(|b| matches!(b, Block::Rule)));
        assert!(back.document.blocks.iter().any(|b| matches!(b, Block::Table { .. })));
        assert!(back.document.blocks.iter().any(|b| matches!(b, Block::Image { .. })));
        assert!(back.warnings.is_empty(), "unexpected warnings: {:?}", back.warnings);
    }

    #[test]
    fn epub_import_strips_scripts_and_rejects_traversal() {
        let mut writer = ZipWriter::new();
        writer.add_stored("mimetype", b"application/epub+zip");
        writer.add_text(
            "META-INF/container.xml",
            r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        );
        writer.add_text(
            "OEBPS/content.opf",
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sec</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="bad" href="../secret.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="bad"/></spine></package>"#,
        );
        writer.add_text(
            "OEBPS/ch1.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title></head><body><script>alert(1)</script><style>body{color:red}</style><p>Safe text</p><img src="../etc/passwd" alt="no"/></body></html>"#,
        );
        let read = read_epub_bytes(&writer.finish()).unwrap();
        let full = read.document.plain_text();
        assert!(full.contains("Safe text"));
        assert!(!full.contains("alert(1)"));
        assert!(!full.contains("color:red"));
        assert!(read.warnings.iter().any(|w| w.contains("../secret.xhtml")));
        assert!(read.warnings.iter().any(|w| w.contains("../etc/passwd")));
    }
}
