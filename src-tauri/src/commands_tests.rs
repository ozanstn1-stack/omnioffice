use super::*;

#[test]
fn annotate_editable_request_defaults_keep_signatures_and_round_trips() {
    let request: AnnotateEditableRequest = serde_json::from_value(serde_json::json!({
        "input": "in.pdf",
        "output": { "path": "out.pdf", "overwrite": "replace" },
        "annotations": [{ "kind": "rect", "page": 1, "x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0 }],
        "password": null,
        "jobId": "job-1"
    }))
    .expect("wire shape");
    assert!(request.keep_signatures);
    assert_eq!(request.job_id.as_deref(), Some("job-1"));
    assert_eq!(request.annotations.len(), 1);
    assert_eq!(request.annotations[0].page, 1);

    let encoded = serde_json::to_value(&request).expect("serialize");
    assert_eq!(encoded["keepSignatures"], serde_json::json!(true));
    assert!(encoded.get("jobId").is_some());
    // `Annotation` is deliberately snake_case on the wire.
    assert!(encoded["annotations"][0].get("font_size_pt").is_some());
    assert!(encoded["annotations"][0].get("fontSizePt").is_none());
    let decoded: AnnotateEditableRequest = serde_json::from_value(encoded).expect("round trip");
    assert!(decoded.keep_signatures);
}

#[test]
fn annotate_editable_request_reads_explicit_keep_signatures() {
    let request: AnnotateEditableRequest = serde_json::from_value(serde_json::json!({
        "input": "in.pdf",
        "output": { "path": "out.pdf" },
        "annotations": [],
        "keepSignatures": false
    }))
    .expect("wire shape");
    assert!(!request.keep_signatures);
}

#[test]
fn edit_annotations_request_deserializes_flattened_actions() {
    let request: EditAnnotationsRequest = serde_json::from_value(serde_json::json!({
        "input": "in.pdf",
        "output": { "path": "out.pdf", "overwrite": "unique_name" },
        "password": null,
        "edits": [
            { "page": 3, "index": 1, "action": "move", "dx": 10.5, "dy": -4.0 },
            { "page": 1, "index": 0, "action": "delete" },
            { "page": 2, "index": 2, "action": "update", "text": "hi", "lineWidthPt": 1.5 }
        ]
    }))
    .expect("wire shape");
    assert_eq!(request.edits.len(), 3);
    match &request.edits[0].action {
        pdfcore::annotate::AnnotationAction::Move { dx, dy } => assert_eq!((*dx, *dy), (10.5, -4.0)),
        other => panic!("unexpected action: {other:?}"),
    }
    assert!(matches!(request.edits[1].action, pdfcore::annotate::AnnotationAction::Delete));
    match &request.edits[2].action {
        pdfcore::annotate::AnnotationAction::Update { text, line_width_pt, .. } => {
            assert_eq!(text.as_deref(), Some("hi"));
            assert_eq!(*line_width_pt, Some(1.5));
        }
        other => panic!("unexpected action: {other:?}"),
    }
}

#[test]
fn detect_redaction_matches_request_wire_shape() {
    let request: DetectRedactionMatchesRequest = serde_json::from_value(serde_json::json!({
        "path": "in.pdf",
        "keywords": ["secret", "iban"],
        "pattern": "\\d{4}",
        "caseSensitive": true,
        "pages": [1, 3],
        "auto": true,
        "password": null,
        "jobId": "job-9"
    }))
    .expect("wire shape");
    assert_eq!(request.keywords, vec!["secret", "iban"]);
    assert_eq!(request.case_sensitive, Some(true));
    assert_eq!(request.pages.as_deref(), Some(&[1u32, 3][..]));
    assert!(request.auto);
    assert_eq!(request.job_id.as_deref(), Some("job-9"));

    let request: DetectRedactionMatchesRequest = serde_json::from_value(serde_json::json!({
        "path": "in.pdf",
        "keywords": [],
        "pattern": null,
        "caseSensitive": false,
        "pages": null
    }))
    .expect("wire shape");
    assert!(request.pattern.is_none());
    assert_eq!(request.case_sensitive, Some(false));
    assert!(request.pages.is_none());
    assert!(!request.auto, "the built-in detector is opt-in");
}

#[test]
fn stamp_request_reads_camel_case_header_footer_and_defaults_keep_signatures() {
    let request: StampRequest = serde_json::from_value(serde_json::json!({
        "input": "in.pdf",
        "output": { "path": "out.pdf" },
        "headerFooter": {
            "headerLeft": "Draft",
            "headerCenter": "",
            "headerRight": "",
            "footerLeft": "",
            "footerCenter": "Page {page} of {pages}",
            "footerRight": "",
            "fontSizePt": 8.0,
            "color": "#334155",
            "marginPt": 24.0,
            "pages": [1, 2],
            "startNumber": 1,
            "countFromStart": true
        },
        "bates": {
            "prefix": "ABC-",
            "suffix": "",
            "start": 1,
            "digits": 6,
            "position": "bottomRight",
            "fontSizePt": 8.0,
            "color": "#334155",
            "marginPt": 24.0,
            "pages": []
        },
        "password": null,
        "jobId": "job-3"
    }))
    .expect("wire shape");
    assert!(request.keep_signatures);
    let header_footer = request.header_footer.as_ref().expect("headerFooter");
    assert_eq!(header_footer.font_size_pt, 8.0);
    assert_eq!(header_footer.start_number, 1);
    assert!(header_footer.count_from_start);
    assert_eq!(header_footer.footer_center, "Page {page} of {pages}");
    assert_eq!(request.bates.as_ref().expect("bates").prefix, "ABC-");

    let encoded = serde_json::to_value(&request).expect("serialize");
    assert!(encoded.get("keepSignatures").is_some());
    assert!(encoded.get("headerFooter").is_some());
}

#[test]
fn stamp_request_reads_explicit_keep_signatures() {
    let raw =
        r#"{"input":"in.pdf","output":{"path":"out.pdf"},"headerFooter":null,"bates":null,"keepSignatures":false}"#;
    let request: StampRequest = serde_json::from_str(raw).expect("wire shape");
    assert!(!request.keep_signatures && request.header_footer.is_none() && request.bates.is_none());
}

#[test]
fn nup_request_reads_camel_case_options() {
    let raw = r#"{"input":"in.pdf","output":{"path":"out.pdf","overwrite":"replace"},"options":{"perSheet":4,"booklet":true,"orientation":"landscape","pageSize":"a4","marginPt":18.0,"gutterPt":12.0,"border":true,"pages":[1,2,3,4]},"password":null,"jobId":"job-4"}"#;
    let request: NupRequest = serde_json::from_str(raw).expect("wire shape");
    assert_eq!(request.options.per_sheet, 4);
    assert!(request.options.booklet && request.options.border);
    assert_eq!(request.options.page_size, "a4");
    assert_eq!(request.job_id.as_deref(), Some("job-4"));
}

#[test]
fn set_outline_request_wire_shape() {
    let raw = r#"{"input":"in.pdf","output":{"path":"out.pdf"},"entries":[{"title":"Chapter 1","page":1,"depth":0},{"title":"Section 1.1","page":2,"depth":1}],"password":null,"jobId":"job-5"}"#;
    let request: SetOutlineRequest = serde_json::from_str(raw).expect("wire shape");
    assert_eq!(request.entries.len(), 2);
    assert_eq!(
        (request.entries[1].title.as_str(), request.entries[1].depth, request.entries[1].page),
        ("Section 1.1", 1, 2)
    );
}
