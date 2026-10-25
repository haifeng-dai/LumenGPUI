//! 数据库同步的版本与冲突裁决；不持有连接、不包含 SQL。

use anyhow::{Result, anyhow};
use database::{Database, LocalDirtyRecord, UploadConfirmation, VersionedWriteResult};
use models::sync::{DownloadAction, LocalRecordState, SyncConflict};

pub(super) fn decide_download(
    local: Option<LocalRecordState>,
    remote_version: i64,
) -> DownloadAction {
    let Some(local) = local else {
        return DownloadAction::Apply;
    };
    if remote_version < local.synced_version {
        DownloadAction::VersionRegression
    } else if remote_version == local.synced_version {
        DownloadAction::Skip
    } else if local.is_dirty {
        DownloadAction::Conflict
    } else {
        DownloadAction::Apply
    }
}

pub(super) enum UploadOne {
    Uploaded,
    Superseded,
    Conflict,
}

pub(super) fn apply_upload_outcome(
    db: &Database,
    record: LocalDirtyRecord,
    outcome: VersionedWriteResult,
) -> Result<UploadOne> {
    match outcome {
        VersionedWriteResult::Applied { version } => {
            match db.confirm_uploaded_snapshot(
                record.entity,
                &record.key,
                record.local_generation,
                record.expected_remote_version,
                version,
            )? {
                UploadConfirmation::Confirmed => Ok(UploadOne::Uploaded),
                UploadConfirmation::Superseded => Ok(UploadOne::Superseded),
                confirmation => Err(anyhow!("upload confirmation failed: {confirmation:?}")),
            }
        }
        VersionedWriteResult::VersionConflict {
            current_version,
            remote_record,
        } => {
            let remote_record = remote_record.ok_or(crate::sync::SyncError::RemoteRecordMissing)?;
            if current_version.map(i64::from) != Some(remote_record.version) {
                anyhow::bail!(crate::sync::SyncError::RemoteChanged);
            }
            db.save_sync_conflict(&SyncConflict {
                entity_type: record.entity.as_str().to_string(),
                entity_id: database::canonical_key(&record.key),
                local_record: serde_json::to_string(&record.payload.value())?,
                remote_record: remote_record.payload.to_string(),
                remote_version: remote_record.version,
                detected_at: chrono::Utc::now().timestamp(),
            })?;
            Ok(UploadOne::Conflict)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::{Database, RemoteRecord, SyncEntityKey, SyncEntityType};
    use serde_json::Value as JsonValue;

    fn tag_record(id: &str, version: i64, name: &str) -> RemoteRecord {
        RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version,
            payload: serde_json::json!({
                "id": id,
                "name": name,
                "color": "#3182ce",
                "is_deleted": false,
                "version": version,
                "created_at": 0,
                "updated_at": 0
            }),
        }
    }

    #[test]
    fn absent_remote_and_inconsistent_remote_snapshot_are_not_saved_as_conflicts() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        for (version, remote) in [
            (None, None),
            (Some(4), Some(tag_record(&tag.id, 5, "remote"))),
        ] {
            let local = db
                .collect_dirty_records()
                .unwrap()
                .into_iter()
                .find(|record| record.entity == SyncEntityType::Tag)
                .unwrap();
            let error = apply_upload_outcome(
                &db,
                local,
                VersionedWriteResult::VersionConflict {
                    current_version: version,
                    remote_record: remote,
                },
            )
            .err()
            .unwrap();
            assert!(matches!(
                crate::sync::SyncError::from_error(&error),
                crate::sync::SyncError::RemoteRecordMissing | crate::sync::SyncError::RemoteChanged
            ));
            assert!(db.list_sync_conflicts().unwrap().is_empty());
        }
    }

    #[test]
    fn atomic_download_dirty_local_is_preserved_with_real_conflict_snapshot() {
        let db = Database::new(":memory:").unwrap();

        let tag = db.create_tag("local-name", None).unwrap();
        db.set_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()), 1)
            .unwrap();
        let outcome = db
            .apply_remote_download_atomically(
                &[tag_record(&tag.id, 5, "remote-name")],
                decide_download,
            )
            .unwrap();
        assert_eq!(outcome.applied, 0);
        assert_eq!(outcome.conflicts, 1);
        assert_eq!(outcome.version_regressions, 0);
        let state = db
            .get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
            .unwrap();
        assert_eq!(state, Some((1, true)));
        let conflict = db.list_sync_conflicts().unwrap().pop().unwrap();
        assert_eq!(conflict.entity_type, "tags");
        assert_eq!(conflict.entity_id, tag.id);
        let local: JsonValue = serde_json::from_str(&conflict.local_record).unwrap();
        assert_eq!(local["name"], "local-name");
        assert_eq!(local["is_dirty"], true);
        assert_ne!(
            local.as_object().map(|m| m.contains_key("entity_key")),
            Some(true)
        );
        let remote: JsonValue = serde_json::from_str(&conflict.remote_record).unwrap();
        assert_eq!(remote["name"], "remote-name");
    }

    #[test]
    fn atomic_download_clean_remote_version_regression_is_not_applied() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local-name", None).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(tag.id.clone()),
            1,
            0,
            10,
        )
        .unwrap();
        let outcome = db
            .apply_remote_download_atomically(
                &[tag_record(&tag.id, 4, "older-remote")],
                decide_download,
            )
            .unwrap();
        assert_eq!(outcome.applied, 0);
        assert_eq!(outcome.conflicts, 0);
        assert_eq!(outcome.version_regressions, 1);
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((10, false))
        );
        let tags = db.get_all_tags_with_counts().unwrap();
        let name = tags
            .iter()
            .find(|(t, _)| t.id == tag.id)
            .map(|(t, _)| t.name.as_str())
            .unwrap();
        assert_eq!(name, "local-name");
        assert!(db.list_sync_conflicts().unwrap().is_empty());
    }

    #[test]
    fn atomic_download_clean_remote_newer_applies_and_advances_synced_version() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local-name", None).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(tag.id.clone()),
            1,
            0,
            2,
        )
        .unwrap();
        let outcome = db
            .apply_remote_download_atomically(
                &[tag_record(&tag.id, 7, "remote-name")],
                decide_download,
            )
            .unwrap();
        assert_eq!(outcome.applied, 1);
        assert_eq!(outcome.conflicts, 0);
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((7, false))
        );
        let tags = db.get_all_tags_with_counts().unwrap();
        let name = tags
            .iter()
            .find(|(t, _)| t.id == tag.id)
            .map(|(t, _)| t.name.as_str())
            .unwrap();
        assert_eq!(name, "remote-name");
    }

    #[test]
    fn atomic_download_invalid_batch_rolls_back_conflicts() {
        let db = Database::new(":memory:").unwrap();

        let tag = db.create_tag("local-name", None).unwrap();
        db.set_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()), 1)
            .unwrap();
        let good = tag_record(&tag.id, 5, "remote-name");
        let bad = RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version: 6,
            payload: serde_json::json!({"id": "other"}),
        };
        let result = db.apply_remote_download_atomically(&[good, bad], decide_download);
        assert!(result.is_err());
        assert!(db.list_sync_conflicts().unwrap().is_empty());
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((1, true))
        );
    }
}
