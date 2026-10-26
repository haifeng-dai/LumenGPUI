use super::MainApp;
use anyhow::Result;
use models::Attachment;
use std::collections::{HashMap, HashSet};

/// Local reference facts for identifying conflicted records; never used as write authorization.
#[derive(Default)]
pub struct SyncConflictReferences {
    pub literature_titles: HashMap<String, String>,
    pub attachments: HashMap<String, Attachment>,
}

impl MainApp {
    pub fn sync_conflict_references(
        &self,
        literature_ids: &[String],
        attachment_ids: &[String],
    ) -> Result<SyncConflictReferences> {
        let result = read_references(&self.db, literature_ids, attachment_ids);
        if let Err(error) = &result {
            log::error!(
                "Conflict reference read failed: {}",
                crate::sync::diagnostics::error_details(error)
            );
        }
        result
    }
}

fn read_references(
    db: &database::Database,
    literature_ids: &[String],
    attachment_ids: &[String],
) -> Result<SyncConflictReferences> {
    let mut references = SyncConflictReferences::default();
    let mut literature_ids: HashSet<_> = literature_ids.iter().cloned().collect();
    for id in attachment_ids.iter().collect::<HashSet<_>>() {
        if let Some(attachment) = db.get_attachment(id)? {
            literature_ids.insert(attachment.literature_id.clone());
            references.attachments.insert(id.clone(), attachment);
        }
    }
    for id in literature_ids {
        if let Some(literature) = db.get_literature(&id)? {
            references.literature_titles.insert(id, literature.title);
        }
    }
    Ok(references)
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{LiteratureType, create_attachment, create_literature};

    #[test]
    fn references_are_read_only_local_facts_and_missing_metadata_is_not_fabricated() {
        let db = database::Database::new(":memory:").unwrap();
        let mut literature = create_literature(
            uuid::Uuid::new_v4().to_string(),
            "Local title",
            LiteratureType::Article,
        );
        let id = uuid::Uuid::new_v4().to_string();
        literature.attachments.push(create_attachment(
            id.clone(),
            literature.id.clone(),
            String::new(),
            "Local.pdf".into(),
            123,
        ));
        db.insert_literature(&literature).unwrap();
        let before = db.read_sync_snapshot().unwrap();
        let facts = read_references(&db, &[], &[id.clone(), id.clone(), "missing".into()]).unwrap();
        assert_eq!(facts.attachments.len(), 1);
        assert_eq!(facts.attachments[&id].file_name, "Local.pdf");
        assert_eq!(facts.literature_titles[&literature.id], "Local title");
        assert_eq!(db.read_sync_snapshot().unwrap(), before);
    }

    #[test]
    fn reference_read_failure_is_returned_instead_of_an_empty_library() {
        let root = std::env::temp_dir().join(format!("lumen-review-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("test.db");
        let db = database::Database::new(&path).unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE attachments")
            .unwrap();
        assert!(read_references(&db, &[], &[uuid::Uuid::new_v4().to_string()]).is_err());
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }
}
