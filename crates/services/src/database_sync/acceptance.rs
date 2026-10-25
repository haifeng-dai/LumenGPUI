//! Isolated SQLite client acceptance. The remote CAS store is a test model,
//! not a substitute for validating a real MySQL server/transaction isolation.
use super::*;
use std::collections::HashMap;
use std::path::PathBuf;

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn client(root: &Root, name: &str) -> DatabaseSyncService {
    DatabaseSyncService::new(
        Arc::new(Database::new(root.0.join(name)).unwrap()),
        Arc::new(MySqlManager::new(models::DatabaseConfig {
            use_remote: false,
            host: "unconfigured.invalid".into(),
            port: 3306,
            database: "never_connected".into(),
            username: String::new(),
            password: String::new(),
            use_ssl: false,
        })),
        Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
        Arc::new(|| {}),
        Arc::new(|| {}),
    )
}

fn pull(client: &DatabaseSyncService, remote: &HashMap<String, RemoteRecord>) {
    client
        .apply_download(&remote.values().cloned().collect::<Vec<_>>())
        .unwrap();
}

fn publish(client: &DatabaseSyncService, remote: &mut HashMap<String, RemoteRecord>) {
    for candidate in client
        .upload_candidates()
        .unwrap()
        .into_iter()
        .filter(|r| r.entity == SyncEntityType::Tag)
    {
        let id = database::canonical_key(&candidate.key);
        let current = remote.get(&id).cloned();
        let outcome = if current.as_ref().map_or(0, |r| r.version)
            != i64::from(candidate.expected_remote_version)
        {
            database::VersionedWriteResult::VersionConflict {
                current_version: current.as_ref().map(|r| i32::try_from(r.version).unwrap()),
                remote_record: current,
            }
        } else {
            let version = candidate.expected_remote_version + 1;
            let mut payload = candidate.payload.value();
            payload["version"] = version.into();
            remote.insert(
                id,
                RemoteRecord {
                    entity_type: SyncEntityType::Tag,
                    version: i64::from(version),
                    payload,
                },
            );
            database::VersionedWriteResult::Applied { version }
        };
        apply_upload_outcome(&client.db, candidate, outcome).unwrap();
    }
}

#[test]
fn isolated_clients_reconcile_1025_random_records_conflict_restart_and_new_client() {
    let root =
        Root(std::env::temp_dir().join(format!("lumen-db-acceptance-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&root.0).unwrap();
    let a = client(&root, "client-a.db");
    let b = client(&root, "client-b.db");
    let ids: Vec<_> = (0..1025)
        .map(|_| uuid::Uuid::new_v4().to_string())
        .collect();
    let mut remote: HashMap<_, _> = ids.iter().map(|id| (id.clone(), RemoteRecord {
        entity_type: SyncEntityType::Tag, version: 1,
        payload: serde_json::json!({"id": id, "name":format!("tag-{id}"), "color":models::tag::DEFAULT_TAG_COLOR,"is_deleted":false,"version":1,"created_at":0,"updated_at":0}),
    })).collect();
    pull(&a, &remote);
    pull(&b, &remote);
    for id in &ids[..50] {
        a.db.update_tag_name(id, &format!("edited-a-{id}")).unwrap();
    }
    for id in &ids[50..100] {
        b.db.update_tag_name(id, &format!("edited-b-{id}")).unwrap();
    }
    publish(&a, &mut remote);
    pull(&b, &remote);
    publish(&b, &mut remote);
    pull(&a, &remote);
    assert!(
        a.db.collect_dirty_records()
            .unwrap()
            .into_iter()
            .all(|r| r.entity != SyncEntityType::Tag)
    );
    assert!(b.db.list_sync_conflicts().unwrap().is_empty());
    let id = &ids[0];
    a.db.update_tag_name(id, "competing-a").unwrap();
    b.db.update_tag_name(id, "competing-b").unwrap();
    publish(&a, &mut remote);
    publish(&b, &mut remote);
    assert_eq!(b.db.list_sync_conflicts().unwrap().len(), 1);
    drop(b);
    let b = client(&root, "client-b.db");
    assert_eq!(
        b.restore_status_from_persistent_conflicts().unwrap(),
        DatabaseSyncStatus::Conflict
    );
    let old = b.list_conflicts().unwrap().pop().unwrap();
    assert!(old.local_record.as_ref().unwrap().contains("competing-b"));
    b.db.update_tag_name(id, "new-edit-after-dialog").unwrap();
    assert_eq!(
        SyncError::from_error(&b.choose_remote(&old).unwrap_err()),
        SyncError::ConflictChanged
    );
    let fresh = b.list_conflicts().unwrap().pop().unwrap();
    b.keep_local_or_merged(&fresh).unwrap();
    publish(&b, &mut remote);
    pull(&a, &remote);
    // Confirmed tombstone propagates as a record, never by remote absence.
    a.db.delete_tag(&ids[1]).unwrap();
    publish(&a, &mut remote);
    pull(&b, &remote);
    let c = client(&root, "new-client.db");
    pull(&c, &remote);
    for device in [&a, &b, &c] {
        let rows = device.db.read_sync_snapshot().unwrap();
        let tags: HashMap<_, _> = rows
            .into_iter()
            .filter(|r| r.entity_type == SyncEntityType::Tag)
            .map(|r| (r.payload["id"].as_str().unwrap().to_owned(), r))
            .collect();
        assert_eq!(tags.len(), ids.len());
        for (id, expected) in &remote {
            assert_eq!(tags[id].payload["name"], expected.payload["name"]);
            let deleted = |value: &serde_json::Value| {
                value
                    .as_bool()
                    .unwrap_or_else(|| value.as_i64().unwrap() != 0)
            };
            assert_eq!(
                deleted(&tags[id].payload["is_deleted"]),
                deleted(&expected.payload["is_deleted"])
            );
        }
        assert!(device.db.list_sync_conflicts().unwrap().is_empty());
    }
}
