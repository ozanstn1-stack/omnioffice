//! Native ODF fields and bookmarks XML + round-trip tests.

use officecore::compat::{format_capabilities, SupportLevel};
use officecore::model::{Block, Bookmark, FieldRef, ParaProps, Run, TextDocument};
use officecore::odf::{read_odt, write_odt};
use officecore::zip::ZipReader;

fn field_run(kind: &str, target: &str, cached: &str) -> Run {
    Run {
        text: cached.into(),
        field: Some(FieldRef { kind: kind.into(), target: target.into(), cached: cached.into() }),
        ..Default::default()
    }
}

#[test]
fn odt_fields_emit_native_xml_and_round_trip() {
    let mut doc = TextDocument::new_blank("Field Spec");
    doc.blocks = vec![
        Block::Paragraph {
            props: ParaProps::default(),
            runs: vec![
                Run { text: "Page ".into(), ..Default::default() },
                Run { bold: true, color: Some("#1D4ED8".into()), ..field_run("page", "", "3") },
                Run { text: " of ".into(), ..Default::default() },
                field_run("pages", "", "12"),
                Run { text: " · ".into(), ..Default::default() },
                field_run("date", "", "2026-12-06"),
                Run { text: " ".into(), ..Default::default() },
                field_run("time", "", "09:30"),
                Run { text: " · ".into(), ..Default::default() },
                field_run("title", "", "Field Spec"),
                Run { text: " by ".into(), ..Default::default() },
                field_run("author", "", "Ada"),
            ],
        },
        Block::Paragraph {
            props: ParaProps::default(),
            runs: vec![
                Run { text: "See ".into(), ..Default::default() },
                field_run("ref", "sec1", "Section 1"),
                Run { text: " (p.".into(), ..Default::default() },
                field_run("refPage", "sec1", "4"),
                Run { text: ") / fn ".into(), ..Default::default() },
                field_run("footnote", "fn1", "1"),
            ],
        },
    ];
    doc.header = vec![Block::Paragraph {
        props: ParaProps::default(),
        runs: vec![
            Run { italic: true, ..field_run("title", "", "Field Spec") },
            Run { text: " - ".into(), ..Default::default() },
            field_run("date", "", "2026-12-06"),
        ],
    }];
    doc.footer = vec![Block::Paragraph {
        props: ParaProps::default(),
        runs: vec![Run { text: "P.".into(), ..Default::default() }, Run { bold: true, ..field_run("page", "", "3") }],
    }];

    let bytes = write_odt(&doc).unwrap();
    let zip = ZipReader::open(bytes.clone()).unwrap();
    let content = zip.read_text("content.xml").unwrap();
    let styles = zip.read_text("styles.xml").unwrap();

    for tag in [
        "<text:page-number text:select-page=\"current\">3</text:page-number>",
        "<text:page-count>12</text:page-count>",
        "<text:date text:fixed=\"true\">2026-12-06</text:date>",
        "<text:time text:fixed=\"true\">09:30</text:time>",
        "<text:title>Field Spec</text:title>",
        "<text:initial-creator>Ada</text:initial-creator>",
        "<text:bookmark-ref text:reference-format=\"text\" text:ref-name=\"sec1\">Section 1</text:bookmark-ref>",
        "<text:bookmark-ref text:reference-format=\"page\" text:ref-name=\"sec1\">4</text:bookmark-ref>",
        "<text:note-ref text:note-class=\"footnote\" text:reference-format=\"text\" text:ref-name=\"fn1\">1</text:note-ref>",
    ] {
        assert!(content.contains(tag), "missing {tag} in {content}");
    }
    assert!(styles.contains("<text:title>Field Spec</text:title>"));
    assert!(styles.contains("<text:page-number text:select-page=\"current\">3</text:page-number>"));

    let back = read_odt(&bytes).unwrap().document;
    let body_fields: Vec<(FieldRef, bool, Option<String>)> = back
        .blocks
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph { runs, .. } => {
                runs.iter().filter_map(|r| r.field.clone().map(|f| (f, r.bold, r.color.clone()))).collect::<Vec<_>>()
            }
            _ => vec![],
        })
        .collect();
    assert_eq!(body_fields.len(), 9);
    assert_eq!(
        body_fields[0],
        (FieldRef { kind: "page".into(), target: "".into(), cached: "3".into() }, true, Some("#1D4ED8".into()))
    );
    assert_eq!(body_fields[1].0.kind, "pages");
    assert_eq!(body_fields[2].0.kind, "date");
    assert_eq!(body_fields[3].0.kind, "time");
    assert_eq!(body_fields[4].0.kind, "title");
    assert_eq!(body_fields[5].0.kind, "author");
    assert_eq!(body_fields[6].0, FieldRef { kind: "ref".into(), target: "sec1".into(), cached: "Section 1".into() });
    assert_eq!(body_fields[7].0, FieldRef { kind: "refPage".into(), target: "sec1".into(), cached: "4".into() });
    assert_eq!(body_fields[8].0, FieldRef { kind: "footnote".into(), target: "fn1".into(), cached: "1".into() });

    let Block::Paragraph { runs: header_runs, .. } = &back.header[0] else { panic!("expected header paragraph") };
    assert!(header_runs[0].italic);
    assert_eq!(header_runs[0].field.as_ref().unwrap().kind, "title");
    assert_eq!(header_runs[2].field.as_ref().unwrap().kind, "date");

    let Block::Paragraph { runs: footer_runs, .. } = &back.footer[0] else { panic!("expected footer paragraph") };
    assert!(footer_runs[1].bold);
    assert_eq!(footer_runs[1].field.as_ref().unwrap().kind, "page");
}

#[test]
fn odt_bookmarks_round_trip_at_exact_offsets_and_list_items() {
    let mut doc = TextDocument::new_blank("Bookmarks");
    let list_props = ParaProps {
        list: Some(officecore::model::ListInfo { kind: "bullet".into(), level: 0, start: 1, marker: "•".into() }),
        ..Default::default()
    };
    doc.blocks = vec![
        Block::Paragraph {
            props: ParaProps { style: "Heading1".into(), ..Default::default() },
            runs: vec![Run { text: "Intro".into(), bold: true, ..Default::default() }],
        },
        Block::Paragraph {
            props: ParaProps::default(),
            runs: vec![Run { text: "Hello World!".into(), ..Default::default() }],
        },
        Block::Paragraph { props: list_props, runs: vec![Run { text: "Bullet Item".into(), ..Default::default() }] },
    ];
    doc.bookmarks = vec![
        Bookmark { id: "b1".into(), name: "top".into(), block: 0, offset: 0 },
        Bookmark { id: "b2".into(), name: "mid".into(), block: 1, offset: 6 },
        Bookmark { id: "b3".into(), name: "tail".into(), block: 1, offset: 12 },
        Bookmark { id: "b4".into(), name: "li".into(), block: 2, offset: 7 },
    ];

    let bytes = write_odt(&doc).unwrap();
    let content = ZipReader::open(bytes.clone()).unwrap().read_text("content.xml").unwrap();
    for name in ["top", "mid", "tail", "li"] {
        assert!(content.contains(&format!("<text:bookmark text:name=\"{name}\"/>")));
    }
    let back = read_odt(&bytes).unwrap().document;
    let summary: Vec<(&str, u32, u32)> = back.bookmarks.iter().map(|b| (b.name.as_str(), b.block, b.offset)).collect();
    assert_eq!(summary, vec![("top", 0, 0), ("mid", 1, 6), ("tail", 1, 12), ("li", 2, 7)]);
}

#[test]
fn odt_reads_foreign_bookmark_start_and_reports_full_fields_capability() {
    let caps = format_capabilities("odt");
    let row = caps.features.iter().find(|f| f.feature == "fields").unwrap();
    assert_eq!(row.level, SupportLevel::Full);

    // Build an ODT whose content uses foreign <text:bookmark-start>/<text:bookmark-end>.
    let doc = TextDocument::new_blank("Foreign");
    let base = write_odt(&doc).unwrap();
    let reader = ZipReader::open(base).unwrap();
    let mut writer = officecore::zip::ZipWriter::new();
    for name in ["mimetype", "META-INF/manifest.xml", "styles.xml", "meta.xml", "settings.xml"] {
        writer.add_text(name, &reader.read_text(name).unwrap());
    }
    let body = reader.read_text("content.xml").unwrap().replace(
        "<text:p text:style-name=\"P1\"></text:p>",
        "<text:p>Start <text:bookmark-start text:name=\"anchor1\"/>marked<text:bookmark-end text:name=\"anchor1\"/> end</text:p>",
    );
    writer.add_text("content.xml", &body);
    let back = read_odt(&writer.finish()).unwrap().document;
    assert_eq!(back.bookmarks.len(), 1);
    assert_eq!(back.bookmarks[0].name, "anchor1");
    assert_eq!(back.bookmarks[0].block, 0);
    assert_eq!(back.bookmarks[0].offset, 6);
}
