use super::*;

fn temp_file(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfsak-recent-{label}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join(format!("{label}.pdf"));
    std::fs::write(&file, b"%PDF").expect("write");
    file
}

#[test]
fn entries_become_token_refs_and_missing_files_are_dropped() {
    let file = temp_file("kept");
    let missing = file.parent().unwrap().join("gone.pdf");
    let entries = vec![
        RecentEntry {
            path: file.display().to_string(),
            file_name: "kept.pdf".into(),
            tool: "merge".into(),
            timestamp: 2,
            last_page: Some(7),
        },
        RecentEntry {
            path: missing.display().to_string(),
            file_name: "gone.pdf".into(),
            tool: "merge".into(),
            timestamp: 1,
            last_page: None,
        },
    ];
    let refs = refs(entries);
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].file_name, "kept.pdf");
    assert_eq!(refs[0].last_page, Some(7));
    assert_eq!(files::resolve(&refs[0].token, FileAccess::Read).unwrap(), file);
    std::fs::remove_dir_all(file.parent().unwrap()).ok();
}

#[test]
fn legacy_recent_json_without_last_page_deserializes_cleanly() {
    let raw = r#"[{"path":"/tmp/doc.pdf","fileName":"doc.pdf","tool":"_reader","timestamp":100}]"#;
    let parsed: Vec<RecentEntry> = serde_json::from_str(raw).expect("legacy json");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].last_page, None);
    let roundtrip = serde_json::to_string(&parsed).expect("serialize");
    assert!(!roundtrip.contains("lastPage"));
}

#[test]
fn upsert_preserves_last_page_and_apply_updates_it() {
    let existing = vec![RecentEntry {
        path: "/tmp/book.pdf".into(),
        file_name: "book.pdf".into(),
        tool: "_reader".into(),
        timestamp: 10,
        last_page: Some(12),
    }];
    let reopened = RecentEntry {
        path: "/tmp/book.pdf".into(),
        file_name: "book.pdf".into(),
        tool: "_reader".into(),
        timestamp: 20,
        last_page: None,
    };
    let mut updated = upsert_entry(existing, reopened);
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].last_page, Some(12));
    assert_eq!(updated[0].timestamp, 20);

    assert!(!apply_last_page(&mut updated, "/tmp/book.pdf", 0));
    assert!(!apply_last_page(&mut updated, "/tmp/book.pdf", 12));
    assert!(apply_last_page(&mut updated, "/tmp/book.pdf", 18));
    assert_eq!(updated[0].last_page, Some(18));
    assert!(!apply_last_page(&mut updated, "/tmp/missing.pdf", 3));
}
