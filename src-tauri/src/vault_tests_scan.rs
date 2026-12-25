use super::extract::strip_html_tags;
use super::tests_core::{sample_index, scan_request, search_request, temp_root, test_config};
use super::*;

#[test]
fn corrupted_index_recovers_to_empty_and_rescans() {
    let base = temp_root("corrupt");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(docs_dir(&root)).expect("vault dir");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("note.txt"), "Recovery works").expect("txt");
    std::fs::write(index_path(&root), b"}}} not json").expect("damage index");

    let (index, warnings) = load_index(&root);
    assert!(index.documents.is_empty());
    assert!(!warnings.is_empty(), "recovery produces a warning");

    let config = test_config(vec![docs.display().to_string()]);
    let outcome = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(outcome.index.documents.len(), 1);
    assert!(load_index(&root).0.documents.len() == 1, "index is usable again");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn fold_matches_turkish_letters() {
    let folded = |text: &str| fold(text).into_iter().collect::<String>();
    assert_eq!(folded("Şişli Güneş İĞDIR ı"), "sisli gunes igdir i");
    // Every i/I/ı/İ spelling folds to the same needle.
    for spelling in ["sisli", "SİSLİ", "sısli", "Şişli", "ŞİŞLİ"] {
        assert!(folded(spelling).contains("sisli"), "{spelling}");
    }
    // The mapping stays 1:1 so snippet offsets keep lining up.
    assert_eq!(fold("Şişli").len(), "Şişli".chars().count());
}

#[test]
fn folder_outside_the_config_is_never_scanned() {
    let base = temp_root("optin");
    let root = base.join("root");
    let selected = base.join("selected");
    let other = base.join("other");
    std::fs::create_dir_all(&selected).expect("selected");
    std::fs::create_dir_all(&other).expect("other");
    std::fs::write(selected.join("wanted.txt"), "selected folder text").expect("selected file");
    std::fs::write(other.join("unwanted.txt"), "unselected folder text").expect("other file");

    let config = test_config(vec![selected.display().to_string()]);
    let mut request = scan_request();
    request.folders = Some(vec![selected.display().to_string(), other.display().to_string()]);
    let outcome = scan_folders(&root, &config, &request, &CancelToken::new());

    assert_eq!(outcome.index.documents.len(), 1);
    let document = &outcome.index.documents[0];
    assert!(Path::new(&document.path).starts_with(&selected));
    assert!(
        outcome.warnings.iter().any(|warning| warning.contains("other")),
        "the unselected folder is reported: {:?}",
        outcome.warnings
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn broken_files_and_missing_folders_do_not_abort_the_scan() {
    let base = temp_root("resilient");
    let root = base.join("root");
    let docs = base.join("docs");
    let missing = base.join("missing");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("good.txt"), "Still searchable").expect("good");
    std::fs::write(docs.join("broken.docx"), b"this is not a zip package").expect("broken");

    let config = test_config(vec![docs.display().to_string(), missing.display().to_string()]);
    let outcome = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert!(!outcome.cancelled);
    assert_eq!(outcome.index.documents.len(), 2, "the readable file is indexed");
    assert!(outcome.index.documents.iter().any(|document| document.file_name == "good.txt"));
    assert!(outcome.warnings.iter().any(|warning| warning.contains("broken.docx")));
    assert!(outcome.warnings.iter().any(|warning| warning.contains("missing")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn oversized_files_are_skipped_with_a_warning() {
    let base = temp_root("caps");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("small.txt"), "small file").expect("small");
    std::fs::write(docs.join("big.txt"), "x".repeat(1_200_000)).expect("big");
    let mut config = test_config(vec![docs.display().to_string()]);
    config.max_file_mb = 1;

    let outcome = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(outcome.index.documents.len(), 1);
    assert!(outcome.warnings.iter().any(|warning| warning.contains("big.txt")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn file_cap_truncates_the_scan_with_a_warning() {
    let base = temp_root("files-cap");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("one.txt"), "first file").expect("one");
    std::fs::write(docs.join("two.txt"), "second file").expect("two");
    let config = test_config(vec![docs.display().to_string()]);
    let mut request = scan_request();
    request.max_files = 1;
    let outcome = scan_folders(&root, &config, &request, &CancelToken::new());
    assert!(outcome.truncated);
    assert_eq!(outcome.index.documents.len(), 1);
    assert!(outcome.warnings.iter().any(|warning| warning.contains("Stopped after")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn cancelled_scan_leaves_the_index_untouched() {
    let base = temp_root("cancel");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("note.txt"), "Cancel me").expect("txt");
    let cancel = CancelToken::new();
    cancel.cancel();
    let config = test_config(vec![docs.display().to_string()]);
    let outcome = scan_folders(&root, &config, &scan_request(), &cancel);
    assert!(outcome.cancelled);
    assert!(!index_path(&root).exists(), "a partial index is never written");
    assert!(outcome.warnings.iter().any(|warning| warning.contains("cancelled")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn document_ids_are_safe_and_cache_paths_reject_traversal() {
    let id = document_id("C:/docs/report.pdf");
    assert_eq!(id.len(), 16);
    assert!(id.chars().all(|ch| ch.is_ascii_hexdigit()));
    let base = temp_root("traversal");
    assert!(document_text_path(&base, "../evil").is_err());
    assert!(document_text_path(&base, "not-hex").is_err());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn search_modes_exact_phrase_default_and_fuzzy() {
    let index = sample_index();

    let default_and = search_index(&index, &search_request("alpha beta"));
    assert_eq!(default_and.total, 1);
    assert_eq!(default_and.hits[0].file_name, "beta.md");
    assert!(default_and.hits[0].matched_terms.iter().any(|term| term == "alpha"));

    let exact =
        search_index(&index, &VaultSearchRequest { query: "rown fo".into(), exact: true, ..Default::default() });
    assert_eq!(exact.total, 1);
    assert_eq!(exact.hits[0].file_name, "alpha.txt");
    assert!(exact.hits[0].snippet.contains("<<rown fo>>"));

    let phrase =
        search_index(&index, &VaultSearchRequest { query: "quick brown".into(), phrase: true, ..Default::default() });
    assert_eq!(phrase.total, 1);
    assert_eq!(phrase.hits[0].file_name, "alpha.txt");

    let wrong_order =
        search_index(&index, &VaultSearchRequest { query: "fox brown".into(), phrase: true, ..Default::default() });
    assert_eq!(wrong_order.total, 0, "phrase requires adjacent words in order");

    let not_adjacent =
        search_index(&index, &VaultSearchRequest { query: "quick fox".into(), phrase: true, ..Default::default() });
    assert_eq!(not_adjacent.total, 0);

    let fuzzy = search_index(&index, &VaultSearchRequest { query: "colr".into(), fuzzy: true, ..Default::default() });
    assert_eq!(fuzzy.total, 1);
    assert_eq!(fuzzy.hits[0].file_name, "alpha.txt");
    assert!(fuzzy.hits[0].snippet.to_lowercase().contains("<<color>>"), "fuzzy highlights the matched word");

    let short_fuzzy =
        search_index(&index, &VaultSearchRequest { query: "cat".into(), fuzzy: true, ..Default::default() });
    assert_eq!(short_fuzzy.total, 0, "below the fuzzy word-length guard only substrings match");

    let headings = search_index(&index, &search_request("quick start"));
    assert_eq!(headings.total, 1);
    assert_eq!(headings.hits[0].file_name, "alpha.txt");

    let filename_only = search_index(&index, &search_request("gamma"));
    assert!(filename_only.total >= 1);
    assert!(filename_only.hits.iter().any(|hit| hit.file_name == "gamma.csv" && hit.match_label == "file name"));

    let empty = search_index(&index, &search_request("   "));
    assert_eq!(empty.total, 0);
}

#[test]
fn search_filters_snippets_and_paging() {
    let index = sample_index();

    let by_extension = search_index(
        &index,
        &VaultSearchRequest { query: "alpha".into(), extensions: vec![".MD".into()], ..Default::default() },
    );
    assert_eq!(by_extension.total, 1);
    assert_eq!(by_extension.hits[0].extension, "md");

    let in_folder = search_index(
        &index,
        &VaultSearchRequest { query: "alpha".into(), folder: Some("C:/vault".into()), ..Default::default() },
    );
    assert_eq!(in_folder.total, 2);
    let in_sub = search_index(
        &index,
        &VaultSearchRequest { query: "alpha".into(), folder: Some("C:/vault/sub".into()), ..Default::default() },
    );
    assert_eq!(in_sub.total, 1);
    assert_eq!(in_sub.hits[0].file_name, "beta.md");
    let boundary = search_index(
        &index,
        &VaultSearchRequest { query: "alpha".into(), folder: Some("C:/vau".into()), ..Default::default() },
    );
    assert_eq!(boundary.total, 0, "folder filters respect path boundaries");

    let after = search_index(
        &index,
        &VaultSearchRequest {
            query: "alpha".into(),
            modified_after: Some("2026-02-15T00:00:00Z".into()),
            ..Default::default()
        },
    );
    assert_eq!(after.total, 1);
    assert_eq!(after.hits[0].file_name, "gamma.csv");
    let before = search_index(
        &index,
        &VaultSearchRequest {
            query: "alpha".into(),
            modified_before: Some("2026-02-15T00:00:00Z".into()),
            ..Default::default()
        },
    );
    assert_eq!(before.total, 2);

    let paged = search_index(&index, &VaultSearchRequest { query: "alpha".into(), limit: 2, ..Default::default() });
    assert_eq!(paged.total, 3);
    assert_eq!(paged.hits.len(), 2);
    let offset =
        search_index(&index, &VaultSearchRequest { query: "alpha".into(), limit: 10, offset: 1, ..Default::default() });
    assert_eq!(offset.total, 3);
    assert_eq!(offset.hits.len(), 2);

    let labelled = search_index(&index, &search_request("value"));
    assert_eq!(labelled.total, 1);
    assert_eq!(labelled.hits[0].match_label, "Sheet1!A1:B2");
    assert!(labelled.hits[0].snippet.contains("<<value>>"));
}

#[test]
fn clear_removes_index_and_cache_but_keeps_config() {
    let base = temp_root("clear");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("note.txt"), "clear me").expect("txt");
    let config = test_config(vec![docs.display().to_string()]);
    save_config(&root, &config).expect("save config");
    scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert!(index_path(&root).exists());
    clear_vault_at(&root, false).expect("clear");
    assert!(!index_path(&root).exists());
    assert!(!docs_dir(&root).exists());
    assert_eq!(load_config(&root).folders.len(), 1, "folder selection is kept");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn clear_can_delete_imported_copies_when_asked() {
    let base = temp_root("clear-imports");
    let root = base.join("root");
    std::fs::create_dir_all(&root).expect("root");
    let imported = imported_dir(&root);
    std::fs::create_dir_all(&imported).expect("imported dir");
    std::fs::write(imported.join("copy.pdf"), b"%PDF-1.4").expect("copy");
    clear_vault_at(&root, false).expect("clear without imports");
    assert!(imported.exists(), "a plain clear keeps imported copies");
    clear_vault_at(&root, true).expect("clear with imports");
    assert!(!imported.exists(), "imported copies are deleted when asked");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn html_tags_are_stripped_for_indexing() {
    let stripped = strip_html_tags("<h1>Hello</h1><p>World &amp; friends</p>");
    assert!(stripped.contains("Hello"));
    assert!(stripped.contains("World"));
    assert!(!stripped.contains("<h1>"));
    assert!(!stripped.contains("</p>"));
}

// -----------------------------------------------------------------------
// Import (Android ingestion path)
// -----------------------------------------------------------------------

#[test]
fn import_copies_documents_and_dedupes_by_content_hash() {
    let base = temp_root("import");
    let root = base.join("root");
    let picks = base.join("picks");
    std::fs::create_dir_all(&picks).expect("picks dir");
    let report_source = picks.join("report.txt");
    std::fs::write(&report_source, "Harbour report: the lantern is green").expect("write report");
    // Same content, different name: must not create a second copy.
    let duplicate = picks.join("copy.txt");
    std::fs::write(&duplicate, "Harbour report: the lantern is green").expect("write duplicate");
    let notes = picks.join("notes.md");
    std::fs::write(&notes, "# Beta notes\n\nWidgets and jars").expect("write notes");

    let report = import_files(
        &root,
        &[report_source.display().to_string(), duplicate.display().to_string(), notes.display().to_string()],
    );
    assert_eq!(report.imported.len(), 2);
    assert_eq!(report.skipped.len(), 1);
    assert!(report.skipped[0].reason.contains("already imported"), "{:?}", report.skipped);
    for entry in &report.imported {
        assert!(entry.name.starts_with(&entry.sha256[..IMPORT_HASH_CHARS]));
        assert_eq!(entry.size, std::fs::metadata(&entry.path).expect("copy exists").len());
        let destination = Path::new(&entry.path);
        assert_eq!(destination.parent(), Some(imported_dir(&root).as_path()), "copy stays in the import dir");
        assert!(!entry.sha256.is_empty());
    }
    assert_eq!(std::fs::read_dir(imported_dir(&root)).expect("import dir").count(), 2, "no duplicate copies");

    // Re-importing the same pick is idempotent.
    let again = import_files(&root, &[report_source.display().to_string()]);
    assert!(again.imported.is_empty());
    assert_eq!(again.skipped.len(), 1);
    assert_eq!(std::fs::read_dir(imported_dir(&root)).expect("import dir").count(), 2);
    let _ = std::fs::remove_dir_all(&base);
}
