use super::MainApp;
use anyhow::{Result, ensure};
use models::Literature;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteratureMergeStage {
    Check,
    Attachments,
    Metadata,
    Relations,
    RetireSource,
    Reload,
    Interrupted,
    Busy,
}

#[derive(Clone, Copy, Debug)]
pub struct LiteratureMergeFailure {
    pub stage: LiteratureMergeStage,
    /// Existing operations are not one transaction; a failing operation may have written data.
    pub may_have_changes: bool,
}

impl MainApp {
    pub fn literature_for_review(&self, id: &str) -> Result<Literature> {
        review_record(&self.db, id)
    }

    /// Called only after explicit pair/attachment confirmation. Reuses the existing domain operations.
    pub fn merge_duplicate_literature(
        &self,
        expected_master: &Literature,
        expected_source: &Literature,
        mut merged: Literature,
        keep: &HashSet<String>,
    ) -> std::result::Result<Literature, LiteratureMergeFailure> {
        let _guard = self
            .duplicate_merge_lock
            .try_lock()
            .map_err(|error| match error {
                std::sync::TryLockError::WouldBlock => LiteratureMergeFailure {
                    stage: LiteratureMergeStage::Busy,
                    may_have_changes: false,
                },
                std::sync::TryLockError::Poisoned(_) => LiteratureMergeFailure {
                    stage: LiteratureMergeStage::Interrupted,
                    may_have_changes: true,
                },
            })?;
        let mut stage = LiteratureMergeStage::Check;
        let mut may_have_changes = false;
        let result = (|| -> Result<Literature> {
            validate_pair(&self.db, expected_master, expected_source, &merged, keep)?;
            let attachments = expected_master
                .attachments
                .iter()
                .chain(&expected_source.attachments)
                .filter(|attachment| !attachment.is_deleted)
                .collect::<Vec<_>>();
            stage = LiteratureMergeStage::Attachments;
            for attachment in attachments.iter().filter(|a| !keep.contains(&a.id)) {
                may_have_changes = true;
                self.delete_attachment_file(&attachment.id)?;
            }
            // Do not reinsert attachments explicitly deleted above through the metadata snapshot.
            merged.attachments.retain(|a| keep.contains(&a.id));
            stage = LiteratureMergeStage::Metadata;
            may_have_changes = true;
            // Field confirmation does not authorize renaming retained files. Reuse the normal
            // persistence service without update_literature's automatic file renaming side effect.
            merged.updated_at = chrono::Local::now().timestamp();
            self.literature_service.save_literature(
                self.db.clone(),
                self.data_changed_notify(),
                merged,
            )?;
            stage = LiteratureMergeStage::Relations;
            self.merge_literature_relations(&expected_source.id, &expected_master.id)?;
            stage = LiteratureMergeStage::RetireSource;
            // The confirmation authorizes moving the duplicate to trash, never a smart-delete
            // operation that would escalate to permanent deletion if it was already moved there.
            ensure!(
                self.db.get_literature(&expected_source.id)?.is_some(),
                "Merge source disappeared"
            );
            self.literature_service.set_literature_folders(
                &self.db,
                &expected_source.id,
                vec![models::ids::FOLDER_TRASH.to_string()],
            )?;
            self.notify_data_changed();
            stage = LiteratureMergeStage::Reload;
            self.literature_for_review(&expected_master.id)
        })();
        result.map_err(|error| {
            log::error!("Duplicate merge failed at {stage:?}, may_have_changes={may_have_changes}: {error:#}");
            self.notify_data_changed();
            LiteratureMergeFailure { stage, may_have_changes }
        })
    }
}

fn review_record(db: &database::Database, id: &str) -> Result<Literature> {
    let lit = db
        .get_literature(id)?
        .ok_or_else(|| anyhow::anyhow!("Review literature missing: {id}"))?;
    ensure!(
        !lit.is_deleted
            && !lit
                .folder_ids
                .iter()
                .any(|id| id == models::ids::FOLDER_TRASH),
        "Review literature is deleted or in trash: {id}"
    );
    Ok(lit)
}

fn validate_pair(
    db: &database::Database,
    master: &Literature,
    source: &Literature,
    merged: &Literature,
    keep: &HashSet<String>,
) -> Result<()> {
    ensure!(
        master.id != source.id && merged.id == master.id && !merged.is_deleted,
        "Invalid duplicate merge identities"
    );
    if let Some(data) = merged.bibtex_data.as_ref() {
        data.validate()
            .map_err(|message| anyhow::anyhow!("Invalid merged BibTeX data: {message}"))?;
        ensure!(
            data.legacy_projection() == merged.literature_type,
            "Merged literature type disagrees with its BibTeX type"
        );
    }
    ensure!(
        review_record(db, &master.id)? == *master && review_record(db, &source.id)? == *source,
        "Duplicate records changed after review"
    );
    ensure!(
        keep.iter().all(|id| master
            .attachments
            .iter()
            .chain(&source.attachments)
            .any(|a| !a.is_deleted && &a.id == id)),
        "Unknown attachment selection"
    );
    // The selected UUIDs cannot authorize removing a file still referenced elsewhere.
    let omitted = master
        .attachments
        .iter()
        .chain(&source.attachments)
        .filter(|a| !a.is_deleted && !keep.contains(&a.id))
        .collect::<Vec<_>>();
    if !omitted.is_empty() {
        let remaining = db
            .get_all_attachments_include_deleted()?
            .into_iter()
            .filter(|a| !a.is_deleted && !omitted.iter().any(|removed| removed.id == a.id))
            .collect::<Vec<_>>();
        for removed in omitted {
            if removed.file_path.is_empty() {
                continue;
            }
            let path = std::path::Path::new(&removed.file_path);
            if !path.try_exists()? {
                continue;
            }
            let canonical = path.canonicalize()?;
            for kept in remaining.iter().filter(|a| !a.file_path.is_empty()) {
                let kept_path = std::path::Path::new(&kept.file_path);
                ensure!(
                    !kept_path.try_exists()? || kept_path.canonicalize()? != canonical,
                    "An omitted attachment shares a file with a retained attachment"
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{LiteratureType, constructors::create_literature};

    #[test]
    fn changed_or_trashed_pair_and_unknown_selections_are_rejected_without_writes() {
        let db = database::Database::new(":memory:").unwrap();
        let a = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "A",
            LiteratureType::Article,
        );
        let b = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "B",
            LiteratureType::Article,
        );
        db.insert_literature(&a).unwrap();
        db.insert_literature(&b).unwrap();
        let a = review_record(&db, &a.id).unwrap();
        let b = review_record(&db, &b.id).unwrap();
        assert!(validate_pair(&db, &a, &b, &a, &HashSet::new()).is_ok());
        let mut invalid = a.clone();
        invalid.bibtex_data.as_mut().unwrap().schema_version = 99;
        assert!(validate_pair(&db, &a, &b, &invalid, &HashSet::new()).is_err());
        assert!(validate_pair(&db, &a, &b, &a, &HashSet::from(["unknown".to_string()])).is_err());
        let mut changed_bibtex = b.clone();
        changed_bibtex
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "Changed after review".into());
        db.insert_literature(&changed_bibtex).unwrap();
        assert!(validate_pair(&db, &a, &b, &a, &HashSet::new()).is_err());
        let b = review_record(&db, &b.id).unwrap();
        let mut edited = b.clone();
        edited.title = "Edited after display".into();
        db.insert_literature(&edited).unwrap();
        assert!(validate_pair(&db, &a, &b, &a, &HashSet::new()).is_err());
        let b = review_record(&db, &b.id).unwrap();
        db.set_literature_folders(&b.id, &[models::ids::FOLDER_TRASH.to_string()])
            .unwrap();
        assert!(validate_pair(&db, &a, &b, &a, &HashSet::new()).is_err());
        assert_eq!(db.get_literature(&a.id).unwrap().unwrap(), a);
    }
    #[test]
    fn omitting_a_shared_local_file_is_rejected_and_preserves_the_bytes() {
        let root = std::env::temp_dir().join(format!("lumen-merge-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("shared.pdf");
        let bytes = uuid::Uuid::new_v4().as_bytes().to_vec();
        std::fs::write(&path, &bytes).unwrap();
        let db = database::Database::new(":memory:").unwrap();
        let mut a = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "A",
            LiteratureType::Article,
        );
        let mut b = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "B",
            LiteratureType::Article,
        );
        for lit in [&mut a, &mut b] {
            lit.attachments.push(models::create_attachment(
                uuid::Uuid::new_v4().to_string(),
                lit.id.clone(),
                path.to_string_lossy().to_string(),
                "shared.pdf".into(),
                bytes.len() as u64,
            ));
            db.insert_literature(lit).unwrap();
        }
        let a = review_record(&db, &a.id).unwrap();
        let b = review_record(&db, &b.id).unwrap();
        let keep = HashSet::from([a.attachments[0].id.clone()]);
        assert!(validate_pair(&db, &a, &b, &a, &keep).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(db.get_literature(&a.id).unwrap().unwrap(), a);
        assert_eq!(db.get_literature(&b.id).unwrap().unwrap(), b);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn merge_retains_selected_bibtex_metadata_and_both_attachments() {
        let root =
            std::env::temp_dir().join(format!("lumen-bibtex-merge-{}", uuid::Uuid::new_v4()));
        let mut config = crate::config::default_app_config();
        config.base_dir = root.join("config");
        config.attachment_path = root.join("attachments");
        config.database.use_remote = false;
        config.webdav.enabled = false;
        config.google_drive.enabled = false;
        let state = std::sync::Arc::new(database::state::LocalStateManager::new(
            config.base_dir.clone(),
        ));
        state.init().unwrap();
        let (app, _receiver) = MainApp::new(config, state, models::AppUiState::default());
        let mut master = parser::BibTeXParser::parse(r#"@inproceedings{master,title={Paper},author={Doe, Jane},booktitle={Proceedings of the Test Conference},year={2025}}"#).unwrap().remove(0);
        let mut source = parser::BibTeXParser::parse(r#"@inproceedings{source,title={Paper},author={Doe, Jane},editor={{Test Society}},booktitle={Proceedings of the 42nd Test Conference},year={2025},note={Selected note},custom={Extra}}"#).unwrap().remove(0);
        for (index, item) in [&mut master, &mut source].into_iter().enumerate() {
            let path = app
                .file_manager
                .get_attachments_dir()
                .join(format!("file-{index}.pdf"));
            std::fs::write(&path, format!("pdf-{index}")).unwrap();
            let mut attachment = models::create_attachment(
                uuid::Uuid::new_v4().to_string(),
                item.id.clone(),
                path.to_string_lossy().into_owned(),
                format!("file-{index}.pdf"),
                5,
            );
            attachment.is_main = index == 0;
            item.attachments.push(attachment);
            app.db.insert_literature(item).unwrap();
        }
        let master = app.literature_for_review(&master.id).unwrap();
        let source = app.literature_for_review(&source.id).unwrap();
        let keep = master
            .attachments
            .iter()
            .chain(&source.attachments)
            .map(|attachment| attachment.id.clone())
            .collect();
        let mut merged = master.clone();
        merged.bibtex_data = source.bibtex_data.clone();
        let result = app
            .merge_duplicate_literature(&master, &source, merged, &keep)
            .unwrap();
        let data = result.bibtex_data.as_ref().unwrap();
        assert_eq!(data.fields["note"], "Selected note");
        assert_eq!(data.unknown_fields["custom"].value, "Extra");
        assert_eq!(
            data.source.as_ref().unwrap().original_booktitle.as_deref(),
            Some("Proceedings of the 42nd Test Conference")
        );
        assert!(
            matches!(&data.editors[0], models::BibtexEditor::Organization { name, .. } if name == "Test Society")
        );
        assert_eq!(result.authors.len(), 1);
        assert_eq!(result.attachments.len(), 2);
        assert!(
            result
                .attachments
                .iter()
                .all(|attachment| std::path::Path::new(&attachment.file_path).is_file())
        );
        assert!(
            app.db
                .get_literature(&source.id)
                .unwrap()
                .unwrap()
                .folder_ids
                .contains(&models::ids::FOLDER_TRASH.to_string())
        );
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}
