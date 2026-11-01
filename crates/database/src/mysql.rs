mod protection;
mod schema;
mod snapshot;
mod sync;

pub use sync::{
    RelationAuthor, RelationFolder, RelationTag, RemoteAnnotationPayload, SyncEntityPayload,
    VersionedWriteResult,
};

use anyhow::{Result, anyhow};
use log::{debug, info};
use models::DatabaseConfig;
pub use models::SyncEntityType;
use mysql_async::{Pool, prelude::*};
use std::sync::{Arc, Mutex, RwLock};

pub struct MySqlManager {
    pub(crate) config: RwLock<DatabaseConfig>,
    pub(crate) pool: Arc<Mutex<Option<Pool>>>,
    retired_pools: Arc<Mutex<Vec<Pool>>>,
    #[cfg(test)]
    isolated_admin: bool,
}

impl MySqlManager {
    #[must_use]
    pub fn new(config: DatabaseConfig) -> Self {
        Self {
            config: RwLock::new(config),
            pool: Arc::new(Mutex::new(None)),
            retired_pools: Arc::new(Mutex::new(Vec::new())),
            #[cfg(test)]
            isolated_admin: false,
        }
    }

    pub fn update_config(&self, config: DatabaseConfig) -> bool {
        info!(
            "MySQL: 更新配置 (host: {}, port: {})",
            config.host, config.port
        );
        {
            let mut w = self.config.write().unwrap();
            *w = config;
        }
        let mut p = self.pool.lock().unwrap();
        let old = p.take();
        drop(p);
        if let Some(old) = old {
            info!("MySQL: 配置已更新，连接池待断开");
            self.retired_pools.lock().unwrap().push(old);
            true
        } else {
            false
        }
    }

    /// 异步关闭此前被配置更新或网络错误替换的连接池。
    pub async fn disconnect_retired_pools(&self) -> Result<()> {
        let pools = {
            let mut retired = self.retired_pools.lock().unwrap();
            std::mem::take(&mut *retired)
        };

        let mut first_error = None;
        for pool in pools {
            if let Err(error) = pool.disconnect().await
                && first_error.is_none()
            {
                first_error = Some(error);
            }
        }

        if let Some(error) = first_error {
            return Err(error.into());
        }
        Ok(())
    }

    pub fn get_config(&self) -> DatabaseConfig {
        self.config.read().unwrap().clone()
    }

    pub(crate) async fn get_pool(&self) -> Result<Pool> {
        let mut pool_lock = self.pool.lock().unwrap();
        if let Some(pool) = &*pool_lock {
            debug!("MySQL: 复用已有连接池");
            return Ok(pool.clone());
        }

        debug!("MySQL: 创建新连接池");
        let config = self.config.read().unwrap().clone();
        let pool_opts = mysql_async::PoolOpts::new()
            // 强制连接在固定寿命后重建，避免使用切换网络前残留的死连接，
            // 也能规避服务端 wait_timeout 踢掉空闲连接后复用导致的底层 I/O 错误。
            .with_abs_conn_ttl(Some(std::time::Duration::from_secs(300)));
        let opts = mysql_async::OptsBuilder::default()
            .ip_or_hostname(config.host)
            .tcp_port(config.port)
            .db_name(Some(&config.database))
            .user(Some(&config.username))
            .pass(Some(&config.password))
            .pool_opts(pool_opts)
            .ssl_opts(if config.use_ssl {
                Some(mysql_async::SslOpts::default())
            } else {
                None
            });
        let pool = Pool::new(opts);
        *pool_lock = Some(pool.clone());
        Ok(pool)
    }

    fn server_pool(&self) -> Pool {
        let config = self.get_config();
        Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname(config.host)
                .tcp_port(config.port)
                .user(Some(config.username))
                .pass(Some(config.password))
                .ssl_opts(if config.use_ssl {
                    Some(mysql_async::SslOpts::default())
                } else {
                    None
                }),
        )
    }

    /// Read-only test also works when the selected database does not exist yet.
    pub async fn test_connection(&self) -> Result<()> {
        let config = self.get_config();
        if config.host.is_empty() || config.database.is_empty() {
            return Err(anyhow!("主机名和数据库名不能为空"));
        }
        let pool = self.server_pool();
        let result = async {
            let mut conn = pool.get_conn().await?;
            let _: Option<i32> = conn.query_first("SELECT 1").await?;
            anyhow::Ok(())
        }
        .await;
        let _ = pool.disconnect().await;
        result
    }

    /// Only called after explicit initialization/overwrite confirmation.
    pub async fn ensure_database(&self) -> Result<()> {
        let name = self.get_config().database;
        if name.is_empty() || name.contains('\0') {
            return Err(anyhow!("数据库名无效"));
        }
        let pool = self.server_pool();
        let result = async {
            let mut conn = pool.get_conn().await?;
            let existing: Option<String> = conn
                .exec_first(
                    "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = ?",
                    (&name,),
                )
                .await?;
            if existing.is_none() {
                conn.query_drop(format!(
                    "CREATE DATABASE IF NOT EXISTS `{}` CHARACTER SET utf8mb4",
                    name.replace('`', "``")
                ))
                .await?;
            }
            anyhow::Ok(())
        }
        .await;
        let _ = pool.disconnect().await;
        result
    }

    pub async fn ensure_remote_tables(&self) -> Result<()> {
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        self.verify_sync_connection(&mut conn).await
    }

    /// Prepare server-side compatibility protection with an administrator account.
    /// This does not alter accounts or grant privileges.
    pub async fn prepare_bibtex_protection(&self) -> Result<()> {
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        schema::ensure_remote_tables(&mut conn).await?;
        protection::install(&mut conn).await
    }

    async fn verify_sync_connection(&self, conn: &mut mysql_async::Conn) -> Result<()> {
        if schema::verify_bibtex_schema(conn).await.is_err() {
            schema::ensure_remote_tables(conn).await?;
            schema::verify_bibtex_schema(conn).await?;
        }
        #[cfg(test)]
        if self.isolated_admin {
            let config = self.get_config();
            if config.host == "127.0.0.1" && config.database.starts_with("lumen_stage5_") {
                schema::migrate_legacy_literature_type(conn).await?;
                return Ok(());
            }
        }
        if protection::verify(conn).await.is_err() {
            protection::install(conn).await?;
            protection::verify(conn).await?;
        }
        schema::migrate_legacy_literature_type(conn).await?;
        Ok(())
    }

    pub async fn clear_all_data(&self) -> Result<()> {
        schema::clear_all_data(self).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(host: &str) -> DatabaseConfig {
        DatabaseConfig {
            use_remote: true,
            host: host.to_string(),
            port: 3306,
            database: "lumen".to_string(),
            username: "user".to_string(),
            password: "password".to_string(),
            use_ssl: false,
        }
    }

    #[test]
    fn config_update_retires_pool_inside_database() {
        let manager = MySqlManager::new(config("first.example"));
        let first_pool = Pool::new(mysql_async::OptsBuilder::default());
        *manager.pool.lock().unwrap() = Some(first_pool);

        assert!(manager.update_config(config("second.example")));
        assert_eq!(manager.get_config().host, "second.example");
        assert!(manager.pool.lock().unwrap().is_none());
        assert_eq!(manager.retired_pools.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    #[ignore = "requires the isolated stage 5 MySQL instance"]
    async fn isolated_mysql_sync_automatically_upgrades_legacy_database() {
        let mut cfg = config("127.0.0.1");
        cfg.port = 33387;
        cfg.username = "root".into();
        cfg.password.clear();
        cfg.database = format!("lumen_stage5_{}", uuid::Uuid::new_v4().simple());
        let manager = MySqlManager::new(cfg);
        let server = manager.server_pool();
        let mut connection = server.get_conn().await.unwrap();
        let datadir: String = connection
            .query_first("SELECT @@datadir")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            datadir.trim_end_matches('/'),
            "/private/tmp/lumen-mysql-stage5/data"
        );
        drop(connection);
        server.disconnect().await.unwrap();
        manager.ensure_database().await.unwrap();
        let pool = manager.get_pool().await.unwrap();
        let mut connection = pool.get_conn().await.unwrap();
        schema::ensure_remote_tables(&mut connection).await.unwrap();
        connection
            .query_drop("ALTER TABLE literatures ADD COLUMN type TEXT NOT NULL")
            .await
            .unwrap();
        connection.query_drop("INSERT INTO literatures (id,title,type) VALUES ('legacy','legacy title','article')").await.unwrap();
        connection
            .query_drop("INSERT INTO publications (id,name,publication_type) VALUES ('legacy-pub','Legacy Venue','legacy_type')")
            .await
            .unwrap();
        drop(connection);

        let (first, second) =
            tokio::join!(manager.read_sync_index(None), manager.read_sync_index(None));
        first.unwrap();
        second.unwrap();
        manager.read_sync_index(None).await.unwrap();
        let mut connection = pool.get_conn().await.unwrap();
        let legacy: Option<String> = connection
            .query_first("SELECT title FROM literatures WHERE id='legacy'")
            .await
            .unwrap();
        assert_eq!(legacy.as_deref(), Some("legacy title"));
        let migrated_publication: Option<(String, i32)> = connection
            .query_first("SELECT publication_type, version FROM publications WHERE id='legacy-pub'")
            .await
            .unwrap();
        assert_eq!(migrated_publication, Some(("other".into(), 2)));
        let has_type: bool = connection
            .exec_first(
                "SELECT EXISTS(SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='literatures' AND COLUMN_NAME='type')",
                (),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(!has_type);
        assert!(protection::verify(&mut connection).await.is_ok());
        connection
            .query_drop("INSERT INTO literatures (id,title) VALUES ('new','new title')")
            .await
            .unwrap();
        drop(connection);
        pool.disconnect().await.unwrap();
        let server = manager.server_pool();
        let mut connection = server.get_conn().await.unwrap();
        connection
            .query_drop(format!("DROP DATABASE `{}`", manager.get_config().database))
            .await
            .unwrap();
        drop(connection);
        server.disconnect().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires the isolated stage 5 MySQL instance"]
    async fn isolated_mysql_publication_types_round_trip() {
        let mut cfg = config("127.0.0.1");
        cfg.port = 33387;
        cfg.username = "root".into();
        cfg.password.clear();
        cfg.database = format!("lumen_stage5_{}", uuid::Uuid::new_v4().simple());
        let mut manager = MySqlManager::new(cfg);
        manager.isolated_admin = true;
        let server = manager.server_pool();
        let mut connection = server.get_conn().await.unwrap();
        let datadir: String = connection
            .query_first("SELECT @@datadir")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            datadir.trim_end_matches('/'),
            "/private/tmp/lumen-mysql-stage5/data"
        );
        drop(connection);
        server.disconnect().await.unwrap();
        manager.ensure_database().await.unwrap();
        manager.ensure_remote_tables().await.unwrap();

        let source = crate::Database::new(":memory:").unwrap();
        let target = crate::Database::new(":memory:").unwrap();
        for (title, name, kind) in [
            (
                "Conference paper",
                "Test Conference",
                models::PublicationType::Conference,
            ),
            ("Dissertation", "", models::PublicationType::PhdThesis),
        ] {
            let mut item = models::create_literature(uuid::Uuid::new_v4().to_string(), title);
            item.publication = Some(models::create_publication(name, kind));
            source.insert_literature(&item).unwrap();
        }
        let snapshot = source.read_sync_snapshot().unwrap();
        assert!(
            snapshot
                .iter()
                .filter(|row| row.entity_type == SyncEntityType::Literature)
                .all(|row| row.payload.get("type").is_none())
        );
        manager.replace_sync_snapshot(&snapshot).await.unwrap();
        let remote = manager.read_sync_snapshot(None).await.unwrap();
        let revision = target.begin_database_setup().unwrap();
        target
            .replace_from_remote(&remote, "isolated-test", revision)
            .unwrap();
        for item in source.get_all_literatures().unwrap() {
            let restored = target.get_literature(&item.id).unwrap().unwrap();
            let expected = item.publication.unwrap();
            let actual = restored.publication.unwrap();
            assert_eq!(actual.id, expected.id);
            assert_eq!(actual.name, expected.name);
            assert_eq!(actual.publication_type, expected.publication_type);
        }

        let server = manager.server_pool();
        let mut connection = server.get_conn().await.unwrap();
        connection
            .query_drop(format!("DROP DATABASE `{}`", manager.get_config().database))
            .await
            .unwrap();
        drop(connection);
        server.disconnect().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires the isolated stage 5 MySQL instance"]
    async fn isolated_mysql_bibtex_upgrade_and_roundtrip() {
        let mut cfg = config("127.0.0.1");
        cfg.port = 33387;
        cfg.username = "root".into();
        cfg.password.clear();
        cfg.database = format!("lumen_stage5_{}", uuid::Uuid::new_v4().simple());
        let mut manager = MySqlManager::new(cfg);
        manager.isolated_admin = true;
        let server = manager.server_pool();
        let mut server_conn = server.get_conn().await.unwrap();
        let datadir: String = server_conn
            .query_first("SELECT @@datadir")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            datadir.trim_end_matches('/'),
            "/private/tmp/lumen-mysql-stage5/data"
        );
        drop(server_conn);
        server.disconnect().await.unwrap();
        manager.ensure_database().await.unwrap();
        manager.ensure_remote_tables().await.unwrap();
        let pool = manager.get_pool().await.unwrap();
        let mut conn = pool.get_conn().await.unwrap();
        conn.query_drop("ALTER TABLE literatures ADD COLUMN type TEXT NOT NULL")
            .await
            .unwrap();
        conn.query_drop(
            "INSERT INTO literatures (id,title,type) VALUES ('legacy','legacy title','article')",
        )
        .await
        .unwrap();
        conn.query_drop("ALTER TABLE literatures DROP COLUMN bibtex_data")
            .await
            .unwrap();
        drop(conn);
        // Back up and restore the isolated legacy database before testing migration.
        let database = manager.get_config().database;
        let dump = std::process::Command::new("/private/tmp/lumen-mysql-stage5/bin/mysqldump")
            .args([
                "--no-defaults",
                "--host=127.0.0.1",
                "--port=33387",
                "--user=root",
                "--single-transaction",
                &database,
            ])
            .output()
            .unwrap();
        assert!(
            dump.status.success(),
            "isolated database backup failed: {}",
            String::from_utf8_lossy(&dump.stderr)
        );
        let backup_path = format!("/private/tmp/lumen-mysql-stage5/{database}.sql");
        std::fs::write(&backup_path, &dump.stdout).unwrap();
        let backup_database = format!("lumen_stage5_backup_{}", uuid::Uuid::new_v4().simple());
        let server = manager.server_pool();
        let mut server_conn = server.get_conn().await.unwrap();
        server_conn
            .query_drop(format!(
                "CREATE DATABASE `{backup_database}` CHARACTER SET utf8mb4"
            ))
            .await
            .unwrap();
        drop(server_conn);
        server.disconnect().await.unwrap();
        let input = std::fs::File::open(&backup_path).unwrap();
        let restore = std::process::Command::new("/private/tmp/lumen-mysql-stage5/bin/mysql")
            .args([
                "--no-defaults",
                "--host=127.0.0.1",
                "--port=33387",
                "--user=root",
                &backup_database,
            ])
            .stdin(input)
            .output()
            .unwrap();
        assert!(
            restore.status.success(),
            "isolated backup restore failed: {}",
            String::from_utf8_lossy(&restore.stderr)
        );
        let backup_pool = Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname("127.0.0.1")
                .tcp_port(33387)
                .user(Some("root"))
                .db_name(Some(&backup_database)),
        );
        let mut backup_conn = backup_pool.get_conn().await.unwrap();
        let restored_legacy: Option<String> = backup_conn
            .query_first("SELECT title FROM literatures WHERE id='legacy'")
            .await
            .unwrap();
        assert_eq!(restored_legacy.as_deref(), Some("legacy title"));
        drop(backup_conn);
        backup_pool.disconnect().await.unwrap();
        assert!(manager.read_sync_index(None).await.is_ok());
        let (first, second) = tokio::join!(
            manager.ensure_remote_tables(),
            manager.ensure_remote_tables()
        );
        first.unwrap();
        second.unwrap();
        manager.ensure_remote_tables().await.unwrap();
        let mut conn = pool.get_conn().await.unwrap();
        let legacy: Option<(String, Option<String>)> = conn
            .query_first("SELECT title,bibtex_data FROM literatures WHERE id='legacy'")
            .await
            .unwrap();
        assert_eq!(legacy, Some(("legacy title".into(), None)));
        let has_type: bool = conn
            .exec_first(
                "SELECT EXISTS(SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='literatures' AND COLUMN_NAME='type')",
                (),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(!has_type);
        conn.query_drop("DELETE FROM literatures WHERE id='legacy'")
            .await
            .unwrap();
        drop(conn);
        let mut conn = pool.get_conn().await.unwrap();
        conn.query_drop("ALTER TABLE literatures MODIFY bibtex_data TEXT NULL")
            .await
            .unwrap();
        drop(conn);
        assert!(manager.ensure_remote_tables().await.is_err());
        let mut conn = pool.get_conn().await.unwrap();
        conn.query_drop(
            "ALTER TABLE literatures MODIFY bibtex_data MEDIUMTEXT CHARACTER SET utf8mb4 NULL",
        )
        .await
        .unwrap();
        drop(conn);
        manager.ensure_remote_tables().await.unwrap();

        let mut literature =
            models::create_literature("91370046-7b9c-4663-ab5a-c3d9e361316a", "Example");
        let mut bibtex = models::BibtexData::from_legacy_type("conference");
        bibtex.editors.push(models::BibtexEditor::Organization {
            name: "Editors".into(),
            source: None,
        });
        bibtex.unknown_fields.insert(
            "custom".into(),
            models::BibtexUnknownField {
                value: "preserve".into(),
            },
        );
        bibtex.fields.insert("note".into(), "original note".into());
        bibtex.source = Some(models::BibtexSource {
            original_booktitle: Some("Original proceedings".into()),
            ..Default::default()
        });
        literature.bibtex_data = Some(bibtex.clone());
        let payload = SyncEntityPayload::Literature(Box::new(literature.clone()));
        assert_eq!(
            manager
                .write_versioned_entity(&payload, 0, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 1 }
        );
        let rows = manager.read_sync_snapshot(None).await.unwrap();
        let row = rows
            .iter()
            .find(|row| row.entity_type == SyncEntityType::Literature)
            .unwrap();
        let actual: models::BibtexData =
            serde_json::from_str(row.payload["bibtex_data"].as_str().unwrap()).unwrap();
        assert_eq!(actual, bibtex);
        assert!(matches!(
            manager
                .write_versioned_entity(&payload, 0, None)
                .await
                .unwrap(),
            VersionedWriteResult::VersionConflict { .. }
        ));
        let mut invalid_rows = rows.clone();
        invalid_rows
            .iter_mut()
            .find(|row| row.entity_type == SyncEntityType::Literature)
            .unwrap()
            .payload["bibtex_data"] = serde_json::json!("{invalid");
        assert!(manager.replace_sync_snapshot(&invalid_rows).await.is_err());
        assert_eq!(
            manager
                .read_sync_snapshot(None)
                .await
                .unwrap()
                .iter()
                .find(|row| row.entity_type == SyncEntityType::Literature)
                .unwrap()
                .payload["bibtex_data"],
            row.payload["bibtex_data"]
        );
        manager.replace_sync_snapshot(&rows).await.unwrap();
        let restored = manager.read_sync_snapshot(None).await.unwrap();
        assert_eq!(
            restored
                .iter()
                .find(|row| row.entity_type == SyncEntityType::Literature)
                .unwrap()
                .payload["bibtex_data"],
            row.payload["bibtex_data"]
        );

        // Two isolated SQLite clients edit the same record and resolve a real MySQL version conflict.
        let client_a = crate::Database::new(":memory:").unwrap();
        let client_b = crate::Database::new(":memory:").unwrap();
        for client in [&client_a, &client_b] {
            client
                .apply_remote_download_atomically(std::slice::from_ref(row), |_, _| {
                    models::sync::DownloadAction::Apply
                })
                .unwrap();
        }
        let mut edit_a = client_a.get_literature(&literature.id).unwrap().unwrap();
        edit_a.title = "client A".into();
        edit_a
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "client A note".into());
        client_a.insert_literature(&edit_a).unwrap();
        let mut edit_b = client_b.get_literature(&literature.id).unwrap().unwrap();
        edit_b.title = "client B".into();
        edit_b
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "client B note".into());
        client_b.insert_literature(&edit_b).unwrap();
        let dirty_a = client_a
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        let dirty_b = client_b
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        assert_eq!(dirty_a.expected_remote_version, 1);
        assert_eq!(dirty_b.expected_remote_version, 1);
        assert_eq!(
            manager
                .write_versioned_entity(&dirty_a.payload, 1, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 2 }
        );
        assert_eq!(
            client_a
                .confirm_uploaded_snapshot(
                    dirty_a.entity,
                    &dirty_a.key,
                    dirty_a.local_generation,
                    1,
                    2
                )
                .unwrap(),
            crate::sync_upload::UploadConfirmation::Confirmed
        );
        let remote = match manager
            .write_versioned_entity(&dirty_b.payload, 1, None)
            .await
            .unwrap()
        {
            VersionedWriteResult::VersionConflict {
                remote_record: Some(record),
                ..
            } => record,
            other => panic!("expected conflict, got {other:?}"),
        };
        client_b
            .apply_remote_download_atomically(&[remote], |_, _| {
                models::sync::DownloadAction::Conflict
            })
            .unwrap();
        assert_eq!(
            client_b
                .get_literature(&literature.id)
                .unwrap()
                .unwrap()
                .title,
            "client B"
        );
        let confirmation = client_b
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(
            client_b
                .resolve_sync_conflict_remote(&confirmation)
                .unwrap()
        );
        let resolved = client_b.get_literature(&literature.id).unwrap().unwrap();
        assert_eq!(resolved.title, "client A");
        assert_eq!(
            resolved.bibtex_data.as_ref().unwrap().fields["note"],
            "client A note"
        );
        assert_eq!(
            resolved.bibtex_data.as_ref().unwrap().unknown_fields["custom"].value,
            "preserve"
        );
        assert_eq!(resolved.bibtex_data.as_ref().unwrap().editors.len(), 1);

        let mut pending = resolved;
        pending.title = "before upload".into();
        client_b.insert_literature(&pending).unwrap();
        let dirty = client_b
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        assert_eq!(
            manager
                .write_versioned_entity(&dirty.payload, 2, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 3 }
        );
        let mut newer = client_b.get_literature(&literature.id).unwrap().unwrap();
        newer.title = "edited during upload".into();
        client_b.insert_literature(&newer).unwrap();
        assert_eq!(
            client_b
                .confirm_uploaded_snapshot(dirty.entity, &dirty.key, dirty.local_generation, 2, 3)
                .unwrap(),
            crate::sync_upload::UploadConfirmation::Superseded
        );
        let local = client_b.get_literature(&literature.id).unwrap().unwrap();
        assert!(local.is_dirty);
        assert_eq!(local.title, "edited during upload");

        // A connection lost before COMMIT must roll back its uncommitted work.
        let mut victim = pool.get_conn().await.unwrap();
        let victim_id = victim.id();
        let mut transaction = victim
            .start_transaction(mysql_async::TxOpts::default())
            .await
            .unwrap();
        transaction
            .query_drop("UPDATE literatures SET title='uncommitted'")
            .await
            .unwrap();
        let mut killer = pool.get_conn().await.unwrap();
        killer
            .query_drop(format!("KILL CONNECTION {victim_id}"))
            .await
            .unwrap();
        assert!(transaction.commit().await.is_err());
        drop(killer);
        let after_disconnect = manager.read_sync_snapshot(None).await.unwrap();
        assert_eq!(
            after_disconnect
                .iter()
                .find(|row| row.entity_type == SyncEntityType::Literature)
                .unwrap()
                .payload["title"],
            "before upload"
        );
        let retry = client_b
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        assert_eq!(retry.expected_remote_version, 3);
        assert_eq!(
            manager
                .write_versioned_entity(&retry.payload, 3, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 4 }
        );

        // Kill a real client process while its transaction is open.
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let mut process = Command::new("/private/tmp/lumen-mysql-stage5/bin/mysql")
            .args([
                "--no-defaults",
                "--host=127.0.0.1",
                "--port=33387",
                "--user=root",
                "--skip-column-names",
                "--unbuffered",
                &manager.get_config().database,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = process.stdin.take().unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap());
        writeln!(
            input,
            "START TRANSACTION; UPDATE literatures SET title='process interrupted'; SELECT 'READY';"
        )
        .unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "READY");
        process.kill().unwrap();
        process.wait().unwrap();
        let mut conn = pool.get_conn().await.unwrap();
        let title: Option<String> = conn
            .query_first("SELECT title FROM literatures FOR UPDATE")
            .await
            .unwrap();
        assert_eq!(title.as_deref(), Some("edited during upload"));
        drop(conn);

        let mut local_a = client_a.get_literature(&literature.id).unwrap().unwrap();
        local_a.title = "keep local".into();
        local_a
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "local note".into());
        client_a.insert_literature(&local_a).unwrap();
        let stale = client_a
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        let remote = match manager
            .write_versioned_entity(&stale.payload, stale.expected_remote_version, None)
            .await
            .unwrap()
        {
            VersionedWriteResult::VersionConflict {
                remote_record: Some(record),
                ..
            } => record,
            other => panic!("expected conflict, got {other:?}"),
        };
        client_a
            .apply_remote_download_atomically(&[remote], |_, _| {
                models::sync::DownloadAction::Conflict
            })
            .unwrap();
        let confirmation = client_a
            .list_sync_conflict_confirmations()
            .unwrap()
            .pop()
            .unwrap();
        assert!(client_a.resolve_sync_conflict_local(&confirmation).unwrap());
        let local_choice = client_a
            .collect_dirty_records()
            .unwrap()
            .into_iter()
            .find(|r| r.entity == SyncEntityType::Literature)
            .unwrap();
        assert_eq!(local_choice.expected_remote_version, 4);
        assert_eq!(
            manager
                .write_versioned_entity(&local_choice.payload, 4, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 5 }
        );
        let final_remote = manager.read_sync_snapshot(None).await.unwrap();
        let final_record = final_remote
            .iter()
            .find(|row| row.entity_type == SyncEntityType::Literature)
            .unwrap();
        let final_bibtex: models::BibtexData =
            serde_json::from_str(final_record.payload["bibtex_data"].as_str().unwrap()).unwrap();
        assert_eq!(final_record.payload["title"], "keep local");
        assert_eq!(final_bibtex.fields["note"], "local note");
        assert_eq!(final_bibtex.unknown_fields["custom"].value, "preserve");

        // Install the server-side guard with an administrator, then exercise it using restricted clients.
        let mut admin = pool.get_conn().await.unwrap();
        admin.query_drop("CREATE TRIGGER lumen_guard_literatures_u BEFORE UPDATE ON literatures FOR EACH ROW SET NEW.title=NEW.title").await.unwrap();
        assert!(manager.prepare_bibtex_protection().await.is_err());
        admin
            .query_drop("DROP TRIGGER lumen_guard_literatures_u")
            .await
            .unwrap();
        let (first, second) = tokio::join!(
            manager.prepare_bibtex_protection(),
            manager.prepare_bibtex_protection()
        );
        first.unwrap();
        second.unwrap();
        assert!(protection::verify(&mut admin).await.is_ok());
        let user = format!(
            "lumen_t_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..16]
        );
        admin
            .query_drop(format!(
                "CREATE USER '{user}'@'127.0.0.1' IDENTIFIED BY 'temporary-test-only'"
            ))
            .await
            .unwrap();
        let database = manager.get_config().database;
        admin
            .query_drop(format!(
                "GRANT SELECT, INSERT, UPDATE, DELETE ON `{database}`.* TO '{user}'@'127.0.0.1'"
            ))
            .await
            .unwrap();
        admin.query_drop(format!("GRANT EXECUTE ON PROCEDURE `{database}`.lumen_guard_inventory TO '{user}'@'127.0.0.1'")).await.unwrap();
        let mut restricted_config = config("127.0.0.1");
        restricted_config.port = 33387;
        restricted_config.database = database.clone();
        restricted_config.username = user.clone();
        restricted_config.password = "temporary-test-only".into();
        let restricted = MySqlManager::new(restricted_config);
        restricted.ensure_remote_tables().await.unwrap();
        assert!(restricted.read_sync_index(None).await.is_ok());
        assert_eq!(
            restricted
                .write_versioned_entity(&local_choice.payload, 5, None)
                .await
                .unwrap(),
            VersionedWriteResult::Applied { version: 6 }
        );
        let protected_snapshot = restricted.read_sync_snapshot(None).await.unwrap();
        restricted
            .replace_sync_snapshot(&protected_snapshot)
            .await
            .unwrap();
        assert_eq!(
            restricted
                .read_sync_snapshot(None)
                .await
                .unwrap()
                .iter()
                .find(|row| row.entity_type == SyncEntityType::Literature)
                .unwrap()
                .payload["title"],
            "keep local"
        );
        let client_pool = Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname("127.0.0.1")
                .tcp_port(33387)
                .db_name(Some(&database))
                .user(Some(&user))
                .pass(Some("temporary-test-only")),
        );
        let mut old = client_pool.get_conn().await.unwrap();
        let invisible: Option<u64> = old
            .query_first(
                "SELECT COUNT(*) FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA=DATABASE()",
            )
            .await
            .unwrap();
        assert_eq!(invisible, Some(0));
        let inventory: Vec<mysql_async::Row> =
            old.query("CALL lumen_guard_inventory()").await.unwrap();
        assert_eq!(inventory.len(), SyncEntityType::ALL.len() * 6);
        assert!(
            old.query_drop("UPDATE literatures SET title='old write'")
                .await
                .is_err()
        );
        assert!(old.query_drop("DELETE FROM literatures").await.is_err());
        assert!(old.query_drop("DROP TABLE literatures").await.is_err());
        protection::verify(&mut old).await.unwrap();
        old.query_drop("UPDATE literatures SET title='new write'")
            .await
            .unwrap();
        admin
            .query_drop("DROP TRIGGER lumen_guard_literatures_u")
            .await
            .unwrap();
        assert!(restricted.read_sync_index(None).await.is_err());
        assert!(
            restricted
                .write_versioned_entity(&local_choice.payload, 6, None)
                .await
                .is_err()
        );
        assert!(protection::verify(&mut old).await.is_err());
        let incomplete: Vec<mysql_async::Row> =
            old.query("CALL lumen_guard_inventory()").await.unwrap();
        assert_eq!(incomplete.len() + 1, inventory.len());
        assert!(
            old.query_drop("DROP TRIGGER lumen_guard_literatures_d")
                .await
                .is_err()
        );
        // A privileged legacy account must be disabled and its existing session terminated.
        let legacy_user = format!(
            "lumen_old_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..12]
        );
        admin
            .query_drop(format!(
                "CREATE USER '{legacy_user}'@'127.0.0.1' IDENTIFIED BY 'temporary-test-only'"
            ))
            .await
            .unwrap();
        admin
            .query_drop(format!(
                "GRANT ALL PRIVILEGES ON `{database}`.* TO '{legacy_user}'@'127.0.0.1'"
            ))
            .await
            .unwrap();
        let legacy_pool = Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname("127.0.0.1")
                .tcp_port(33387)
                .db_name(Some(&database))
                .user(Some(&legacy_user))
                .pass(Some("temporary-test-only")),
        );
        let mut legacy = legacy_pool.get_conn().await.unwrap();
        let legacy_connection = legacy.id();
        admin
            .query_drop(format!(
                "ALTER USER '{legacy_user}'@'127.0.0.1' ACCOUNT LOCK"
            ))
            .await
            .unwrap();
        admin
            .query_drop(format!("KILL CONNECTION {legacy_connection}"))
            .await
            .unwrap();
        assert!(legacy.query_drop("SELECT 1").await.is_err());
        drop(legacy);
        legacy_pool.disconnect().await.unwrap();
        let retry_pool = Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname("127.0.0.1")
                .tcp_port(33387)
                .db_name(Some(&database))
                .user(Some(&legacy_user))
                .pass(Some("temporary-test-only")),
        );
        assert!(retry_pool.get_conn().await.is_err());
        retry_pool.disconnect().await.unwrap();
        admin
            .query_drop(format!("DROP USER '{legacy_user}'@'127.0.0.1'"))
            .await
            .unwrap();
        drop(old);
        client_pool.disconnect().await.unwrap();
        admin
            .query_drop(format!("DROP USER '{user}'@'127.0.0.1'"))
            .await
            .unwrap();
        drop(admin);
        // Stop and restart the isolated server to exercise a complete outage.
        let stopped = std::process::Command::new("/private/tmp/lumen-mysql-stage5/bin/mysqladmin")
            .args([
                "--no-defaults",
                "--socket=/private/tmp/lumen-mysql-stage5/mysql.sock",
                "--user=root",
                "shutdown",
            ])
            .status()
            .unwrap();
        assert!(stopped.success());
        manager.update_config(manager.get_config());
        assert!(manager.read_sync_index(None).await.is_err());
        let mut server_process =
            std::process::Command::new("/private/tmp/lumen-mysql-stage5/bin/mysqld")
                .args([
                    "--no-defaults",
                    "--basedir=/private/tmp/lumen-mysql-stage5",
                    "--datadir=/private/tmp/lumen-mysql-stage5/data",
                    "--socket=/private/tmp/lumen-mysql-stage5/mysql.sock",
                    "--pid-file=/private/tmp/lumen-mysql-stage5/mysql.pid",
                    "--log-error=/private/tmp/lumen-mysql-stage5/server.log",
                    "--port=33387",
                    "--bind-address=127.0.0.1",
                    "--mysqlx=OFF",
                    "--skip-log-bin",
                ])
                .spawn()
                .unwrap();
        let mut recovered = false;
        for _ in 0..100 {
            manager.update_config(manager.get_config());
            if manager.read_sync_index(None).await.is_ok() {
                recovered = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let shutdown = std::process::Command::new("/private/tmp/lumen-mysql-stage5/bin/mysqladmin")
            .args([
                "--no-defaults",
                "--socket=/private/tmp/lumen-mysql-stage5/mysql.sock",
                "--user=root",
                "shutdown",
            ])
            .status()
            .unwrap();
        assert!(shutdown.success());
        server_process.wait().unwrap();
        assert!(recovered, "isolated server did not recover after outage");
    }
}
