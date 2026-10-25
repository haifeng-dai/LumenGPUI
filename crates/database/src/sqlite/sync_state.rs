use rusqlite::{OptionalExtension, Result, Transaction, params};
use serde_json::Value as JsonValue;

use super::Database;

const TARGET_KEY: &str = "database_sync_target";
const SETUP_PENDING_KEY: &str = "database_sync_setup_pending";
const LAST_SUMMARY_KEY: &str = "database_sync_last_summary";

pub use models::sync::{
    DatabaseSyncSummary, LocalSyncState, SyncConflict, SyncEntityKey, SyncEntityType,
    canonical_key, decode_relation_key,
};

impl Database {
    pub fn get_database_sync_summary(&self) -> Result<Option<DatabaseSyncSummary>> {
        self.with_conn(|conn| {
            let value = conn
                .query_row(
                    "SELECT value FROM sync_meta WHERE key = ?1",
                    [LAST_SUMMARY_KEY],
                    |row| row.get::<_, String>(0),
                )
                .optional()?;
            value
                .map(|json| serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery))
                .transpose()
        })
    }

    pub fn set_database_sync_summary(&self, summary: &DatabaseSyncSummary) -> Result<()> {
        let value = serde_json::to_string(summary).map_err(|_| rusqlite::Error::InvalidQuery)?;
        self.set_sync_meta(LAST_SUMMARY_KEY, &value)
    }

    /// 一次本地事务读取冲突与当前业务记录，供展示及条件确认。
    pub fn list_sync_conflict_confirmations(
        &self,
    ) -> Result<Vec<models::sync::SyncConflictConfirmation>> {
        self.with_transaction(|tx| {
            let mut stmt = tx.prepare("SELECT entity_type,entity_id,local_record,remote_record,remote_version,detected_at FROM sync_conflicts ORDER BY detected_at")?;
            let conflicts = stmt.query_map([], |row| Ok(SyncConflict {
                entity_type: row.get(0)?, entity_id: row.get(1)?, local_record: row.get(2)?,
                remote_record: row.get(3)?, remote_version: row.get(4)?, detected_at: row.get(5)?,
            }))?.collect::<Result<Vec<_>>>()?;
            conflicts.into_iter().map(|conflict| {
                let entity = parse_entity_type(&conflict.entity_type)?;
                let key = parse_entity_key(entity, &conflict.entity_id)?;
                let local_record = crate::sync_download::local_row_json_tx(tx, entity, &key)?;
                Ok(models::sync::SyncConflictConfirmation { conflict, local_record })
            }).collect()
        })
    }

    /// Resolve a persisted conflict by applying its remote record and removing
    /// the conflict in the same transaction. Entity/table and key mapping is
    /// intentionally closed over the known sync entity set.
    pub fn resolve_sync_conflict_remote(
        &self,
        expected: &models::sync::SyncConflictConfirmation,
    ) -> Result<bool> {
        let entity_type = expected.conflict.entity_type.as_str();
        let entity_id = expected.conflict.entity_id.as_str();
        let entity = parse_entity_type(entity_type)?;
        self.with_transaction(|tx| {
            if !conflict_confirmation_matches(tx, expected)? { return Ok(false); }
            let conflict = tx.query_row(
                "SELECT remote_record, remote_version FROM sync_conflicts WHERE entity_type = ?1 AND entity_id = ?2",
                params![entity_type, entity_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )?;
            let payload: JsonValue = serde_json::from_str(&conflict.0)
                .map_err(|_| rusqlite::Error::InvalidQuery)?;
            let record = crate::RemoteRecord { entity_type: entity, version: conflict.1, payload };
            let key = record.key().ok_or(rusqlite::Error::InvalidQuery)?;
            if record.canonical_key().as_deref() != Some(entity_id) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            crate::sync_download::apply_remote_records(tx, &[record])?;
            let changed = tx.execute(
                "DELETE FROM sync_conflicts WHERE entity_type = ?1 AND entity_id = ?2",
                params![entity_type, entity_id],
            )?;
            if changed != 1 || !self_key_exists(tx, entity, &key)? {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(true)
        })
    }

    /// Keep the local/manual result: retain business columns and dirty state,
    /// acknowledge the remote version, and remove the conflict atomically.
    pub fn resolve_sync_conflict_local(
        &self,
        expected: &models::sync::SyncConflictConfirmation,
    ) -> Result<bool> {
        let entity_type = expected.conflict.entity_type.as_str();
        let entity_id = expected.conflict.entity_id.as_str();
        let entity = parse_entity_type(entity_type)?;
        self.with_transaction(|tx| {
            if !conflict_confirmation_matches(tx, expected)? { return Ok(false); }
            let remote_version: i64 = tx.query_row(
                "SELECT remote_version FROM sync_conflicts WHERE entity_type = ?1 AND entity_id = ?2",
                params![entity_type, entity_id],
                |row| row.get(0),
            )?;
            let key = parse_entity_key(entity, entity_id)?;
            let changed = update_local_conflict_state(tx, entity, &key, remote_version)?;
            if changed != 1 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let deleted = tx.execute(
                "DELETE FROM sync_conflicts WHERE entity_type = ?1 AND entity_id = ?2",
                params![entity_type, entity_id],
            )?;
            if deleted != 1 { return Err(rusqlite::Error::InvalidQuery); }
            Ok(true)
        })
    }

    pub fn get_synced_version(
        &self,
        entity: SyncEntityType,
        key: &SyncEntityKey,
    ) -> Result<Option<i64>> {
        self.with_conn(|conn| match (entity, key) {
            (SyncEntityType::Literature, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM literatures WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Publication, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM publications WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Author, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM authors WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Folder, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM folders WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Tag, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM tags WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Attachment, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM attachments WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Feed, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM feeds WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::FeedItem, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM feed_items WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::Annotation, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM annotations WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::LiteratureNote, SyncEntityKey::Id(id)) => conn.query_row("SELECT synced_version FROM literature_notes WHERE id = ?1", [id], |r| r.get(0)).optional(),
            (SyncEntityType::LiteratureAuthor, SyncEntityKey::Relation { left, right }) => conn.query_row("SELECT synced_version FROM literature_authors WHERE literature_id = ?1 AND author_id = ?2", params![left, right], |r| r.get(0)).optional(),
            (SyncEntityType::LiteratureFolder, SyncEntityKey::Relation { left, right }) => conn.query_row("SELECT synced_version FROM literature_folders WHERE literature_id = ?1 AND folder_id = ?2", params![left, right], |r| r.get(0)).optional(),
            (SyncEntityType::LiteratureTag, SyncEntityKey::Relation { left, right }) => conn.query_row("SELECT synced_version FROM literature_tags WHERE literature_id = ?1 AND tag_id = ?2", params![left, right], |r| r.get(0)).optional(),
            (SyncEntityType::Citation, SyncEntityKey::Relation { left, right }) => conn.query_row("SELECT synced_version FROM literature_citations WHERE source_id = ?1 AND target_id = ?2", params![left, right], |r| r.get(0)).optional(),
            _ => Err(rusqlite::Error::InvalidQuery),
        })
    }

    pub fn set_synced_version(
        &self,
        entity: SyncEntityType,
        key: &SyncEntityKey,
        version: i64,
    ) -> Result<bool> {
        self.with_conn(|conn| {
            let changed = match (entity, key) {
                (SyncEntityType::Literature, SyncEntityKey::Id(id)) => conn.execute("UPDATE literatures SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Publication, SyncEntityKey::Id(id)) => conn.execute("UPDATE publications SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Author, SyncEntityKey::Id(id)) => conn.execute("UPDATE authors SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Folder, SyncEntityKey::Id(id)) => conn.execute("UPDATE folders SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Tag, SyncEntityKey::Id(id)) => conn.execute("UPDATE tags SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Attachment, SyncEntityKey::Id(id)) => conn.execute("UPDATE attachments SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Feed, SyncEntityKey::Id(id)) => conn.execute("UPDATE feeds SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::FeedItem, SyncEntityKey::Id(id)) => conn.execute("UPDATE feed_items SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::Annotation, SyncEntityKey::Id(id)) => conn.execute("UPDATE annotations SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::LiteratureNote, SyncEntityKey::Id(id)) => conn.execute("UPDATE literature_notes SET synced_version = ?1 WHERE id = ?2", params![version, id])?,
                (SyncEntityType::LiteratureAuthor, SyncEntityKey::Relation { left, right }) => conn.execute("UPDATE literature_authors SET synced_version = ?1 WHERE literature_id = ?2 AND author_id = ?3", params![version, left, right])?,
                (SyncEntityType::LiteratureFolder, SyncEntityKey::Relation { left, right }) => conn.execute("UPDATE literature_folders SET synced_version = ?1 WHERE literature_id = ?2 AND folder_id = ?3", params![version, left, right])?,
                (SyncEntityType::LiteratureTag, SyncEntityKey::Relation { left, right }) => conn.execute("UPDATE literature_tags SET synced_version = ?1 WHERE literature_id = ?2 AND tag_id = ?3", params![version, left, right])?,
                (SyncEntityType::Citation, SyncEntityKey::Relation { left, right }) => conn.execute("UPDATE literature_citations SET synced_version = ?1 WHERE source_id = ?2 AND target_id = ?3", params![version, left, right])?,
                _ => return Err(rusqlite::Error::InvalidQuery),
            };
            Ok(changed > 0)
        })
    }
    pub fn get_local_sync_state(&self) -> Result<LocalSyncState> {
        self.with_conn(|conn| {
            let get = |key: &str| {
                conn.query_row("SELECT value FROM sync_meta WHERE key = ?1", [key], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
            };
            Ok(LocalSyncState {
                target: get(TARGET_KEY)?,
                setup_pending: get(SETUP_PENDING_KEY)?.as_deref() == Some("1"),
            })
        })
    }

    /// Persist before an explicitly confirmed replacement. A crash or failure
    /// leaves normal synchronization blocked until the user chooses again.
    pub fn begin_database_setup(&self) -> Result<u64> {
        self.with_conn(|conn| {
            conn.execute("INSERT INTO sync_meta (key,value) VALUES (?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'", [SETUP_PENDING_KEY])?;
            Ok(conn.total_changes())
        })
    }

    /// Explicit remote clear invalidates the confirmed target and requires a
    /// fresh user choice; business data and attachment files are retained.
    pub fn reset_database_sync_state_after_remote_clear(&self) -> Result<()> {
        self.with_transaction(|tx| {
            tx.execute("DELETE FROM sync_meta WHERE key = ?1", [TARGET_KEY])?;
            tx.execute("INSERT INTO sync_meta (key,value) VALUES (?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'", [SETUP_PENDING_KEY])?;
            Ok(())
        })
    }

    pub fn save_sync_conflict(&self, conflict: &SyncConflict) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO sync_conflicts
                    (entity_type, entity_id, local_record, remote_record, remote_version, detected_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(entity_type, entity_id) DO UPDATE SET
                    local_record = excluded.local_record,
                    remote_record = excluded.remote_record,
                    remote_version = excluded.remote_version,
                    detected_at = excluded.detected_at",
                params![
                    conflict.entity_type,
                    conflict.entity_id,
                    conflict.local_record,
                    conflict.remote_record,
                    conflict.remote_version,
                    conflict.detected_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_sync_conflicts(&self) -> Result<Vec<SyncConflict>> {
        self.with_conn(|conn| {
            let mut statement = conn.prepare(
                "SELECT entity_type, entity_id, local_record, remote_record, remote_version, detected_at
                 FROM sync_conflicts ORDER BY detected_at, entity_type, entity_id",
            )?;
            statement
                .query_map([], |row| {
                    Ok(SyncConflict {
                        entity_type: row.get(0)?,
                        entity_id: row.get(1)?,
                        local_record: row.get(2)?,
                        remote_record: row.get(3)?,
                        remote_version: row.get(4)?,
                        detected_at: row.get(5)?,
                    })
                })?
                .collect()
        })
    }

    pub fn delete_sync_conflict(&self, entity_type: &str, entity_id: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM sync_conflicts WHERE entity_type = ?1 AND entity_id = ?2",
                params![entity_type, entity_id],
            )?;
            Ok(())
        })
    }
}

fn conflict_confirmation_matches(
    tx: &Transaction<'_>,
    expected: &models::sync::SyncConflictConfirmation,
) -> Result<bool> {
    let conflict = &expected.conflict;
    if expected.local_record.is_none() {
        return Ok(false);
    }
    let current: Option<(String,String,i64)> = tx.query_row(
        "SELECT local_record,remote_record,remote_version FROM sync_conflicts WHERE entity_type=?1 AND entity_id=?2",
        params![conflict.entity_type, conflict.entity_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional()?;
    if current
        != Some((
            conflict.local_record.clone(),
            conflict.remote_record.clone(),
            conflict.remote_version,
        ))
    {
        return Ok(false);
    }
    let entity = parse_entity_type(&conflict.entity_type)?;
    let key = parse_entity_key(entity, &conflict.entity_id)?;
    Ok(crate::sync_download::local_row_json_tx(tx, entity, &key)? == expected.local_record)
}

fn parse_entity_type(value: &str) -> Result<SyncEntityType> {
    match value {
        "literatures" => Ok(SyncEntityType::Literature),
        "publications" => Ok(SyncEntityType::Publication),
        "authors" => Ok(SyncEntityType::Author),
        "literature_authors" => Ok(SyncEntityType::LiteratureAuthor),
        "folders" => Ok(SyncEntityType::Folder),
        "literature_folders" => Ok(SyncEntityType::LiteratureFolder),
        "tags" => Ok(SyncEntityType::Tag),
        "literature_tags" => Ok(SyncEntityType::LiteratureTag),
        "attachments" => Ok(SyncEntityType::Attachment),
        "feeds" => Ok(SyncEntityType::Feed),
        "feed_items" => Ok(SyncEntityType::FeedItem),
        "literature_citations" => Ok(SyncEntityType::Citation),
        "annotations" => Ok(SyncEntityType::Annotation),
        "literature_notes" => Ok(SyncEntityType::LiteratureNote),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

fn parse_entity_key(entity: SyncEntityType, value: &str) -> Result<SyncEntityKey> {
    if matches!(
        entity,
        SyncEntityType::LiteratureAuthor
            | SyncEntityType::LiteratureFolder
            | SyncEntityType::LiteratureTag
            | SyncEntityType::Citation
    ) {
        let (left, right) =
            decode_relation_key(value).map_err(|_| rusqlite::Error::InvalidQuery)?;
        Ok(SyncEntityKey::Relation { left, right })
    } else if value.is_empty() {
        Err(rusqlite::Error::InvalidQuery)
    } else {
        Ok(SyncEntityKey::Id(value.to_string()))
    }
}

fn self_key_exists(
    tx: &Transaction<'_>,
    entity: SyncEntityType,
    key: &SyncEntityKey,
) -> Result<bool> {
    let (table, where_sql, values) = key_sql(entity, key, 0)?;
    let sql = format!("SELECT 1 FROM {table} WHERE {where_sql} LIMIT 1");
    Ok(tx
        .query_row(&sql, rusqlite::params_from_iter(values.iter()), |_| Ok(()))
        .optional()?
        .is_some())
}

fn update_local_conflict_state(
    tx: &Transaction<'_>,
    entity: SyncEntityType,
    key: &SyncEntityKey,
    version: i64,
) -> Result<usize> {
    let (table, where_sql, values) = key_sql(entity, key, 1)?;
    let sql = format!("UPDATE {table} SET is_dirty = 1, synced_version = ?1 WHERE {where_sql}");
    let mut bind = vec![rusqlite::types::Value::Integer(version)];
    bind.extend(values);
    tx.execute(&sql, rusqlite::params_from_iter(bind))
}

fn key_sql(
    entity: SyncEntityType,
    key: &SyncEntityKey,
    offset: usize,
) -> Result<(&'static str, String, Vec<rusqlite::types::Value>)> {
    let (table, names) = match (entity, key) {
        (SyncEntityType::Literature, SyncEntityKey::Id(_)) => ("literatures", vec!["id"]),
        (SyncEntityType::Publication, SyncEntityKey::Id(_)) => ("publications", vec!["id"]),
        (SyncEntityType::Author, SyncEntityKey::Id(_)) => ("authors", vec!["id"]),
        (SyncEntityType::Folder, SyncEntityKey::Id(_)) => ("folders", vec!["id"]),
        (SyncEntityType::Tag, SyncEntityKey::Id(_)) => ("tags", vec!["id"]),
        (SyncEntityType::Attachment, SyncEntityKey::Id(_)) => ("attachments", vec!["id"]),
        (SyncEntityType::Feed, SyncEntityKey::Id(_)) => ("feeds", vec!["id"]),
        (SyncEntityType::FeedItem, SyncEntityKey::Id(_)) => ("feed_items", vec!["id"]),
        (SyncEntityType::Annotation, SyncEntityKey::Id(_)) => ("annotations", vec!["id"]),
        (SyncEntityType::LiteratureNote, SyncEntityKey::Id(_)) => ("literature_notes", vec!["id"]),
        (SyncEntityType::LiteratureAuthor, SyncEntityKey::Relation { .. }) => {
            ("literature_authors", vec!["literature_id", "author_id"])
        }
        (SyncEntityType::LiteratureFolder, SyncEntityKey::Relation { .. }) => {
            ("literature_folders", vec!["literature_id", "folder_id"])
        }
        (SyncEntityType::LiteratureTag, SyncEntityKey::Relation { .. }) => {
            ("literature_tags", vec!["literature_id", "tag_id"])
        }
        (SyncEntityType::Citation, SyncEntityKey::Relation { .. }) => {
            ("literature_citations", vec!["source_id", "target_id"])
        }
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let values = match key {
        SyncEntityKey::Id(v) => vec![rusqlite::types::Value::Text(v.clone())],
        SyncEntityKey::Relation { left, right } => vec![
            rusqlite::types::Value::Text(left.clone()),
            rusqlite::types::Value::Text(right.clone()),
        ],
    };
    let where_sql = names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{n} = ?{}", i + offset + 1))
        .collect::<Vec<_>>()
        .join(" AND ");
    Ok((table, where_sql, values))
}

#[cfg(test)]
mod tests {
    use super::{LocalSyncState, SyncConflict};
    use crate::{Database, SyncEntityKey, SyncEntityType, canonical_key, decode_relation_key};

    fn confirmation_fixture() -> (Database, models::sync::SyncConflictConfirmation) {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("original", None).unwrap();
        db.save_sync_conflict(&SyncConflict {
            entity_type: "tags".into(), entity_id: tag.id.clone(), local_record: "{}".into(),
            remote_record: serde_json::json!({"id":tag.id,"name":"remote","color":null,"is_deleted":false,"version":8,"created_at":0,"updated_at":0}).to_string(),
            remote_version: 8, detected_at: 1,
        }).unwrap();
        let expected = db
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        (db, expected)
    }

    #[test]
    fn conflict_display_reads_current_local_and_old_confirmation_rejects_edits() {
        let (db, expected) = confirmation_fixture();
        assert!(expected.local_record.as_ref().unwrap().contains("original"));
        let id = &expected.conflict.entity_id;
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE tags SET name='new edit', version=version+1 WHERE id=?1",
                [id],
            )
        })
        .unwrap();
        assert!(!db.resolve_sync_conflict_remote(&expected).unwrap());
        assert!(!db.resolve_sync_conflict_local(&expected).unwrap());
        assert_eq!(db.list_sync_conflicts().unwrap().len(), 1);
        let fresh = db
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(fresh.local_record.as_ref().unwrap().contains("new edit"));
        assert!(db.resolve_sync_conflict_local(&fresh).unwrap());
        assert!(db.list_sync_conflicts().unwrap().is_empty());
        let name: String = db
            .with_conn(|conn| {
                conn.query_row("SELECT name FROM tags WHERE id=?1", [id], |row| row.get(0))
            })
            .unwrap();
        assert_eq!(name, "new edit");
    }

    #[test]
    fn changed_conflict_cannot_be_applied_by_old_confirmation() {
        let (db, expected) = confirmation_fixture();
        let mut changed = expected.conflict.clone();
        changed.remote_version = 9;
        let mut payload: serde_json::Value = serde_json::from_str(&changed.remote_record).unwrap();
        payload["name"] = "new remote".into();
        payload["version"] = 9.into();
        changed.remote_record = payload.to_string();
        db.save_sync_conflict(&changed).unwrap();
        assert!(!db.resolve_sync_conflict_remote(&expected).unwrap());
        assert!(!db.resolve_sync_conflict_local(&expected).unwrap());
        assert_eq!(db.list_sync_conflicts().unwrap(), vec![changed]);
        let fresh = db
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(db.resolve_sync_conflict_remote(&fresh).unwrap());
        assert!(!db.resolve_sync_conflict_remote(&fresh).unwrap());
    }

    #[test]
    fn missing_local_record_is_visible_but_not_resolvable() {
        let (db, expected) = confirmation_fixture();
        db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM tags WHERE id=?1",
                [&expected.conflict.entity_id],
            )
        })
        .unwrap();
        let fresh = db
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(fresh.local_record.is_none());
        assert!(!db.resolve_sync_conflict_remote(&expected).unwrap());
        assert!(!db.resolve_sync_conflict_remote(&fresh).unwrap());
        assert!(!db.resolve_sync_conflict_local(&fresh).unwrap());
        assert_eq!(db.list_sync_conflicts().unwrap().len(), 1);
    }

    #[test]
    fn local_sync_state_and_conflicts_are_persistent() {
        let db = Database::new(":memory:").unwrap();
        assert_eq!(
            db.get_local_sync_state().unwrap(),
            LocalSyncState::default()
        );

        db.set_sync_meta("database_sync_target", "target-a")
            .unwrap();

        assert_eq!(
            db.get_local_sync_state().unwrap(),
            LocalSyncState {
                target: Some("target-a".to_string()),

                setup_pending: false,
            }
        );

        let conflict = SyncConflict {
            entity_type: "literature".to_string(),
            entity_id: "item-1".to_string(),
            local_record: r#"{\"title\":\"local\"}"#.to_string(),
            remote_record: r#"{\"title\":\"remote\"}"#.to_string(),
            remote_version: 7,
            detected_at: 123,
        };
        db.save_sync_conflict(&conflict).unwrap();
        assert_eq!(db.list_sync_conflicts().unwrap(), vec![conflict]);

        db.delete_sync_conflict("literature", "item-1").unwrap();
        assert!(db.list_sync_conflicts().unwrap().is_empty());
    }

    #[test]
    fn synced_version_reads_and_writes_single_and_composite_keys() {
        let db = Database::new(":memory:").unwrap();
        db.with_conn(|conn| {
            conn.execute("INSERT INTO literature_authors (literature_id, author_id, sort_order, is_deleted, version, synced_version) VALUES ('l', 'a', 0, 0, 1, 3)", [])?;
            Ok(())
        }).unwrap();
        let key = SyncEntityKey::Relation {
            left: "l".into(),
            right: "a".into(),
        };
        assert_eq!(
            db.get_synced_version(SyncEntityType::LiteratureAuthor, &key)
                .unwrap(),
            Some(3)
        );
        assert!(
            db.set_synced_version(SyncEntityType::LiteratureAuthor, &key, 8)
                .unwrap()
        );
        assert_eq!(
            db.get_synced_version(SyncEntityType::LiteratureAuthor, &key)
                .unwrap(),
            Some(8)
        );
        assert_eq!(
            db.get_synced_version(
                SyncEntityType::Literature,
                &SyncEntityKey::Id("missing".into())
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn choosing_remote_delete_marks_record_deleted_and_removes_conflict() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        let remote = serde_json::json!({
            "id": tag.id.clone(), "name": "remote", "color": null,
            "is_deleted": true, "version": 8, "created_at": 0, "updated_at": 0
        });
        db.save_sync_conflict(&SyncConflict {
            entity_type: "tags".into(),
            entity_id: tag.id.clone(),
            local_record: "{}".into(),
            remote_record: remote.to_string(),
            remote_version: 8,
            detected_at: 1,
        })
        .unwrap();
        assert!(
            db.resolve_sync_conflict_remote(
                &db.list_sync_conflict_confirmations()
                    .unwrap()
                    .into_iter()
                    .find(|entry| entry.conflict.entity_id == tag.id)
                    .unwrap()
            )
            .unwrap()
        );
        let state = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT is_deleted, is_dirty, version FROM tags WHERE id = ?1",
                    [&tag.id],
                    |row| {
                        Ok((
                            row.get::<_, bool>(0)?,
                            row.get::<_, bool>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    },
                )
            })
            .unwrap();
        assert_eq!(state, (true, false, 8));
        assert_eq!(
            db.get_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some(8)
        );
        assert!(db.list_sync_conflicts().unwrap().is_empty());
    }

    #[test]
    fn keeping_local_updates_sync_version_and_removes_conflict_atomically() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        db.save_sync_conflict(&SyncConflict {
            entity_type: "tags".into(),
            entity_id: tag.id.clone(),
            local_record: "{}".into(),
            remote_record: "{}".into(),
            remote_version: 9,
            detected_at: 1,
        })
        .unwrap();
        assert!(
            db.resolve_sync_conflict_local(
                &db.list_sync_conflict_confirmations()
                    .unwrap()
                    .into_iter()
                    .find(|entry| entry.conflict.entity_id == tag.id)
                    .unwrap()
            )
            .unwrap()
        );
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((9, true))
        );
        assert_eq!(
            db.get_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some(9)
        );
        assert_eq!(
            db.get_all_tags_with_counts()
                .unwrap()
                .into_iter()
                .find(|(value, _)| value.id == tag.id)
                .unwrap()
                .0
                .name,
            "local"
        );
        assert!(db.list_sync_conflicts().unwrap().is_empty());
    }

    #[test]
    fn choosing_remote_rejects_composite_key_mismatch_without_deleting_conflict() {
        let db = Database::new(":memory:").unwrap();
        db.with_conn(|conn| {
            conn.execute("INSERT INTO literature_authors (literature_id, author_id, sort_order, is_deleted, version, synced_version) VALUES ('l', 'a', 0, 0, 1, 1)", [])?;
            Ok(())
        }).unwrap();
        let remote = serde_json::json!({"literature_id":"l","author_id":"a","sort_order":1,"is_deleted":true,"version":4,"updated_at":0});
        db.save_sync_conflict(&SyncConflict {
            entity_type: "literature_authors".into(),
            entity_id: canonical_key(&SyncEntityKey::Relation {
                left: "l".into(),
                right: "other".into(),
            }),
            local_record: "{}".into(),
            remote_record: remote.to_string(),
            remote_version: 4,
            detected_at: 1,
        })
        .unwrap();
        let expected = db
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(expected.local_record.is_none());
        assert!(!db.resolve_sync_conflict_remote(&expected).unwrap());
        assert_eq!(db.list_sync_conflicts().unwrap().len(), 1);
    }

    #[test]
    fn relation_key_is_reversible_and_delimiter_safe() {
        let key = SyncEntityKey::Relation {
            left: "left;含冒号-aaaaaaaaaaaaaaaaaaaaaaaa".into(),
            right: "right;含冒号-bbbbbbbbbbbbbbbbbbbbbbbb".into(),
        };
        let encoded = canonical_key(&key);
        assert!(encoded.len() > 64);
        assert_eq!(
            decode_relation_key(&encoded).unwrap(),
            (
                "left;含冒号-aaaaaaaaaaaaaaaaaaaaaaaa".into(),
                "right;含冒号-bbbbbbbbbbbbbbbbbbbbbbbb".into()
            )
        );
    }
}
