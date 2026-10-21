use rusqlite::Result;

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
                "attachment_file_baselines",
                "attachment_file_conflicts",
                "attachment_pending_downloads",
                "file_library_bindings",
            ] {
                tx.execute(&format!("DELETE FROM {table}"), [])?;
            }
            // 保留已完成的 schema 迁移标记，清除所有运行期同步状态。
            tx.execute(
                "DELETE FROM sync_meta WHERE key <> 'database_sync_state_migrated_v1'",
                [],
            )?;
            Self::insert_default_data(tx)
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
