use super::*;

pub(super) fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfsak-vault-{label}-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

pub(super) fn test_config(folders: Vec<String>) -> VaultConfig {
    VaultConfig { folders, include_pdf: false, include_office: true, max_file_mb: 8, ..VaultConfig::default() }
}

#[test]
fn hybrid_index_is_persistent_and_ranks_with_bm25() {
    let root = temp_root("hybrid");
    let mut index = VaultIndex::default();
    index.documents.push(VaultDocument {
        id: "d1".into(),
        path: "C:/a.pdf".into(),
        file_name: "a.pdf".into(),
        extension: "pdf".into(),
        size: 1,
        modified: "2026-01-01".into(),
        title: String::new(),
        headings: Vec::new(),
        text: "vergi beyannamesi kdv hesaplama".into(),
        locations: Vec::new(),
        tags: Vec::new(),
        indexed_at: String::new(),
    });
    save_index(&root, &index).unwrap();
    let request = VaultSearchRequest { query: "vergi beyannamesi".into(), ..Default::default() };
    let response = hybrid_search_at(&root, &request, "test-model", None);
    assert_eq!(response.hits.len(), 1, "hits: {:?}", response.hits);
    assert_eq!(response.hits[0].document_id, "d1");
    assert_eq!(response.retrieval_mode.as_deref(), Some("keyword"));
    assert!(response.hits[0].snippet.contains("vergi"));

    // The index is written and reused: an unchanged vault is not re-indexed.
    let directory = VaultSearchIndex::directory(&root);
    let first = std::fs::read(directory.join("index.json")).expect("index written");
    let _ = hybrid_search_at(&root, &request, "test-model", None);
    let second = std::fs::read(directory.join("index.json")).expect("index still there");
    assert_eq!(first, second, "an unchanged vault must not be re-indexed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hybrid_search_preserves_locations_highlights_and_fuzzy_mode() {
    let root = temp_root("hybrid-loc");
    let index = sample_index();
    save_index(&root, &index).unwrap();

    let labelled = hybrid_search_at(&root, &search_request("value"), "test-model", None);
    assert_eq!(labelled.total, 1);
    assert_eq!(labelled.hits[0].match_label, "Sheet1!A1:B2");
    assert!(labelled.hits[0].snippet.contains("<<value>>"));

    let fuzzy = hybrid_search_at(
        &root,
        &VaultSearchRequest { query: "colr".into(), fuzzy: true, ..Default::default() },
        "test-model",
        None,
    );
    assert_eq!(fuzzy.total, 1);
    assert_eq!(fuzzy.hits[0].file_name, "alpha.txt");
    assert!(fuzzy.hits[0].snippet.to_lowercase().contains("<<color>>"));
    let _ = std::fs::remove_dir_all(&root);
}

pub(super) fn scan_request() -> VaultScanRequest {
    VaultScanRequest { folders: None, rescan: false, max_files: 0 }
}

fn document_with_extension<'a>(index: &'a VaultIndex, extension: &str) -> &'a VaultDocument {
    index.documents.iter().find(|document| document.extension == extension).expect("document with extension")
}

pub(super) fn search_request(query: &str) -> VaultSearchRequest {
    VaultSearchRequest { query: query.to_string(), ..Default::default() }
}

#[allow(clippy::too_many_arguments)]
fn sample_document(
    id: &str,
    path: &str,
    file_name: &str,
    extension: &str,
    size: u64,
    modified: &str,
    title: &str,
    headings: Vec<&str>,
    text: &str,
    locations: Vec<(&str, &str)>,
) -> VaultDocument {
    VaultDocument {
        id: id.to_string(),
        path: path.to_string(),
        file_name: file_name.to_string(),
        extension: extension.to_string(),
        size,
        modified: modified.to_string(),
        title: title.to_string(),
        headings: headings.into_iter().map(str::to_string).collect(),
        text: text.to_string(),
        locations: locations
            .into_iter()
            .map(|(label, text)| TextLocation { label: label.to_string(), text: text.to_string() })
            .collect(),
        tags: Vec::new(),
        indexed_at: "2026-04-01T00:00:00Z".into(),
    }
}

pub(super) fn sample_index() -> VaultIndex {
    VaultIndex {
        version: INDEX_VERSION,
        updated_at: "2026-04-01T00:00:00Z".into(),
        documents: vec![
            sample_document(
                "a1",
                "C:/vault/alpha.txt",
                "alpha.txt",
                "txt",
                120,
                "2026-01-02T00:00:00Z",
                "Alpha notes",
                vec!["Quick start"],
                "The quick brown fox jumps over the lazy dog. Color and colour.",
                vec![("paragraph 1", "The quick brown fox jumps over the lazy dog. Color and colour.")],
            ),
            sample_document(
                "b2",
                "C:/vault/sub/beta.md",
                "beta.md",
                "md",
                220,
                "2026-02-02T00:00:00Z",
                "Beta plan",
                Vec::new(),
                "Alpha beta gamma. Brown bear.",
                vec![("paragraph 1", "Alpha beta gamma."), ("paragraph 2", "Brown bear.")],
            ),
            sample_document(
                "c3",
                "C:/other/gamma.csv",
                "gamma.csv",
                "csv",
                90,
                "2026-03-02T00:00:00Z",
                "Gamma data",
                Vec::new(),
                "Sheet1!A1:B2\nname: alpha\nvalue: 42",
                vec![("Sheet1!A1:B2", "name: alpha\nvalue: 42")],
            ),
        ],
    }
}

#[test]
fn config_round_trip_and_recovery() {
    let base = temp_root("config");
    let config = VaultConfig {
        folders: vec!["C:/docs".into()],
        include_pdf: false,
        include_office: true,
        max_file_mb: 10,
        ..VaultConfig::default()
    };
    let saved = save_config(&base, &config).expect("save config");
    assert!(!saved.updated_at.is_empty(), "updatedAt is stamped");
    let loaded = load_config(&base);
    assert_eq!(loaded.folders, vec!["C:/docs".to_string()]);
    assert!(!loaded.include_pdf);
    assert_eq!(loaded.max_file_mb, 10);
    // Damaged config falls back to defaults instead of failing.
    std::fs::write(config_path(&base), b"{ not json").expect("damage config");
    assert!(load_config(&base).folders.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn scan_indexes_text_markdown_and_csv_with_locations() {
    let base = temp_root("scan");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    std::fs::write(docs.join("note.txt"), "Hello vault world\n\nSecond paragraph about jars").expect("txt");
    std::fs::write(docs.join("readme.md"), "# Title\n\nMarkdown body with widgets").expect("md");
    std::fs::write(docs.join("table.csv"), "name,qty\njar,3\nwidget,7").expect("csv");
    // Hidden files and folders are never indexed.
    std::fs::create_dir_all(docs.join(".hidden")).expect("hidden dir");
    std::fs::write(docs.join(".hidden").join("secret.txt"), "hidden secret").expect("hidden file");
    std::fs::write(docs.join(".hidden.txt"), "hidden secret").expect("hidden file 2");

    let config = test_config(vec![docs.display().to_string()]);
    let outcome = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(outcome.scanned, 3);
    assert_eq!(outcome.indexed, 3);
    assert_eq!(outcome.skipped, 0);
    assert_eq!(outcome.index.documents.len(), 3);
    assert!(
        !outcome.warnings.iter().any(|warning| warning.contains("could not")),
        "no extraction failures: {:?}",
        outcome.warnings
    );
    assert!(index_path(&root).exists(), "index is written");

    let txt = document_with_extension(&outcome.index, "txt");
    assert_eq!(txt.file_name, "note.txt");
    assert!(txt.text.contains("Hello vault"));
    assert!(!txt.locations.is_empty());
    assert_eq!(txt.locations[0].label, "paragraph 1");
    assert!(txt.locations.iter().any(|location| location.label == "paragraph 3"));

    let csv = document_with_extension(&outcome.index, "csv");
    assert!(csv.text.contains("widget"));
    assert_eq!(csv.locations.len(), 1);
    assert_eq!(csv.locations[0].label, "Sheet1!A1:B3");

    for document in &outcome.index.documents {
        let cache = document_text_path(&root, &document.id).expect("cache path");
        assert!(cache.exists(), "cache written for {}", document.extension);
    }
    let txt_text = read_document_text(&root, &txt.id).expect("read cache");
    assert!(txt_text.contains("Second paragraph"));

    let found = search_at(&root, &search_request("widgets"));
    assert_eq!(found.total, 1);
    assert_eq!(found.hits[0].extension, "md");
    assert!(found.hits[0].snippet.contains("<<widgets>>"));

    let csv_hit = search_at(&root, &search_request("jar"));
    assert!(csv_hit.hits.iter().any(|hit| hit.extension == "csv"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn incremental_rescan_skips_unchanged_and_reindexes_changes() {
    let base = temp_root("incremental");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    let txt_path = docs.join("note.txt");
    std::fs::write(&txt_path, "Hello vault world\n\nSecond paragraph about jars").expect("txt");
    std::fs::write(docs.join("readme.md"), "# Title\n\nMarkdown body with widgets").expect("md");
    let config = test_config(vec![docs.display().to_string()]);

    let first = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(first.indexed, 2);

    let second = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(second.indexed, 0);
    assert_eq!(second.skipped, 2);
    assert_eq!(second.index.documents.len(), 2);

    // A changed file is re-extracted even without a full rescan.
    std::fs::write(&txt_path, "Hello vault world\n\nSecond paragraph about jars and a much longer tail of words.")
        .expect("rewrite");
    let third = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(third.indexed, 1);
    assert_eq!(third.skipped, 1);
    assert!(document_with_extension(&third.index, "txt").text.contains("much longer tail"));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn deleted_files_are_removed_from_the_index() {
    let base = temp_root("deleted");
    let root = base.join("root");
    let docs = base.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir");
    let txt_path = docs.join("note.txt");
    let md_path = docs.join("readme.md");
    std::fs::write(&txt_path, "Keep me around").expect("txt");
    std::fs::write(&md_path, "Delete me soon").expect("md");
    let config = test_config(vec![docs.display().to_string()]);
    let first = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(first.index.documents.len(), 2);

    // Incremental scan notices the missing file.
    std::fs::remove_file(&md_path).expect("delete md");
    let second = scan_folders(&root, &config, &scan_request(), &CancelToken::new());
    assert_eq!(second.removed, 1);
    assert_eq!(second.index.documents.len(), 1);
    assert_eq!(document_with_extension(&second.index, "txt").file_name, "note.txt");

    // A full rescan removes everything that is gone.
    std::fs::remove_file(&txt_path).expect("delete txt");
    let mut request = scan_request();
    request.rescan = true;
    let third = scan_folders(&root, &config, &request, &CancelToken::new());
    assert_eq!(third.removed, 1);
    assert!(third.index.documents.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
