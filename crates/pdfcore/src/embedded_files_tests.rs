use super::*;

fn minimal_pdf() -> Document {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc
}

#[test]
fn embed_list_read_and_remove_attachments_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("base.pdf");
    let with_file = dir.path().join("with.pdf");
    let removed = dir.path().join("removed.pdf");
    let mut doc = minimal_pdf();
    doc.save(&input).unwrap();

    let payload = b"<Invoice><ID>INV-001</ID></Invoice>".to_vec();
    let listed = embed_file_path(
        &input,
        &with_file,
        &EmbedFileRequest {
            name: "fatura.xml".into(),
            mime_type: "text/xml".into(),
            description: "UBL-TR e-Fatura".into(),
            relationship: "Alternative".into(),
            data: payload.clone(),
        },
    )
    .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "fatura.xml");
    assert_eq!(listed[0].mime_type, "text/xml");
    assert_eq!(listed[0].relationship, "Alternative");
    assert_eq!(listed[0].size_bytes, payload.len() as u64);

    let read_back = read_embedded_file_path(&with_file, "fatura.xml", None).unwrap();
    assert_eq!(read_back, payload);

    let after_remove = remove_embedded_file_path(&with_file, &removed, "fatura.xml").unwrap();
    assert!(after_remove.is_empty());
    assert!(list_embedded_files_path(&removed, None).unwrap().is_empty());
}

#[test]
fn list_embedded_files_traverses_kids_name_tree() {
    let mut doc = minimal_pdf();
    let s1 = doc.add_object(Stream::new(
        dictionary! { "Type" => "EmbeddedFile", "Subtype" => Object::Name(b"application#2Fxml".to_vec()) },
        b"<a/>".to_vec(),
    ));
    let fs1 = doc.add_object(dictionary! {
        "Type" => "Filespec",
        "F" => Object::String(b"nested.xml".to_vec(), StringFormat::Literal),
        "AFRelationship" => "Data",
        "EF" => dictionary! { "F" => s1 },
    });
    let kid_id = doc.add_object(dictionary! {
        "Names" => vec![Object::String(b"nested.xml".to_vec(), StringFormat::Literal), Object::Reference(fs1)],
    });
    let tree_id = doc.add_object(dictionary! { "Kids" => vec![Object::Reference(kid_id)] });
    let cat_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
    doc.get_dictionary_mut(cat_id).unwrap().set("Names", dictionary! { "EmbeddedFiles" => tree_id });

    let items = list_embedded_files(&doc);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "nested.xml");
    assert_eq!(items[0].mime_type, "application/xml");
    assert_eq!(items[0].relationship, "Data");
    assert_eq!(read_embedded_file(&doc, "nested.xml").unwrap(), b"<a/>");
}
