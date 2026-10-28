use rusqlite::{OptionalExtension, Result};

use super::Database;

impl Database {
    /// 清空当前库的数据及同步状态，保留表结构和本地附件文件。
    /// 调用方负责用户确认及与同步操作互斥。
    pub fn clear_local_data(&self) -> Result<()> {
        self.with_transaction(|tx| {
            for entity in models::SyncEntityType::ALL.iter().rev() {
                tx.execute(&format!("DELETE FROM `{}`", entity.as_str()), [])?;
            }
            for table in [
                "sync_conflicts",
                "file_sync_baselines",
                "file_sync_local_cache",
                "file_sync_conflicts",
                "file_sync_downloads",
            ] {
                tx.execute(&format!("DELETE FROM {table}"), [])?;
            }
            // Explicit developer reset also clears optional archived auxiliary tables.
            for table in ["file_library_bindings", "attachment_file_baselines", "attachment_file_conflicts", "attachment_pending_downloads"] {
                let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)", [table], |row| row.get(0))?;
                if exists { tx.execute(&format!("DELETE FROM {table}"), [])?; }
            }
            // Preserve recovery locations and upgrade markers; files remain on disk.
            tx.execute(
                "DELETE FROM sync_meta WHERE key <> 'database_sync_state_migrated_v1' AND key <> 'attachment_file_recovery_index' AND key NOT LIKE 'legacy_file_target:%'",
                [],
            )?;
            Self::insert_default_data(tx)
        })
    }

    pub fn get_sync_meta(&self, key: &str) -> Result<Option<String>> {
        self.with_conn(|conn| {
            conn.query_row("SELECT value FROM sync_meta WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()
        })
    }

    pub fn set_sync_meta(&self, key: &str, value: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO sync_meta (key, value) VALUES (?1, ?2)",
                [key, value],
            )?;

            Ok(())
        })
    }
}
