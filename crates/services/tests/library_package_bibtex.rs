use database::Database;
use models::{BibtexEditor, constructors::create_attachment};
use parser::BibTeXParser;
use services::library::{export_library, import_library};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(root: &Path) -> (PathBuf, models::Literature) {
    let attachments = root.join("source-attachments");
    fs::create_dir_all(&attachments).unwrap();
    let pdf = attachments.join("paper.pdf");
    fs::write(&pdf, b"isolated attachment").unwrap();
    let db = Database::new(":memory:").unwrap();
    let mut item = BibTeXParser::parse(r#"@inproceedings{source, title={Paper}, author={{Test Research Society} and Doe, Jane}, editor={{Test Society} and Smith, Jane}, booktitle={Proceedings of the 42nd Test Conference}, year={2025}, note={Keep}, customField={Custom}}"#).unwrap().remove(0);
    item.attachments.clear();
    db.insert_literature(&item).unwrap();
    let mut attachment = create_attachment(
        uuid::Uuid::new_v4().to_string(),
        item.id.clone(),
        pdf.to_string_lossy().into_owned(),
        "paper.pdf".into(),
        19,
    );
    attachment.is_main = true;
    db.insert_attachment(&attachment).unwrap();
    let other = BibTeXParser::parse(
        r#"@misc{without_publication, title={Standalone}, note={Independent}}"#,
    )
    .unwrap()
    .remove(0);
    db.insert_literature(&other).unwrap();
    let report = export_library(&db, &attachments, &root.join("packages")).unwrap();
    (
        PathBuf::from(report.dest_dir),
        db.get_literature(&item.id).unwrap().unwrap(),
    )
}

#[test]
fn v3_package_round_trips_bibtex_and_v2_remains_readable() {
    let root = std::env::temp_dir().join(format!("lumen-bibtex-package-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    let (package, original) = fixture(&root);
    let dest = Database::new(":memory:").unwrap();
    let mut person = models::create_literature("existing", "Existing");
    person
        .authors
        .push(models::create_author("Society", "Test Research"));
    dest.insert_literature(&person).unwrap();
    let attachments = root.join("imported-attachments");
    let first = import_library(&dest, &attachments, &package, "").unwrap();
    assert_eq!(first.imported_literature_ids.len(), 2);
    let saved = dest.get_literature(&original.id).unwrap().unwrap();
    assert_eq!(saved.bibtex_data, original.bibtex_data);
    assert_eq!(saved.authors.len(), 2);
    assert_eq!(saved.authors[0].last_name, "Test Research Society");
    assert!(saved.authors[0].first_name.is_empty());
    use parser::export::{BibTeXExporter, Exporter};
    assert!(
        BibTeXExporter
            .export_to_string(std::slice::from_ref(&saved), false)
            .unwrap()
            .contains("author = {{Test Research Society} and Doe, Jane}")
    );
    assert_eq!(saved.attachments.len(), 1);
    let data = saved.bibtex_data.as_ref().unwrap();
    assert!(
        matches!(&data.editors[0], BibtexEditor::Organization { name, .. } if name == "Test Society")
    );
    assert_eq!(
        data.source.as_ref().unwrap().original_booktitle.as_deref(),
        Some("Proceedings of the 42nd Test Conference")
    );
    assert_eq!(data.unknown_fields["customField"].value, "Custom");
    let standalone = dest
        .get_all_literatures()
        .unwrap()
        .into_iter()
        .find(|item| item.title == "Standalone")
        .unwrap();
    let publication = standalone.publication.as_ref().unwrap();
    assert!(publication.name.is_empty());
    assert_eq!(
        publication.publication_type,
        models::PublicationType::Journal
    );
    assert_eq!(
        standalone.bibtex_data.unwrap().fields["note"],
        "Independent"
    );
    let second = import_library(&dest, &attachments, &package, "").unwrap();
    assert_eq!(second.imported_literature_ids.len(), 2);
    assert!(
        second
            .imported_literature_ids
            .iter()
            .all(|id| !first.imported_literature_ids.contains(id))
    );
    assert_eq!(
        dest.get_literature(&original.id)
            .unwrap()
            .unwrap()
            .bibtex_data,
        original.bibtex_data
    );

    let manifest_path = package.join("MANIFEST.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["format_version"] = 2.into();
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let literature_path = package.join("library/literatures.json");
    let mut rows: serde_json::Value =
        serde_json::from_slice(&fs::read(&literature_path).unwrap()).unwrap();
    for row in rows.as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("bibtex_data");
    }
    fs::write(&literature_path, serde_json::to_vec(&rows).unwrap()).unwrap();
    let legacy = Database::new(":memory:").unwrap();
    let imported = import_library(&legacy, &root.join("legacy-attachments"), &package, "").unwrap();
    assert_eq!(imported.imported_literature_ids.len(), 2);
    let old = legacy.get_literature(&original.id).unwrap().unwrap();
    assert!(old.bibtex_data.as_ref().unwrap().source.is_none());
    assert_eq!(old.authors.len(), 2);
    import_library(&dest, &attachments, &package, "").unwrap();
    assert_eq!(
        dest.get_literature(&original.id)
            .unwrap()
            .unwrap()
            .bibtex_data,
        original.bibtex_data
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_data_and_failed_transaction_leave_no_imported_records_or_files() {
    let root = std::env::temp_dir().join(format!(
        "lumen-bibtex-package-failure-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&root).unwrap();
    let (package, _) = fixture(&root);
    let literature_path = package.join("library/literatures.json");
    let original = fs::read(&literature_path).unwrap();
    let mut rows: serde_json::Value = serde_json::from_slice(&original).unwrap();
    rows.as_array_mut().unwrap()[0]["bibtex_data"]["schema_version"] = 99.into();
    fs::write(&literature_path, serde_json::to_vec(&rows).unwrap()).unwrap();
    let db = Database::new(":memory:").unwrap();
    let attachments = root.join("invalid-attachments");
    assert!(import_library(&db, &attachments, &package, "").is_err());
    assert!(db.get_all_literatures().unwrap().is_empty());
    assert!(!attachments.exists());

    fs::write(&literature_path, original).unwrap();
    let db_path = root.join("failed.sqlite");
    let db = Database::new(&db_path).unwrap();
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute_batch("CREATE TRIGGER deny_import BEFORE INSERT ON literatures BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    let attachments = root.join("failed-attachments");
    assert!(import_library(&db, &attachments, &package, "").is_err());
    assert!(db.get_all_literatures().unwrap().is_empty());
    assert_eq!(fs::read_dir(&attachments).unwrap().count(), 0);
    drop(conn);
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn import_during_remote_setup_prevents_stale_replacement() {
    let root = std::env::temp_dir().join(format!(
        "lumen-bibtex-package-sync-{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&root).unwrap();
    let (package, original) = fixture(&root);
    let db = Database::new(":memory:").unwrap();
    let revision = db.begin_database_setup().unwrap();
    let imported = import_library(&db, &root.join("attachments"), &package, "").unwrap();
    assert!(!imported.imported_literature_ids.is_empty());
    assert!(
        db.replace_from_remote(&[], "isolated-target", revision)
            .is_err()
    );
    let saved = db.get_literature(&original.id).unwrap().unwrap();
    assert_eq!(saved.bibtex_data, original.bibtex_data);
    assert!(db.get_local_sync_state().unwrap().setup_pending);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn editing_one_conference_does_not_change_shared_publication_or_original_title() {
    use std::sync::Arc;
    let db = Arc::new(Database::new(":memory:").unwrap());
    let service = services::library::LiteratureService::new();
    let entries = BibTeXParser::parse(r#"
        @inproceedings{first, title={First}, booktitle={Proceedings of the 42nd Test Conference}, year={2025}}
        @inproceedings{second, title={Second}, booktitle={Proceedings of the 43rd Test Conference}, year={2026}}
    "#).unwrap();
    for item in &entries {
        service
            .save_literature(db.clone(), Arc::new(|| {}), item.clone())
            .unwrap();
    }
    let mut first = db.get_literature(&entries[0].id).unwrap().unwrap();
    let second = db.get_literature(&entries[1].id).unwrap().unwrap();
    assert_eq!(
        first.publication.as_ref().unwrap().id,
        second.publication.as_ref().unwrap().id
    );
    first.publication = Some(models::create_publication(
        "Different Conference",
        models::PublicationType::Conference,
    ));
    service
        .save_literature(db.clone(), Arc::new(|| {}), first.clone())
        .unwrap();
    let first = db.get_literature(&first.id).unwrap().unwrap();
    let second = db.get_literature(&second.id).unwrap().unwrap();
    assert_eq!(
        first.publication.as_ref().unwrap().name,
        "Different Conference"
    );
    assert_eq!(second.publication.as_ref().unwrap().name, "Test Conference");
    assert_eq!(
        first
            .bibtex_data
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .original_booktitle
            .as_deref(),
        Some("Proceedings of the 42nd Test Conference")
    );
}
