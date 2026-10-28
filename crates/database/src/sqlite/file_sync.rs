use super::Database;
use rusqlite::{OptionalExtension, Result, params};

/// `sync_meta` 中持久化文件同步最近一轮结果的固定 key。
const FILE_SYNC_LAST_SUMMARY_KEY: &str = "file_sync_last_summary";

pub use models::file_sync::{
    AttachmentFileBaseline, AttachmentFileConflict, AttachmentPendingDownload,
    AttachmentSyncSnapshot, FileSyncSummary, LegacyFileBinding, LocalFileCache,
};

fn object_key_from_attachment_id(attachment_id: &str) -> Result<String> {
    models::file_sync::object_key_from_attachment_id(attachment_id)
        .map_err(|_| rusqlite::Error::InvalidQuery)
}

const ATTACHMENT_SNAPSHOT_SQL: &str =
    "SELECT a.id, a.version, a.is_deleted, a.file_path, a.file_name,
            a.literature_id, COALESCE(l.title,''), l.is_deleted,
            c.file_size, c.modified_secs, c.modified_nanos, c.sha256
     FROM attachments a LEFT JOIN literatures l ON l.id=a.literature_id
     LEFT JOIN file_sync_local_cache c ON c.attachment_id=a.id
       AND c.attachment_version<=a.version AND c.file_path=a.file_path";

fn map_attachment_snapshot(row: &rusqlite::Row<'_>) -> Result<AttachmentSyncSnapshot> {
    Ok(AttachmentSyncSnapshot {
        id: row.get(0)?,
        version: row.get(1)?,
        is_deleted: row.get(2)?,
        file_path: row.get(3)?,
        file_name: row.get(4)?,
        literature_id: row.get(5)?,
        literature_title: row.get(6)?,
        literature_deleted: row.get(7)?,
        local_file_cache: match row.get(8)? {
            Some(file_size) => Some(LocalFileCache {
                file_size,
                modified_secs: row.get(9)?,
                modified_nanos: row.get(10)?,
                sha256: row.get(11)?,
            }),
            None => None,
        },
    })
}

fn write_local_cache(
    conn: &rusqlite::Connection,
    attachment_id: &str,
    expected_version: Option<i64>,
    expected_file_path: &str,
    cache: &LocalFileCache,
) -> Result<bool> {
    let changed = conn.execute(
        "INSERT INTO file_sync_local_cache
            (attachment_id, attachment_version, file_path, file_size, modified_secs, modified_nanos, sha256)
         SELECT a.id, a.version, a.file_path, ?4, ?5, ?6, ?7 FROM attachments a
         JOIN literatures l ON l.id=a.literature_id
         WHERE a.id=?1 AND (?2 IS NULL OR a.version=?2) AND a.file_path=?3 AND a.is_deleted=0 AND l.is_deleted=0
         ON CONFLICT(attachment_id) DO UPDATE SET attachment_version=excluded.attachment_version,
            file_path=excluded.file_path, file_size=excluded.file_size,
            modified_secs=excluded.modified_secs, modified_nanos=excluded.modified_nanos, sha256=excluded.sha256",
        params![attachment_id, expected_version, expected_file_path, cache.file_size, cache.modified_secs, cache.modified_nanos, cache.sha256],
    )?;
    Ok(changed == 1)
}

impl Database {
    /// Cache a locally verified digest without changing sync versions or dirty state.
    pub fn cache_attachment_local_file(
        &self,
        attachment_id: &str,
        expected_version: i64,
        expected_file_path: &str,
        cache: &LocalFileCache,
    ) -> Result<bool> {
        self.with_conn(|conn| {
            write_local_cache(
                conn,
                attachment_id,
                Some(expected_version),
                expected_file_path,
                cache,
            )
        })
    }

    pub fn webdav_setup_pending(&self) -> Result<bool> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT value = '1' FROM sync_meta WHERE key = 'webdav_setup_pending'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map(|value| value.unwrap_or(false))
        })
    }

    pub fn set_webdav_setup_pending(&self, pending: bool) -> Result<()> {
        self.set_sync_meta("webdav_setup_pending", if pending { "1" } else { "0" })
    }

    /// Read legacy bindings without creating or changing legacy tables.
    pub fn legacy_file_bindings(&self) -> Result<Vec<LegacyFileBinding>> {
        self.with_conn(|conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master
                 WHERE type='table' AND name='file_library_bindings')",
                [],
                |row| row.get(0),
            )?;
            if !exists {
                return Ok(Vec::new());
            }
            let mut statement = conn.prepare(
                "SELECT file_library_id, backend_kind, backend_fingerprint
                 FROM file_library_bindings",
            )?;
            statement
                .query_map([], |row| {
                    Ok(LegacyFileBinding {
                        legacy_id: row.get(0)?,
                        backend_kind: row.get(1)?,
                        backend_fingerprint: row.get(2)?,
                    })
                })?
                .collect()
        })
    }

    pub fn file_target_confirmed(&self, target: &str) -> Result<bool> {
        Ok(self
            .get_sync_meta(&format!("file_target_confirmed:{target}"))?
            .as_deref()
            == Some("1"))
    }

    pub fn confirm_file_target(&self, target: &str) -> Result<()> {
        self.set_sync_meta(&format!("file_target_confirmed:{target}"), "1")
    }

    pub fn legacy_file_target(&self, legacy_id: &str) -> Result<Option<String>> {
        self.get_sync_meta(&format!("legacy_file_target:{legacy_id}"))
    }

    /// Copy the service-selected legacy scope and mapping in one transaction.
    /// Legacy tables are retained; key collisions abort rather than merge records.
    pub fn import_file_target(&self, legacy_id: &str, target: &str) -> Result<()> {
        self.with_transaction(|tx| {
            let key = format!("legacy_file_target:{legacy_id}");
            let mapped: Option<String> = tx.query_row(
                "SELECT value FROM sync_meta WHERE key=?1",
                [&key],
                |row| row.get(0),
            ).optional()?;
            if let Some(mapped) = mapped {
                if mapped != target {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                return Ok(());
            }
            for (old, new, columns) in [
                ("attachment_file_baselines", "file_sync_baselines", "object_key,remote_version,local_sha256,local_presence,last_success_at"),
                ("attachment_file_conflicts", "file_sync_conflicts", "object_key,remote_version,local_sha256,reason,created_at"),
                ("attachment_pending_downloads", "file_sync_downloads", "object_key,remote_version,created_at"),
            ] {
                let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)", [old], |row| row.get(0))?;
                if exists {
                    tx.execute(
                        &format!("INSERT INTO {new}(attachment_id,target_fingerprint,{columns})
                                  SELECT attachment_id,?1,{columns}
                                  FROM {old} WHERE file_library_id=?2"),
                        params![target,legacy_id],
                    )?;
                }
            }
            tx.execute(
                "INSERT INTO sync_meta(key,value) VALUES(?1,?2)",
                params![key,target],
            )?;
            tx.execute("INSERT INTO sync_meta(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'", [format!("file_target_confirmed:{target}")])?;
            Ok(())
        })
    }

    /// 插入或更新附件文件基准线
    ///
    /// 必须校验 object_key 与 attachment_id 的唯一映射一致，不一致则拒绝写入。
    pub fn upsert_attachment_file_baseline(&self, baseline: &AttachmentFileBaseline) -> Result<()> {
        let expected_key = object_key_from_attachment_id(&baseline.attachment_id)?;
        if baseline.object_key != expected_key {
            return Err(rusqlite::Error::InvalidQuery);
        }

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO file_sync_baselines (
                    attachment_id, target_fingerprint, object_key,
                    remote_version, local_sha256, local_presence, last_success_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ON CONFLICT(attachment_id, target_fingerprint) DO UPDATE SET
                    object_key = excluded.object_key,
                    remote_version = excluded.remote_version,
                    local_sha256 = excluded.local_sha256,
                    local_presence = excluded.local_presence,
                    last_success_at = excluded.last_success_at",
                params![
                    baseline.attachment_id,
                    baseline.target_fingerprint,
                    baseline.object_key,
                    baseline.remote_version,
                    baseline.local_sha256,
                    baseline.local_presence,
                    baseline.last_success_at,
                ],
            )?;
            Ok(())
        })
    }

    /// 获取特定附件在特定文件库下的基准线
    pub fn get_attachment_file_baseline(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
    ) -> Result<Option<AttachmentFileBaseline>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, local_sha256, local_presence, last_success_at
                 FROM file_sync_baselines WHERE attachment_id = ?1 AND target_fingerprint = ?2",
                params![attachment_id, target_fingerprint],
                |row| {
                    Ok(AttachmentFileBaseline {
                        attachment_id: row.get(0)?,
                        target_fingerprint: row.get(1)?,
                        object_key: row.get(2)?,
                        remote_version: row.get(3)?,
                        local_sha256: row.get(4)?,
                        local_presence: row.get(5)?,
                        last_success_at: row.get(6)?,
                    })
                },
            )
            .optional()
        })
    }

    /// Confirm a transfer and its verified local cache in the same transaction.
    pub fn apply_attachment_success(
        &self,
        target_fingerprint: &str,
        object_key: &str,
        remote_version: &str,
        local_sha256: &str,
        new_file_path: &str,
        expected: &models::file_sync::AttachmentFileGuard,
        cache: Option<&LocalFileCache>,
        uploaded_file_size: Option<i64>,
    ) -> Result<()> {
        let attachment_id = expected.attachment_id.as_str();
        let expected_key = object_key_from_attachment_id(attachment_id)?;
        if object_key != expected_key {
            return Err(rusqlite::Error::InvalidQuery);
        }

        let now = chrono::Utc::now().timestamp();
        self.with_transaction(|tx| {
            let changed = tx.execute(
                "UPDATE attachments SET file_path=?1, hash=?2,
                 is_dirty=CASE WHEN ?6 IS NOT NULL AND file_size != ?6 THEN 1 ELSE is_dirty END,
                 version=version+CASE WHEN ?6 IS NOT NULL AND file_size != ?6 THEN 1 ELSE 0 END,
                 updated_at=CASE WHEN ?6 IS NOT NULL AND file_size != ?6 THEN ?7 ELSE updated_at END,
                 file_size=COALESCE(?6,file_size)
                 WHERE id=?3 AND version=?4 AND file_path=?5 AND is_deleted=0
                 AND EXISTS(SELECT 1 FROM literatures l WHERE l.id=attachments.literature_id AND l.is_deleted=0)",
                params![new_file_path, local_sha256, attachment_id, expected.version, expected.file_path, uploaded_file_size, now],
            )?;
            if changed != 1 { return Err(rusqlite::Error::QueryReturnedNoRows); }

            if let Some(cache) = cache {
                if cache.sha256 != local_sha256 { return Err(rusqlite::Error::InvalidQuery); }
                if !write_local_cache(tx, attachment_id, None, new_file_path, cache)? {
                    return Err(rusqlite::Error::QueryReturnedNoRows);
                }
            } else {
                tx.execute("DELETE FROM file_sync_local_cache WHERE attachment_id=?1", [attachment_id])?;
            }

            tx.execute(
                "INSERT INTO file_sync_baselines (
                    attachment_id, target_fingerprint, object_key,
                    remote_version, local_sha256, local_presence, last_success_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)
                ON CONFLICT(attachment_id, target_fingerprint) DO UPDATE SET
                    object_key = excluded.object_key,
                    remote_version = excluded.remote_version,
                    local_sha256 = excluded.local_sha256,
                    local_presence = 1,
                    last_success_at = excluded.last_success_at",
                params![
                    attachment_id,
                    target_fingerprint,
                    object_key,
                    remote_version,
                    local_sha256,
                    now,
                ],
            )?;

            tx.execute(
                "DELETE FROM file_sync_downloads WHERE attachment_id = ?1 AND target_fingerprint = ?2",
                params![attachment_id, target_fingerprint],
            )?;

            tx.execute(
                "DELETE FROM file_sync_conflicts WHERE attachment_id = ?1 AND target_fingerprint = ?2",
                params![attachment_id, target_fingerprint],
            )?;

            Ok(())
        })
    }

    /// 成功删除远端对象或 404 时原子清理当前 file library baseline，不修改 Attachment tombstone
    pub fn apply_successful_delete(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        expected: &AttachmentSyncSnapshot,
    ) -> Result<()> {
        if expected.id != attachment_id {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.with_transaction(|tx| {
            let unchanged: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM attachments a LEFT JOIN literatures l ON l.id=a.literature_id
                 WHERE a.id=?1 AND a.version=?2 AND a.is_deleted=?3 AND l.is_deleted IS ?4
                 AND a.literature_id=?5)",
                params![attachment_id,expected.version,expected.is_deleted,expected.literature_deleted,expected.literature_id],
                |row| row.get(0),
            )?;
            if !unchanged { return Err(rusqlite::Error::QueryReturnedNoRows); }

            for table in ["file_sync_baselines", "file_sync_downloads"] {
                tx.execute(
                    &format!(
                        "DELETE FROM {table} WHERE attachment_id=?1 AND target_fingerprint=?2"
                    ),
                    params![attachment_id, target_fingerprint],
                )?;
            }
            tx.execute(
                "DELETE FROM file_sync_conflicts WHERE attachment_id=?1 AND target_fingerprint=?2
                 AND reason IN ('file_conflict','unknown_divergence')",
                params![attachment_id, target_fingerprint],
            )?;
            Ok(())
        })
    }

    /// Complete a service-classified missing-file state without dropping its baseline.
    pub fn clear_attachment_content_conflicts(
        &self,
        id: &str,
        target: &str,
        expected: &AttachmentSyncSnapshot,
    ) -> Result<()> {
        if expected.id != id {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.with_transaction(|tx| {
            let unchanged: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM attachments a JOIN literatures l ON l.id=a.literature_id
                 WHERE a.id=?1 AND a.version=?2 AND a.file_path=?3 AND a.is_deleted=0 AND l.is_deleted=0)",
                params![id,expected.version,expected.file_path], |row| row.get(0),
            )?;
            if !unchanged { return Err(rusqlite::Error::QueryReturnedNoRows); }
            tx.execute("DELETE FROM file_sync_downloads WHERE attachment_id=?1 AND target_fingerprint=?2", params![id,target])?;
            tx.execute("DELETE FROM file_sync_conflicts WHERE attachment_id=?1 AND target_fingerprint=?2
                AND reason IN ('file_conflict','unknown_divergence')", params![id,target])?;
            Ok(())
        })
    }

    /// 读取文件同步最近一轮结果。
    ///
    /// 不存在返回 `None`；JSON 损坏返回 `Error`，绝不把损坏当作“没有历史结果”。
    pub fn get_file_sync_summary(&self) -> Result<Option<FileSyncSummary>> {
        self.with_conn(|conn| {
            let value = conn
                .query_row(
                    "SELECT value FROM sync_meta WHERE key = ?1",
                    [FILE_SYNC_LAST_SUMMARY_KEY],
                    |row| row.get::<_, String>(0),
                )
                .optional()?;
            value
                .map(|json| serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery))
                .transpose()
        })
    }

    /// 写入文件同步最近一轮结果（database 不决定状态与计数）。
    pub fn set_file_sync_summary(&self, summary: &FileSyncSummary) -> Result<()> {
        let value = serde_json::to_string(summary).map_err(|_| rusqlite::Error::InvalidQuery)?;
        self.set_sync_meta(FILE_SYNC_LAST_SUMMARY_KEY, &value)
    }

    /// Read current metadata, including tombstones and parent state.
    pub fn attachment_sync_snapshot(&self, id: &str) -> Result<Option<AttachmentSyncSnapshot>> {
        self.with_conn(|conn| {
            conn.query_row(
                &format!("{ATTACHMENT_SNAPSHOT_SQL} WHERE a.id=?1"),
                [id],
                map_attachment_snapshot,
            )
            .optional()
        })
    }

    /// Batch facts only; transfer decisions belong to services.
    pub fn attachment_sync_snapshots(&self) -> Result<Vec<AttachmentSyncSnapshot>> {
        self.with_conn(|conn| {
            conn.prepare(ATTACHMENT_SNAPSHOT_SQL)?
                .query_map([], map_attachment_snapshot)?
                .collect()
        })
    }

    /// 插入或更新附件文件对象冲突 / 未知版本分歧记录
    pub fn upsert_file_conflict(&self, conflict: &AttachmentFileConflict) -> Result<()> {
        let expected_key = object_key_from_attachment_id(&conflict.attachment_id)?;
        if conflict.object_key != expected_key {
            return Err(rusqlite::Error::InvalidQuery);
        }

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO file_sync_conflicts (
                    attachment_id, target_fingerprint, object_key,
                    remote_version, local_sha256, reason, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ON CONFLICT(attachment_id, target_fingerprint, reason) DO UPDATE SET
                    object_key = excluded.object_key,
                    remote_version = excluded.remote_version,
                    local_sha256 = excluded.local_sha256,
                    created_at = excluded.created_at",
                params![
                    conflict.attachment_id,
                    conflict.target_fingerprint,
                    conflict.object_key,
                    conflict.remote_version,
                    conflict.local_sha256,
                    conflict.reason,
                    conflict.created_at,
                ],
            )?;
            Ok(())
        })
    }

    /// 删除特定附件、特定文件库、特定原因的冲突记录
    #[cfg(test)]
    fn delete_file_conflict(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM file_sync_conflicts WHERE attachment_id = ?1 AND target_fingerprint = ?2 AND reason = ?3",
                params![attachment_id, target_fingerprint, reason],
            )?;
            Ok(())
        })
    }

    /// 列出特定文件库下的所有文件冲突记录
    pub fn list_file_conflicts(
        &self,
        target_fingerprint: &str,
    ) -> Result<Vec<AttachmentFileConflict>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, local_sha256, reason, created_at
                 FROM file_sync_conflicts WHERE target_fingerprint = ?1 ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([target_fingerprint], |row| {
                Ok(AttachmentFileConflict {
                    attachment_id: row.get(0)?,
                    target_fingerprint: row.get(1)?,
                    object_key: row.get(2)?,
                    remote_version: row.get(3)?,
                    local_sha256: row.get(4)?,
                    reason: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?;
            let mut conflicts = Vec::new();
            for item in rows {
                conflicts.push(item?);
            }
            Ok(conflicts)
        })
    }

    /// Count active-target conflicts and unresolved legacy recovery records.
    pub fn count_attachment_file_conflicts(&self) -> Result<usize> {
        self.with_conn(|conn| {
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM file_sync_conflicts WHERE (target_fingerprint=(SELECT value FROM sync_meta WHERE key='active_file_target') OR (target_fingerprint LIKE 'legacy:%' AND NOT EXISTS(SELECT 1 FROM sync_meta WHERE key='legacy_file_target:' || substr(target_fingerprint,8))))", [], |row| {
                row.get(0)
            })?;
            Ok(n as usize)
        })
    }

    /// List active-target conflicts and unresolved legacy recovery records.
    pub fn list_all_file_conflicts(&self) -> Result<Vec<AttachmentFileConflict>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, local_sha256, reason, created_at
                 FROM file_sync_conflicts WHERE (target_fingerprint=(SELECT value FROM sync_meta WHERE key='active_file_target') OR (target_fingerprint LIKE 'legacy:%' AND NOT EXISTS(SELECT 1 FROM sync_meta WHERE key='legacy_file_target:' || substr(target_fingerprint,8)))) ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(AttachmentFileConflict {
                    attachment_id: row.get(0)?,
                    target_fingerprint: row.get(1)?,
                    object_key: row.get(2)?,
                    remote_version: row.get(3)?,
                    local_sha256: row.get(4)?,
                    reason: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?;
            let mut conflicts = Vec::new();
            for item in rows {
                conflicts.push(item?);
            }
            Ok(conflicts)
        })
    }

    /// 获取特定附件在特定文件库下的所有冲突记录（如 file_conflict 与 unknown_divergence）
    pub fn get_attachment_file_conflicts(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
    ) -> Result<Vec<AttachmentFileConflict>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, local_sha256, reason, created_at
                 FROM file_sync_conflicts WHERE attachment_id = ?1 AND target_fingerprint = ?2 ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map(params![attachment_id, target_fingerprint], |row| {
                Ok(AttachmentFileConflict {
                    attachment_id: row.get(0)?,
                    target_fingerprint: row.get(1)?,
                    object_key: row.get(2)?,
                    remote_version: row.get(3)?,
                    local_sha256: row.get(4)?,
                    reason: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?;
            let mut conflicts = Vec::new();
            for item in rows {
                conflicts.push(item?);
            }
            Ok(conflicts)
        })
    }

    /// 插入或更新按需下载登记记录
    pub fn upsert_pending_download(&self, pending: &AttachmentPendingDownload) -> Result<()> {
        let expected_key = object_key_from_attachment_id(&pending.attachment_id)?;
        if pending.object_key != expected_key {
            return Err(rusqlite::Error::InvalidQuery);
        }

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO file_sync_downloads (
                    attachment_id, target_fingerprint, object_key,
                    remote_version, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(attachment_id, target_fingerprint) DO UPDATE SET
                    object_key = excluded.object_key,
                    remote_version = excluded.remote_version,
                    created_at = excluded.created_at",
                params![
                    pending.attachment_id,
                    pending.target_fingerprint,
                    pending.object_key,
                    pending.remote_version,
                    pending.created_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn register_attachment_download(
        &self,
        pending: &AttachmentPendingDownload,
        expected: &models::file_sync::AttachmentFileGuard,
    ) -> Result<()> {
        if pending.attachment_id != expected.attachment_id
            || pending.object_key != object_key_from_attachment_id(&pending.attachment_id)?
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.with_transaction(|tx| {
            let unchanged: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM attachments a JOIN literatures l ON l.id=a.literature_id
                 WHERE a.id=?1 AND a.version=?2 AND a.file_path=?3 AND a.is_deleted=0 AND l.is_deleted=0)",
                params![expected.attachment_id,expected.version,expected.file_path], |row| row.get(0),
            )?;
            if !unchanged { return Err(rusqlite::Error::QueryReturnedNoRows); }
            tx.execute(
                "INSERT INTO file_sync_downloads(attachment_id,target_fingerprint,object_key,remote_version,created_at)
                 VALUES(?1,?2,?3,?4,?5) ON CONFLICT(attachment_id,target_fingerprint)
                 DO UPDATE SET object_key=excluded.object_key,remote_version=excluded.remote_version,created_at=excluded.created_at",
                params![pending.attachment_id,pending.target_fingerprint,pending.object_key,pending.remote_version,pending.created_at],
            )?;
            tx.execute(
                "DELETE FROM file_sync_conflicts WHERE attachment_id=?1 AND target_fingerprint=?2
                 AND reason IN ('file_conflict','unknown_divergence')",
                params![pending.attachment_id,pending.target_fingerprint],
            )?;
            Ok(())
        })
    }

    /// 获取特定附件在特定文件库下的按需下载登记
    pub fn get_pending_download(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
    ) -> Result<Option<AttachmentPendingDownload>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, created_at
                 FROM file_sync_downloads WHERE attachment_id = ?1 AND target_fingerprint = ?2",
                params![attachment_id, target_fingerprint],
                |row| {
                    Ok(AttachmentPendingDownload {
                        attachment_id: row.get(0)?,
                        target_fingerprint: row.get(1)?,
                        object_key: row.get(2)?,
                        remote_version: row.get(3)?,
                        created_at: row.get(4)?,
                    })
                },
            )
            .optional()
        })
    }

    /// 删除特定附件在特定文件库下的按需下载登记
    #[cfg(test)]
    fn delete_pending_download(&self, attachment_id: &str, target_fingerprint: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM file_sync_downloads WHERE attachment_id = ?1 AND target_fingerprint = ?2",
                params![attachment_id, target_fingerprint],
            )?;
            Ok(())
        })
    }

    /// 列出特定文件库下的所有按需下载登记记录（仅供本 crate 的测试断言）。
    #[cfg(test)]
    fn list_pending_downloads(
        &self,
        target_fingerprint: &str,
    ) -> Result<Vec<AttachmentPendingDownload>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT attachment_id, target_fingerprint, object_key, remote_version, created_at
                 FROM file_sync_downloads WHERE target_fingerprint = ?1 ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([target_fingerprint], |row| {
                Ok(AttachmentPendingDownload {
                    attachment_id: row.get(0)?,
                    target_fingerprint: row.get(1)?,
                    object_key: row.get(2)?,
                    remote_version: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })?;
            let mut pendings = Vec::new();
            for item in rows {
                pendings.push(item?);
            }
            Ok(pendings)
        })
    }

    /// 单事务原子删除特定文件库的所有状态（包括 binding、baselines、conflicts 与 pending_downloads）
    pub fn reset_file_target_state(&self, target_fingerprint: &str) -> Result<()> {
        self.with_transaction(|tx| {
            tx.execute(
                "DELETE FROM file_sync_baselines WHERE target_fingerprint = ?1",
                [target_fingerprint],
            )?;
            tx.execute(
                "DELETE FROM file_sync_conflicts WHERE target_fingerprint = ?1",
                [target_fingerprint],
            )?;
            tx.execute(
                "DELETE FROM file_sync_downloads WHERE target_fingerprint = ?1",
                [target_fingerprint],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_db() -> Database {
        let db = Database::new(":memory:").unwrap();
        db.with_conn(|conn| {
            conn.execute("INSERT OR IGNORE INTO literatures(id,title,type) VALUES('lit-1','Paper','article')", [])?;
            Ok(())
        }).unwrap();
        db
    }

    #[test]
    fn valid_uuid_object_key_is_stable() {
        let id = "550e8400-e29b-41d4-a716-446655440000";
        let key1 = object_key_from_attachment_id(id).unwrap();
        let key2 = object_key_from_attachment_id(id).unwrap();
        assert_eq!(key1, "objects/v1/550e8400-e29b-41d4-a716-446655440000");
        assert_eq!(key1, key2);
    }

    #[test]
    fn different_attachment_ids_produce_different_object_keys() {
        let id1 = "550e8400-e29b-41d4-a716-446655440000";
        let id2 = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";
        let key1 = object_key_from_attachment_id(id1).unwrap();
        let key2 = object_key_from_attachment_id(id2).unwrap();
        assert_ne!(key1, key2);
    }

    #[test]
    fn object_key_rejects_empty_path_like_and_non_uuid_ids() {
        assert!(object_key_from_attachment_id("").is_err());
        assert!(object_key_from_attachment_id("   ").is_err());
        assert!(object_key_from_attachment_id("not-a-uuid").is_err());
        assert!(object_key_from_attachment_id("../550e8400-e29b-41d4-a716-446655440000").is_err());
        assert!(object_key_from_attachment_id("550e8400-e29b-41d4-a716-446655440000/sub").is_err());
        assert!(object_key_from_attachment_id("550e8400-e29b-41d4-a716-446655440000\0").is_err());
        assert!(object_key_from_attachment_id("550e8400-e29b-41d4-a716-446655440000\n").is_err());
    }

    #[test]
    fn object_key_does_not_depend_on_display_filename_or_content_hash() {
        let id = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";
        let key = object_key_from_attachment_id(id).unwrap();
        assert_eq!(key, "objects/v1/a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11");
        assert!(!key.contains(".pdf"));
        assert!(!key.contains("sha256"));
    }

    #[test]
    fn baseline_is_scoped_by_target_fingerprint() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let object_key = format!("objects/v1/{att_id}");

        let baseline_a = AttachmentFileBaseline {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: object_key.clone(),
            remote_version: "v-a1".to_string(),
            local_sha256: "hash-a".to_string(),
            local_presence: true,
            last_success_at: 1000,
        };

        let baseline_b = AttachmentFileBaseline {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-B".to_string(),
            object_key: object_key.clone(),
            remote_version: "v-b1".to_string(),
            local_sha256: "hash-b".to_string(),
            local_presence: false,
            last_success_at: 2000,
        };

        db.upsert_attachment_file_baseline(&baseline_a).unwrap();
        db.upsert_attachment_file_baseline(&baseline_b).unwrap();

        let read_a = db
            .get_attachment_file_baseline(att_id, "flib-A")
            .unwrap()
            .unwrap();
        let read_b = db
            .get_attachment_file_baseline(att_id, "flib-B")
            .unwrap()
            .unwrap();

        assert_eq!(read_a.remote_version, "v-a1");
        assert_eq!(read_a.local_sha256, "hash-a");
        assert!(read_a.local_presence);

        assert_eq!(read_b.remote_version, "v-b1");
        assert_eq!(read_b.local_sha256, "hash-b");
        assert!(!read_b.local_presence);
    }

    #[test]
    fn baseline_rejects_object_key_for_another_attachment() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let wrong_key = "objects/v1/6ba7b810-9dad-11d1-80b4-00c04fd430c8";

        let baseline = AttachmentFileBaseline {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: wrong_key.to_string(),
            remote_version: "v1".to_string(),
            local_sha256: "hash".to_string(),
            local_presence: true,
            last_success_at: 1000,
        };

        let result = db.upsert_attachment_file_baseline(&baseline);
        assert!(result.is_err());
    }

    #[test]
    fn apply_successful_operations_test() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let file_lib_id = "flib-test-ops";
        let obj_key = format!("objects/v1/{att_id}");

        // 插入测试 Attachment
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attachments (
                    id, literature_id, file_name, file_path, file_size,
                    mime_type, hash, is_dirty, version, is_deleted,
                    created_at, updated_at
                ) VALUES (?1, 'lit-1', 'paper.pdf', '/old/path/paper.pdf', 1024, 'application/pdf', 'oldhash', 0, 1, 0, 100, 100)",
                params![att_id],
            )?;
            Ok(())
        })
        .unwrap();

        // 1. Seed a confirmed baseline
        db.upsert_attachment_file_baseline(&AttachmentFileBaseline {
            attachment_id: att_id.into(),
            target_fingerprint: file_lib_id.into(),
            object_key: obj_key.clone(),
            remote_version: "v-etag-1".into(),
            local_sha256: "sha256-1".into(),
            local_presence: true,
            last_success_at: 100,
        })
        .unwrap();
        let bl = db
            .get_attachment_file_baseline(att_id, file_lib_id)
            .unwrap()
            .unwrap();
        assert_eq!(bl.remote_version, "v-etag-1");
        assert_eq!(bl.local_sha256, "sha256-1");
        assert!(bl.local_presence);

        // 2. apply_prepared_attachment_success
        db.apply_attachment_success(
            file_lib_id,
            &obj_key,
            "v-etag-2",
            "sha256-2",
            "/new/path/paper.pdf",
            &{
                let snapshot = db.attachment_sync_snapshot(att_id).unwrap().unwrap();
                models::file_sync::AttachmentFileGuard {
                    attachment_id: snapshot.id,
                    version: snapshot.version,
                    file_path: snapshot.file_path,
                }
            },
            None,
            None,
        )
        .unwrap();
        let bl2 = db
            .get_attachment_file_baseline(att_id, file_lib_id)
            .unwrap()
            .unwrap();
        assert_eq!(bl2.remote_version, "v-etag-2");
        assert_eq!(bl2.local_sha256, "sha256-2");

        // 检查 Attachment 表中 file_path 和 hash 更新，但 is_dirty, version, is_deleted 未改变
        let att = db.get_attachment(att_id).unwrap().unwrap();
        assert_eq!(att.file_path, "/new/path/paper.pdf");
        assert_eq!(att.hash.as_deref(), Some("sha256-2"));
        assert!(!att.is_dirty);
        assert_eq!(att.version, 1);
        assert!(!att.is_deleted);

        // 3. apply_successful_delete
        db.apply_successful_delete(
            att_id,
            file_lib_id,
            &db.attachment_sync_snapshot(att_id).unwrap().unwrap(),
        )
        .unwrap();
        assert!(
            db.get_attachment_file_baseline(att_id, file_lib_id)
                .unwrap()
                .is_none()
        );
        // Attachment 依然保留
        assert!(db.get_attachment(att_id).unwrap().is_some());
    }

    #[test]
    fn apply_prepared_attachment_success_is_atomic_and_preserves_sync_fields() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attachments (
                    id, literature_id, file_name, file_path, file_size,
                    mime_type, hash, is_dirty, version, is_deleted,
                    created_at, updated_at
                ) VALUES (?1, 'lit-1', 'paper.pdf', '/old/path/paper.pdf', 1024, 'application/pdf', 'oldhash', 1, 7, 0, 100, 100)",
                params![att_id],
            )?;
            Ok(())
        })
        .unwrap();

        // 同时在两个库中登记待处理状态，并写入过期冲突
        db.upsert_pending_download(&AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            created_at: 100,
        })
        .unwrap();
        db.upsert_pending_download(&AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-B".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            created_at: 100,
        })
        .unwrap();
        db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            local_sha256: "oldhash".to_string(),
            reason: "unknown_divergence".to_string(),
            created_at: 100,
        })
        .unwrap();

        db.apply_attachment_success(
            "flib-A",
            &obj_key,
            "v2",
            "sha256-new",
            "/new/path/paper.pdf",
            &{
                let snapshot = db.attachment_sync_snapshot(att_id).unwrap().unwrap();
                models::file_sync::AttachmentFileGuard {
                    attachment_id: snapshot.id,
                    version: snapshot.version,
                    file_path: snapshot.file_path,
                }
            },
            None,
            None,
        )
        .unwrap();

        let baseline = db
            .get_attachment_file_baseline(att_id, "flib-A")
            .unwrap()
            .unwrap();
        assert_eq!(baseline.remote_version, "v2");
        assert_eq!(baseline.local_sha256, "sha256-new");

        // 当前库的 pending 与 conflict 被清除
        assert!(db.get_pending_download(att_id, "flib-A").unwrap().is_none());
        assert!(
            db.get_attachment_file_conflicts(att_id, "flib-A")
                .unwrap()
                .is_empty()
        );
        // 另一个文件库的状态不受影响
        assert!(db.get_pending_download(att_id, "flib-B").unwrap().is_some());

        // 路径修复不得改变 version / is_dirty / is_deleted
        let att = db.get_attachment(att_id).unwrap().unwrap();
        assert_eq!(att.file_path, "/new/path/paper.pdf");
        assert_eq!(att.hash.as_deref(), Some("sha256-new"));
        assert!(att.is_dirty);
        assert_eq!(att.version, 7);
        assert!(!att.is_deleted);
    }

    #[test]
    fn apply_prepared_attachment_success_rolls_back_when_conflict_delete_fails() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attachments (
                    id, literature_id, file_name, file_path, file_size,
                    mime_type, hash, is_dirty, version, is_deleted,
                    created_at, updated_at
                ) VALUES (?1, 'lit-1', 'paper.pdf', '/old/path/paper.pdf', 1024, 'application/pdf', 'oldhash', 0, 1, 0, 100, 100)",
                params![att_id],
            )?;
            Ok(())
        })
        .unwrap();
        db.upsert_pending_download(&AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-atomic".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            created_at: 100,
        })
        .unwrap();

        db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-atomic".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            local_sha256: "oldhash".to_string(),
            reason: "unknown_divergence".to_string(),
            created_at: 100,
        })
        .unwrap();

        // 注入确定性失败：删除冲突记录时触发器报错
        db.with_conn(|conn| {
            conn.execute(
                "CREATE TRIGGER IF NOT EXISTS inject_conflict_delete_failure
                 BEFORE DELETE ON file_sync_conflicts
                 BEGIN
                     SELECT RAISE(ABORT, 'injected conflict delete failure');
                 END;",
                [],
            )?;
            Ok(())
        })
        .unwrap();

        let result = db.apply_attachment_success(
            "flib-atomic",
            &obj_key,
            "v2",
            "sha256-new",
            "/new/path/paper.pdf",
            &{
                let snapshot = db.attachment_sync_snapshot(att_id).unwrap().unwrap();
                models::file_sync::AttachmentFileGuard {
                    attachment_id: snapshot.id,
                    version: snapshot.version,
                    file_path: snapshot.file_path,
                }
            },
            None,
            None,
        );
        assert!(
            result.is_err(),
            "冲突清理失败必须让整个事务失败，不能返回成功"
        );

        // 事务回滚：pending 保留、baseline 不建立、Attachment 路径不变
        assert!(
            db.get_pending_download(att_id, "flib-atomic")
                .unwrap()
                .is_some(),
            "pending 必须保留"
        );
        assert!(
            db.get_attachment_file_baseline(att_id, "flib-atomic")
                .unwrap()
                .is_none(),
            "baseline 必须未建立"
        );
        let att = db.get_attachment(att_id).unwrap().unwrap();
        assert_eq!(att.file_path, "/old/path/paper.pdf");
    }

    #[test]
    fn file_conflict_crud_and_reason_coexistence() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        let conflict1 = AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            local_sha256: "hash1".to_string(),
            reason: "file_conflict".to_string(),
            created_at: 100,
        };

        // 1. upsert 后 list 能取回且字段一致
        db.upsert_file_conflict(&conflict1).unwrap();
        let list1 = db.list_file_conflicts("flib-A").unwrap();
        assert_eq!(list1.len(), 1);
        assert_eq!(list1[0], conflict1);

        // 再次 upsert 同 reason 覆盖（数量不变）
        let conflict1_updated = AttachmentFileConflict {
            remote_version: "v2".to_string(),
            local_sha256: "hash2".to_string(),
            created_at: 200,
            ..conflict1.clone()
        };
        db.upsert_file_conflict(&conflict1_updated).unwrap();
        let list1_updated = db.list_file_conflicts("flib-A").unwrap();
        assert_eq!(list1_updated.len(), 1);
        assert_eq!(list1_updated[0], conflict1_updated);

        // 2. 不同 reason 可并存（file_conflict 与 unknown_divergence 各一条）
        let conflict2 = AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v3".to_string(),
            local_sha256: "".to_string(),
            reason: "unknown_divergence".to_string(),
            created_at: 300,
        };
        db.upsert_file_conflict(&conflict2).unwrap();
        let list2 = db.list_file_conflicts("flib-A").unwrap();
        assert_eq!(list2.len(), 2);
        assert_eq!(list2[0], conflict1_updated);
        assert_eq!(list2[1], conflict2);

        // 3. delete_file_conflict 删除单条；删除不存在记录返回 Ok 无副作用
        db.delete_file_conflict(att_id, "flib-A", "file_conflict")
            .unwrap();
        let list3 = db.list_file_conflicts("flib-A").unwrap();
        assert_eq!(list3.len(), 1);
        assert_eq!(list3[0], conflict2);

        db.delete_file_conflict(att_id, "flib-A", "non_existent_reason")
            .unwrap();
        let list3_again = db.list_file_conflicts("flib-A").unwrap();
        assert_eq!(list3_again.len(), 1);
    }

    #[test]
    fn pending_download_crud_and_overwrite() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        let pending = AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v1".to_string(),
            created_at: 100,
        };

        // 4. upsert_pending_download 后 get_pending_download 取回；再次 upsert 覆盖
        db.upsert_pending_download(&pending).unwrap();
        let got = db.get_pending_download(att_id, "flib-A").unwrap();
        assert_eq!(got, Some(pending.clone()));

        let pending_updated = AttachmentPendingDownload {
            remote_version: "v2".to_string(),
            created_at: 200,
            ..pending.clone()
        };
        db.upsert_pending_download(&pending_updated).unwrap();
        let got_updated = db.get_pending_download(att_id, "flib-A").unwrap();
        assert_eq!(got_updated, Some(pending_updated));

        // 5. delete_pending_download 删除后 get_pending_download 返回 None
        db.delete_pending_download(att_id, "flib-A").unwrap();
        let got_none = db.get_pending_download(att_id, "flib-A").unwrap();
        assert_eq!(got_none, None);
    }

    #[test]
    fn list_queries_are_scoped_by_target_fingerprint() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        // 6. list_pending_downloads / list_file_conflicts 限定在指定 target_fingerprint，不跨库返回
        db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v-a".to_string(),
            local_sha256: "hash-a".to_string(),
            reason: "file_conflict".to_string(),
            created_at: 100,
        })
        .unwrap();
        db.upsert_file_conflict(&AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-B".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v-b".to_string(),
            local_sha256: "hash-b".to_string(),
            reason: "file_conflict".to_string(),
            created_at: 200,
        })
        .unwrap();

        db.upsert_pending_download(&AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v-a".to_string(),
            created_at: 100,
        })
        .unwrap();
        db.upsert_pending_download(&AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-B".to_string(),
            object_key: obj_key.clone(),
            remote_version: "v-b".to_string(),
            created_at: 200,
        })
        .unwrap();

        let conflicts_a = db.list_file_conflicts("flib-A").unwrap();
        let conflicts_b = db.list_file_conflicts("flib-B").unwrap();
        assert_eq!(conflicts_a.len(), 1);
        assert_eq!(conflicts_a[0].target_fingerprint, "flib-A");
        assert_eq!(conflicts_b.len(), 1);
        assert_eq!(conflicts_b[0].target_fingerprint, "flib-B");

        let pending_a = db.list_pending_downloads("flib-A").unwrap();
        let pending_b = db.list_pending_downloads("flib-B").unwrap();
        assert_eq!(pending_a.len(), 1);
        assert_eq!(pending_a[0].target_fingerprint, "flib-A");
        assert_eq!(pending_b.len(), 1);
        assert_eq!(pending_b[0].target_fingerprint, "flib-B");
    }

    #[test]
    fn object_key_mismatch_validation_in_conflict_and_pending() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let wrong_key = "objects/v1/6ba7b810-9dad-11d1-80b4-00c04fd430c8";

        // 8. 校验 object_key_from_attachment_id 不匹配时，upsert_file_conflict / upsert_pending_download 返回 Err
        let conflict = AttachmentFileConflict {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: wrong_key.to_string(),
            remote_version: "v1".to_string(),
            local_sha256: "hash".to_string(),
            reason: "file_conflict".to_string(),
            created_at: 100,
        };
        assert!(db.upsert_file_conflict(&conflict).is_err());

        let pending = AttachmentPendingDownload {
            attachment_id: att_id.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: wrong_key.to_string(),
            remote_version: "v1".to_string(),
            created_at: 100,
        };
        assert!(db.upsert_pending_download(&pending).is_err());
    }

    // ---------- 阶段 4：FileSyncSummary 持久化 ----------

    fn sample_summary(run_id: &str, state: &str) -> FileSyncSummary {
        FileSyncSummary {
            failure: None,
            problems: Vec::new(),
            uploaded: 1,
            downloaded: 2,
            deleted: 3,
            skipped: 4,
            waiting: 5,
            pending_download: 6,
            unrecoverable_missing: 7,
            conflicts: 8,
            unknown_divergence: 9,
            failures: 10,
            state: state.to_string(),
            reason: Some("backend_unavailable".to_string()),
            run_id: run_id.to_string(),
            target_fingerprint: Some("flib-A".to_string()),
            updated_at: 1700000000,
        }
    }

    #[test]
    fn file_sync_summary_round_trip_persists_every_counter() {
        let db = create_test_db();
        let summary = sample_summary("run-abc12345", "partial_failure");

        db.set_file_sync_summary(&summary).unwrap();
        let loaded = db.get_file_sync_summary().unwrap().unwrap();

        assert_eq!(loaded, summary);
        assert_eq!(loaded.uploaded, 1);
        assert_eq!(loaded.downloaded, 2);
        assert_eq!(loaded.deleted, 3);
        assert_eq!(loaded.skipped, 4);
        assert_eq!(loaded.waiting, 5);
        assert_eq!(loaded.pending_download, 6);
        assert_eq!(loaded.unrecoverable_missing, 7);
        assert_eq!(loaded.conflicts, 8);
        assert_eq!(loaded.unknown_divergence, 9);
        assert_eq!(loaded.failures, 10);
        assert_eq!(loaded.state, "partial_failure");
        assert_eq!(loaded.reason.as_deref(), Some("backend_unavailable"));
        assert_eq!(loaded.run_id, "run-abc12345");
        assert_eq!(loaded.target_fingerprint.as_deref(), Some("flib-A"));
        assert_eq!(loaded.updated_at, 1700000000);
    }

    #[test]
    fn file_sync_summary_absent_returns_none() {
        let db = create_test_db();
        assert!(db.get_file_sync_summary().unwrap().is_none());
    }

    #[test]
    fn file_sync_summary_corrupt_json_returns_error_not_none() {
        let db = create_test_db();
        db.set_sync_meta(FILE_SYNC_LAST_SUMMARY_KEY, "{not-valid-json")
            .unwrap();

        // 损坏必须报错，不能被当作“没有历史结果”
        let result = db.get_file_sync_summary();
        assert!(result.is_err(), "JSON 损坏必须返回 Error，不能当作 None");
    }

    #[test]
    fn file_sync_summary_overwrite_replaces_previous_result() {
        let db = create_test_db();
        db.set_file_sync_summary(&sample_summary("run-1", "complete"))
            .unwrap();
        db.set_file_sync_summary(&sample_summary("run-2", "error"))
            .unwrap();

        let loaded = db.get_file_sync_summary().unwrap().unwrap();
        assert_eq!(loaded.run_id, "run-2");
        assert_eq!(loaded.state, "error");
    }

    // ---------- 阶段 4：确认状态快照 ----------

    fn insert_attachment_snapshot_fixture(db: &Database, id: &str, version: i64, is_deleted: i64) {
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO attachments (
                    id, literature_id, file_name, file_path, file_size,
                    mime_type, hash, version, is_deleted, created_at, updated_at
                 ) VALUES (?1, 'lit-1', 'paper.pdf', '/dir/paper.pdf', 1024,
                    'application/pdf', 'h', ?2, ?3, 100, 100)",
                params![id, version, is_deleted],
            )?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn local_file_cache_is_conditioned_on_attachment_version_and_path() {
        let db = create_test_db();
        let id = "550e8400-e29b-41d4-a716-446655440000";
        insert_attachment_snapshot_fixture(&db, id, 3, 0);
        let cache = LocalFileCache {
            file_size: 42,
            modified_secs: 123,
            modified_nanos: 456,
            sha256: "digest".into(),
        };
        assert!(
            !db.cache_attachment_local_file(id, 2, "/dir/paper.pdf", &cache)
                .unwrap()
        );
        assert!(
            !db.cache_attachment_local_file(id, 3, "/old.pdf", &cache)
                .unwrap()
        );
        assert!(
            db.cache_attachment_local_file(id, 3, "/dir/paper.pdf", &cache)
                .unwrap()
        );
        assert_eq!(
            db.attachment_sync_snapshot(id)
                .unwrap()
                .unwrap()
                .local_file_cache,
            Some(cache)
        );
        db.with_conn(|conn| {
            conn.execute("UPDATE attachments SET version=version+1 WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
        assert!(
            db.attachment_sync_snapshot(id)
                .unwrap()
                .unwrap()
                .local_file_cache
                .is_some()
        );
        assert!(
            !db.cache_attachment_local_file(
                id,
                3,
                "/dir/paper.pdf",
                &LocalFileCache {
                    file_size: 1,
                    modified_secs: 1,
                    modified_nanos: 0,
                    sha256: "stale".into(),
                }
            )
            .unwrap()
        );
        db.with_conn(|conn| {
            conn.execute("UPDATE attachments SET version=2 WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
        assert!(
            db.attachment_sync_snapshot(id)
                .unwrap()
                .unwrap()
                .local_file_cache
                .is_none()
        );
    }

    #[test]
    fn local_file_cache_survives_database_reopen() {
        let path =
            std::env::temp_dir().join(format!("lumen-file-cache-{}.db", uuid::Uuid::new_v4()));
        let id = "550e8400-e29b-41d4-a716-446655440000";
        let cache = LocalFileCache {
            file_size: 42,
            modified_secs: 123,
            modified_nanos: 456,
            sha256: "digest".into(),
        };
        {
            let db = Database::new(&path).unwrap();
            db.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO literatures(id,title,type) VALUES('lit-1','Paper','article')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
            insert_attachment_snapshot_fixture(&db, id, 3, 0);
            assert!(
                db.cache_attachment_local_file(id, 3, "/dir/paper.pdf", &cache)
                    .unwrap()
            );
        }
        let db = Database::new(&path).unwrap();
        assert_eq!(
            db.attachment_sync_snapshot(id)
                .unwrap()
                .unwrap()
                .local_file_cache,
            Some(cache)
        );
        drop(db);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn uploaded_size_and_cache_commit_with_baseline_and_guard() {
        let db = create_test_db();
        let id = "550e8400-e29b-41d4-a716-446655440000";
        insert_attachment_snapshot_fixture(&db, id, 3, 0);
        db.with_conn(|conn| {
            conn.execute("UPDATE attachments SET is_dirty=0 WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
        let cache = LocalFileCache {
            file_size: 42,
            modified_secs: 123,
            modified_nanos: 456,
            sha256: "digest".into(),
        };
        let guard = models::file_sync::AttachmentFileGuard {
            attachment_id: id.into(),
            version: 3,
            file_path: "/dir/paper.pdf".into(),
        };
        let key = format!("objects/v1/{id}");
        db.apply_attachment_success(
            "target",
            &key,
            "v1",
            "digest",
            &guard.file_path,
            &guard,
            Some(&cache),
            Some(42),
        )
        .unwrap();
        let attachment = db.get_attachment(id).unwrap().unwrap();
        assert_eq!(attachment.file_size, 42);
        assert_eq!(attachment.version, 4);
        assert!(attachment.is_dirty);
        let snapshot = db.attachment_sync_snapshot(id).unwrap().unwrap();
        assert_eq!(snapshot.local_file_cache, Some(cache));
        assert_eq!(
            db.get_attachment_file_baseline(id, "target")
                .unwrap()
                .unwrap()
                .local_sha256,
            "digest"
        );
        assert!(
            db.apply_attachment_success(
                "target",
                &key,
                "v2",
                "digest",
                &guard.file_path,
                &guard,
                None,
                Some(42)
            )
            .is_err()
        );
        assert_eq!(
            db.get_attachment_file_baseline(id, "target")
                .unwrap()
                .unwrap()
                .remote_version,
            "v1"
        );
    }

    #[test]
    fn downloaded_file_cache_does_not_mark_shared_size_dirty() {
        let db = create_test_db();
        let id = "550e8400-e29b-41d4-a716-446655440000";
        insert_attachment_snapshot_fixture(&db, id, 3, 0);
        db.with_conn(|conn| {
            conn.execute("UPDATE attachments SET is_dirty=0 WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
        let cache = LocalFileCache {
            file_size: 42,
            modified_secs: 123,
            modified_nanos: 456,
            sha256: "digest".into(),
        };
        let guard = models::file_sync::AttachmentFileGuard {
            attachment_id: id.into(),
            version: 3,
            file_path: "/dir/paper.pdf".into(),
        };
        db.apply_attachment_success(
            "target",
            &format!("objects/v1/{id}"),
            "v1",
            "digest",
            &guard.file_path,
            &guard,
            Some(&cache),
            None,
        )
        .unwrap();
        let attachment = db.get_attachment(id).unwrap().unwrap();
        assert_eq!(attachment.file_size, 1024);
        assert!(!attachment.is_dirty);
        assert_eq!(attachment.version, 3);
        assert_eq!(
            db.attachment_sync_snapshot(id)
                .unwrap()
                .unwrap()
                .local_file_cache,
            Some(cache)
        );
    }

    #[test]
    fn unchanged_attachment_update_preserves_dirty_and_version() {
        let db = create_test_db();
        let id = "550e8400-e29b-41d4-a716-446655440000";
        insert_attachment_snapshot_fixture(&db, id, 3, 0);
        let attachment = db.get_attachment(id).unwrap().unwrap();
        assert!(attachment.is_dirty);
        db.with_conn(|conn| Database::update_attachment_conn(conn, &attachment, false, 4, 200))
            .unwrap();
        let saved = db.get_attachment(id).unwrap().unwrap();
        assert!(saved.is_dirty);
        assert_eq!(saved.version, 3);
        assert_eq!(saved.updated_at, attachment.updated_at);
    }

    #[test]
    fn attachment_sync_snapshots_expose_parent_and_version_fields() {
        let db = create_test_db();
        let first = "550e8400-e29b-41d4-a716-446655440000";
        let second = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";
        insert_attachment_snapshot_fixture(&db, first, 3, 0);
        insert_attachment_snapshot_fixture(&db, second, 5, 0);

        let snapshots = db.attachment_sync_snapshots().unwrap();
        assert_eq!(snapshots.len(), 2);

        let c = snapshots.iter().find(|s| s.id == first).unwrap();
        assert_eq!(c.version, 3);
        assert_eq!(c.literature_id, "lit-1");
        assert_eq!(c.literature_deleted, Some(false));
        assert!(!c.is_deleted);

        let u = snapshots.iter().find(|s| s.id == second).unwrap();
        assert_eq!(u.version, 5);
    }

    #[test]
    fn attachment_sync_snapshots_include_tombstones() {
        let db = create_test_db();
        let active = "550e8400-e29b-41d4-a716-446655440000";
        let tombstone = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";
        insert_attachment_snapshot_fixture(&db, active, 2, 0);
        insert_attachment_snapshot_fixture(&db, tombstone, 4, 1);

        let snapshots = db.attachment_sync_snapshots().unwrap();
        let d = snapshots.iter().find(|s| s.id == active).unwrap();
        assert!(!d.is_deleted);

        let t = snapshots.iter().find(|s| s.id == tombstone).unwrap();
        assert!(t.is_deleted);
    }

    #[test]
    fn reset_file_target_state_clears_all_records_and_is_atomic() {
        let db = create_test_db();
        let att_id = "550e8400-e29b-41d4-a716-446655440000";
        let obj_key = format!("objects/v1/{att_id}");

        // 准备 A 库和 B 库的数据
        for lib in ["flib-A", "flib-B"] {
            db.upsert_attachment_file_baseline(&AttachmentFileBaseline {
                attachment_id: att_id.to_string(),
                target_fingerprint: lib.to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: "hash".to_string(),
                local_presence: true,
                last_success_at: 100,
            })
            .unwrap();

            db.upsert_file_conflict(&AttachmentFileConflict {
                attachment_id: att_id.to_string(),
                target_fingerprint: lib.to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                local_sha256: "hash".to_string(),
                reason: "file_conflict".to_string(),
                created_at: 100,
            })
            .unwrap();

            db.upsert_pending_download(&AttachmentPendingDownload {
                attachment_id: att_id.to_string(),
                target_fingerprint: lib.to_string(),
                object_key: obj_key.clone(),
                remote_version: "v1".to_string(),
                created_at: 100,
            })
            .unwrap();
        }

        // 7. reset_file_target_state("flib-A") 同时清空 A 的 conflicts + pending + baselines，但不影响 B 库
        db.reset_file_target_state("flib-A").unwrap();
        assert!(
            db.get_attachment_file_baseline(att_id, "flib-A")
                .unwrap()
                .is_none()
        );
        assert!(db.list_file_conflicts("flib-A").unwrap().is_empty());
        assert!(db.list_pending_downloads("flib-A").unwrap().is_empty());
        assert!(
            db.get_attachment_file_baseline(att_id, "flib-B")
                .unwrap()
                .is_some()
        );
        assert_eq!(db.list_file_conflicts("flib-B").unwrap().len(), 1);
        assert_eq!(db.list_pending_downloads("flib-B").unwrap().len(), 1);

        // 注入 Trigger 强制冲突表 DELETE 失败时，整个状态（含 baseline、pending、conflict）保留
        db.with_conn(|conn| {
            conn.execute(
                "CREATE TRIGGER fail_conflicts_delete BEFORE DELETE ON file_sync_conflicts
                 BEGIN
                     SELECT RAISE(ABORT, 'injected conflict delete failure');
                 END;",
                [],
            )?;
            Ok(())
        })
        .unwrap();

        let result = db.reset_file_target_state("flib-B");
        assert!(result.is_err());
        assert!(
            db.get_attachment_file_baseline(att_id, "flib-B")
                .unwrap()
                .is_some()
        );
        assert_eq!(db.list_file_conflicts("flib-B").unwrap().len(), 1);
        assert_eq!(db.list_pending_downloads("flib-B").unwrap().len(), 1);
    }

    #[test]
    fn reset_file_target_state_removes_only_target_and_its_baselines() {
        let db = create_test_db();
        let att1 = "550e8400-e29b-41d4-a716-446655440000";
        let att2 = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";

        db.upsert_attachment_file_baseline(&AttachmentFileBaseline {
            attachment_id: att1.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: format!("objects/v1/{att1}"),
            remote_version: "v-a1".to_string(),
            local_sha256: "hash1".to_string(),
            local_presence: true,
            last_success_at: 1000,
        })
        .unwrap();

        db.upsert_attachment_file_baseline(&AttachmentFileBaseline {
            attachment_id: att2.to_string(),
            target_fingerprint: "flib-A".to_string(),
            object_key: format!("objects/v1/{att2}"),
            remote_version: "v-a2".to_string(),
            local_sha256: "hash2".to_string(),
            local_presence: true,
            last_success_at: 1000,
        })
        .unwrap();

        db.upsert_attachment_file_baseline(&AttachmentFileBaseline {
            attachment_id: att1.to_string(),
            target_fingerprint: "flib-B".to_string(),
            object_key: format!("objects/v1/{att1}"),
            remote_version: "v-b1".to_string(),
            local_sha256: "hash1".to_string(),
            local_presence: true,
            last_success_at: 2000,
        })
        .unwrap();

        // Delete flib-A
        db.reset_file_target_state("flib-A").unwrap();

        // Verify flib-A is completely gone
        assert!(
            db.get_attachment_file_baseline(att1, "flib-A")
                .unwrap()
                .is_none()
        );
        assert!(
            db.get_attachment_file_baseline(att2, "flib-A")
                .unwrap()
                .is_none()
        );

        // Verify flib-B is untouched
        assert!(
            db.get_attachment_file_baseline(att1, "flib-B")
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn webdav_setup_pending_survives_reopen_and_auxiliary_state_cleanup() {
        let path =
            std::env::temp_dir().join(format!("lumen-webdav-pending-{}.db", uuid::Uuid::new_v4()));
        {
            let db = Database::new(&path).unwrap();
            assert!(!db.webdav_setup_pending().unwrap());
            db.set_webdav_setup_pending(true).unwrap();
            db.reset_file_target_state("test-target").unwrap();
            assert!(db.webdav_setup_pending().unwrap());
        }
        {
            let db = Database::new(&path).unwrap();
            assert!(db.webdav_setup_pending().unwrap());
            db.set_webdav_setup_pending(false).unwrap();
        }
        assert!(
            !Database::new(&path)
                .unwrap()
                .webdav_setup_pending()
                .unwrap()
        );
        std::fs::remove_file(path).unwrap();
    }
}
