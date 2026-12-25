use lopdf::{dictionary, Document, Object, Stream};
use pdfcore::docutil::OverwritePolicy;
use pdfcore::organize::{sanitize_bookmark_slug, split_pdf};
use pdfcore::pages::SplitMode;
use pdfcore::progress::CancelToken;
use std::path::Path;

fn make_pdf_with_payload(path: &Path, page_count: u32, payload_bytes_per_page: usize, bookmarks: &[(u32, &str)]) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    let mut page_ids = Vec::new();
    for i in 0..page_count {
        let mut raw = Vec::with_capacity(payload_bytes_per_page + 64);
        if payload_bytes_per_page > 0 {
            raw.extend_from_slice(b"% ");
            for j in 0..payload_bytes_per_page {
                raw.push(b'A' + (((i as usize * 31 + j * 17 + (j / 13)) % 26) as u8));
            }
            raw.push(b'\n');
        }
        let content_id = doc.add_object(Stream::new(dictionary! {}, raw));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
        page_ids.push(page_id);
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_count as i64,
        }),
    );

    let mut catalog = dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    };

    if !bookmarks.is_empty() {
        let outlines_id = doc.new_object_id();
        let mut item_ids = Vec::new();
        for (page, title) in bookmarks {
            let page_id = page_ids[(page - 1) as usize];
            let id = doc.add_object(dictionary! {
                "Title" => Object::string_literal(*title),
                "Parent" => outlines_id,
                "Dest" => vec![Object::Reference(page_id), Object::Name(b"Fit".to_vec())],
            });
            item_ids.push(id);
        }
        for (idx, id) in item_ids.iter().enumerate() {
            let dict = doc.get_object_mut(*id).unwrap().as_dict_mut().unwrap();
            if idx > 0 {
                dict.set("Prev", Object::Reference(item_ids[idx - 1]));
            }
            if idx + 1 < item_ids.len() {
                dict.set("Next", Object::Reference(item_ids[idx + 1]));
            }
        }
        doc.objects.insert(
            outlines_id,
            Object::Dictionary(dictionary! {
                "Type" => "Outlines",
                "First" => Object::Reference(item_ids[0]),
                "Last" => Object::Reference(*item_ids.last().unwrap()),
                "Count" => item_ids.len() as i64,
            }),
        );
        catalog.set("Outlines", Object::Reference(outlines_id));
    }

    let catalog_id = doc.add_object(catalog);
    doc.trailer.set("Root", catalog_id);
    doc.save(path).unwrap();
}

#[test]
fn split_by_bookmarks_splits_at_outline_pages_with_sanitized_names() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("dava.pdf");
    let out = dir.path().join("out");
    make_pdf_with_payload(&src, 6, 0, &[(2, "1. Dava Dilekçesi/Ek"), (5, "2. Karar")]);

    let parts = split_pdf(
        &src,
        &SplitMode::ByBookmarks { max_level: Some(1) },
        &out,
        OverwritePolicy::Replace,
        None,
        &|_| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!((parts[0].first_page, parts[0].last_page), (1, 1));
    assert_eq!((parts[1].first_page, parts[1].last_page), (2, 4));
    assert_eq!((parts[2].first_page, parts[2].last_page), (5, 6));
    assert!(parts[1].path.contains("1_Dava"));
    assert_eq!(sanitize_bookmark_slug(" ../A:B/C "), "A_B_C");
}

#[test]
fn split_by_max_size_keeps_multi_page_parts_under_limit_and_preserves_all_pages() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("buyuk.pdf");
    let out = dir.path().join("out_size");
    // Uncompressible-ish payload (~28 KB per page after flate? Use pseudo-random bytes via LCG).
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    let mut seed: u64 = 0x1234_5678_9abc_def0;
    for _ in 0..6u32 {
        let mut raw = Vec::with_capacity(28_000);
        for _ in 0..28_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            raw.push((seed >> 33) as u8);
        }
        let cid = doc.add_object(Stream::new(dictionary! {}, raw));
        let pid = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => cid,
        });
        kids.push(Object::Reference(pid));
    }
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 6 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    doc.save(&src).unwrap();

    let limit = 70 * 1024;
    let parts = split_pdf(
        &src,
        &SplitMode::MaxSizeBytes { max_bytes: limit },
        &out,
        OverwritePolicy::Replace,
        None,
        &|_| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert!(parts.len() >= 2, "expected multiple parts, got {}", parts.len());
    let total_pages: u32 = parts.iter().map(|p| p.last_page - p.first_page + 1).sum();
    assert_eq!(total_pages, 6);
    for part in &parts {
        let len = std::fs::metadata(&part.path).unwrap().len();
        assert!(len <= limit, "part {} is {len} bytes (> {limit})", part.path);
    }
}
