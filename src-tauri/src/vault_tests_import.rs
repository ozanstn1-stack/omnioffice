use super::tests_core::{scan_request, search_request, temp_root, test_config};
use super::*;

#[test]
fn import_rejects_bad_extensions_oversize_and_missing_paths() {
    let base = temp_root("import-guard");
    let root = base.join("root");
    let picks = base.join("picks");
    std::fs::create_dir_all(&picks).expect("picks dir");
    let binary = picks.join("tool.exe");
    std::fs::write(&binary, b"MZ ...").expect("write exe");
    let big = picks.join("big.txt");
    std::fs::write(&big, "x".repeat(64)).expect("write big");
    let missing = picks.join("gone.txt");

    let report = import_files_capped(
        &root,
        &[
            binary.display().to_string(),
            big.display().to_string(),
            missing.display().to_string(),
            String::new(),
            "../../outside.txt".to_string(),
        ],
        8,
    );
    assert!(report.imported.is_empty());
    assert_eq!(report.skipped.len(), 5);
    assert!(report.skipped[0].reason.contains("unsupported document type"));
    assert!(report.skipped[1].reason.contains("larger than the 8 byte import limit"));
    assert!(report.skipped[2].reason.contains("no longer exists"));
    assert!(report.skipped[3].reason.contains("empty path"));
    assert!(report.skipped[4].reason.contains("no longer exists"), "a traversal path cannot resolve to a file");
    assert!(!imported_dir(&root).exists() || std::fs::read_dir(imported_dir(&root)).expect("dir").next().is_none());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn import_names_are_sanitized_bounded_and_never_contain_separators() {
    assert_eq!(sanitize_import_name("a/b.txt").as_deref(), Some("b.txt"));
    assert_eq!(sanitize_import_name("bad?name.txt").as_deref(), Some("bad_name.txt"));
    assert!(sanitize_import_name("..").is_none(), "a parent reference is never usable");
    assert!(sanitize_import_name(".").is_none());
    let long = format!("{}.txt", "a".repeat(500));
    let cleaned = sanitize_import_name(&long).expect("long name is cut, not refused");
    assert!(cleaned.chars().count() <= IMPORT_NAME_CHARS);
    assert!(cleaned.ends_with(".txt"), "the extension survives the cut: {cleaned}");
    let sneaky = sanitize_import_name("..\\..\\escape.txt").expect("sneaky name");
    assert!(!sneaky.contains('/') && !sneaky.contains('\\'), "no separators survive: {sneaky}");
}

#[test]
fn imported_documents_become_an_index_root_and_are_searchable() {
    let base = temp_root("import-scan");
    let root = base.join("root");
    let picks = base.join("picks");
    std::fs::create_dir_all(&picks).expect("picks dir");
    let source = picks.join("harbour.txt");
    std::fs::write(&source, "Harbour notes: the lantern is green").expect("write");
    let report = import_files(&root, &[source.display().to_string()]);
    assert_eq!(report.imported.len(), 1);

    // An Android vault starts with an empty folder list; the import root
    // must be discovered anyway.
    let config = test_config(Vec::new());
    let outcome = scan_folders_with(&root, &config, &scan_request(), &CancelToken::new(), true);
    assert_eq!(outcome.index.documents.len(), 1);
    let document = &outcome.index.documents[0];
    assert!(document.file_name.ends_with("harbour.txt"), "{}", document.file_name);
    assert_eq!(document.path, report.imported[0].path);
    assert!(document.text.contains("lantern"));

    let found = search_at(&root, &search_request("lantern"));
    assert_eq!(found.total, 1);
    assert!(found.hits[0].file_name.ends_with("harbour.txt"));
    // The imported text is cached like any other vault document.
    assert!(document_text_path(&root, &document.id).expect("cache path").exists());

    // The desktop scan (include_imports = false) ignores the same root.
    // Skipped when the tests themselves run on Android, where the flag is
    // always on by platform policy.
    if cfg!(not(target_os = "android")) {
        let desktop = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
        assert!(desktop.index.documents.is_empty(), "desktop keeps the folder model");
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn status_reports_platform_capabilities_and_counts_the_import_root() {
    let base = temp_root("capabilities");
    let status = vault_status_at(&base.join("root"));
    assert!(status.can_import_files);
    assert_eq!(status.can_scan_folders, cfg!(not(target_os = "android")));
    assert_eq!(status.folders, usize::from(cfg!(target_os = "android")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn startup_repair_clears_a_stale_scanning_flag() {
    let base = temp_root("repair");
    let root = base.join("root");
    let mut status = read_stored_status(&root);
    status.scanning = true;
    status.last_scan = Some("2026-01-01T00:00:00Z".into());
    write_stored_status(&root, &status).expect("write");
    assert!(vault_status_at(&root).scanning);
    repair_stored_status(&root).expect("repair");
    let repaired = vault_status_at(&root);
    assert!(!repaired.scanning && repaired.last_scan.as_deref() == Some("2026-01-01T00:00:00Z"));
    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn import_never_follows_symlinks() {
    let base = temp_root("import-symlink");
    let (root, picks) = (base.join("root"), base.join("picks"));
    std::fs::create_dir_all(&picks).expect("picks dir");
    let (target, link) = (picks.join("real.txt"), picks.join("link.txt"));
    std::fs::write(&target, "real content").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    let report = import_files(&root, &[link.display().to_string()]);
    assert!(report.imported.is_empty() && report.skipped[0].reason.contains("not a regular file"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn chunk_snippet_survives_turkish_case_folding() {
    let text = format!("{}needle", "İ".repeat(100));
    assert!(chunk_snippet(&text, &["needle".to_string()]).contains("needle"));
}

#[test]
fn chunk_snippet_returns_the_start_when_no_term_matches() {
    assert!(chunk_snippet("kısa bir metin", &["yok".to_string()]).starts_with("kısa"));
}

#[test]
fn vault_config_collections_round_trip_and_filter_hits() {
    let mut cfg = VaultConfig::default();
    cfg.collections.push(VaultCollection {
        id: "col-1".into(),
        name: "Kira Dosyası".into(),
        folders: vec!["/docs/kira".into()],
        tags: vec!["sözleşme".into()],
    });
    let json = serde_json::to_string(&cfg).expect("serialize");
    let parsed: VaultConfig = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(parsed.collections, cfg.collections);

    let hits = vec![
        VaultSearchHit {
            document_id: "1".into(),
            path: "/docs/kira/2026-sozlesme.pdf".into(),
            file_name: "2026-sozlesme.pdf".into(),
            extension: "pdf".into(),
            size: 100,
            modified: "".into(),
            score: 1.0,
            match_label: "page 1".into(),
            snippet: "Kira sözleşme süresi 1 yıldır.".into(),
            matched_terms: vec![],
        },
        VaultSearchHit {
            document_id: "2".into(),
            path: "/docs/diger/fatura.pdf".into(),
            file_name: "fatura.pdf".into(),
            extension: "pdf".into(),
            size: 100,
            modified: "".into(),
            score: 0.9,
            match_label: "page 1".into(),
            snippet: "sözleşme dışı fatura".into(),
            matched_terms: vec![],
        },
    ];
    let filtered = filter_hits_by_collection(hits, &cfg.collections[0]);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].document_id, "1");
}
