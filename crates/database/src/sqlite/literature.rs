use super::Database;
use anyhow::anyhow;
use chrono::Local;
use log::{debug, info, warn};
use models::constructors::*;
use models::{
    Attachment, Author, DEFAULT_TAG_COLOR, DuplicateCandidate, Literature, Publication,
    PublicationType,
};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use uuid::Uuid;

type AuthorRelationTuple = (String, String, Option<i32>, bool, i32);
type CommonRelationTuple = (String, String, bool, i32);

impl Database {
    /// Restore the existing soft-deleted rows, retaining the original best-effort semantics.
    pub fn restore_literature_rows(db_path: &std::path::Path, id: &str) {
        let now = chrono::Local::now().timestamp();
        if let Ok(conn) = rusqlite::Connection::open(db_path) {
            let _ = conn.execute(
            "UPDATE literatures SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
            rusqlite::params![now, id],
        );
            let _ = conn.execute(
            "UPDATE attachments SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
            rusqlite::params![now, id],
        );
            let _ = conn.execute(
            "UPDATE annotations SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE document_id = ?2 OR document_id LIKE ?3",
            rusqlite::params![now, id, format!("{id}::%")],
        );
            let _ = conn.execute(
            "UPDATE literature_authors SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
            rusqlite::params![now, id],
        );
            let _ = conn.execute(
            "UPDATE literature_tags SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
            rusqlite::params![now, id],
        );
            let _ = conn.execute(
            "UPDATE literature_notes SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
            rusqlite::params![now, id],
        );
        }
    }

    /// Load only the fields needed by duplicate detection, without expanding literature relations.
    pub fn get_duplicate_candidates(&self) -> Result<Vec<DuplicateCandidate>> {
        self.with_conn(|conn| {
            let mut statement = conn.prepare(
                "SELECT l.id, l.title, l.doi, l.arxiv_id, l.url
                 FROM literatures l
                 WHERE l.is_deleted = 0
                   AND NOT EXISTS (
                       SELECT 1 FROM literature_folders lf
                       WHERE lf.literature_id = l.id
                         AND lf.folder_id = ?1
                         AND lf.is_deleted = 0
                   )",
            )?;
            let rows = statement.query_map([models::ids::FOLDER_TRASH], |row| {
                Ok(DuplicateCandidate {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    doi: row.get(2)?,
                    arxiv_id: row.get(3)?,
                    url: row.get(4)?,
                })
            })?;
            let mut candidates = Vec::new();
            for r in rows {
                candidates.push(r?);
            }
            Ok(candidates)
        })
    }

    /// 插入或全量更新文献及其关联关系
    pub fn insert_literature(&self, lit: &Literature) -> Result<()> {
        info!(
            "数据库: 准备写入文献, ID: {}, Title: '{}'",
            lit.id, lit.title
        );
        debug!(
            "数据库: 写入文献详情: year={:?}, type={:?}, doi={:?}",
            lit.year,
            lit.publication.as_ref().map(|p| &p.publication_type),
            lit.doi
        );
        self.with_transaction(|tx| {
            let stored: Option<(i32, Option<String>, Option<String>)> = tx.query_row(
                "SELECT version, bibtex_data, publication_id FROM literatures WHERE id = ?1", [&lit.id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            ).optional()?;
            if let Some((version, _, _)) = &stored && *version != lit.version {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData, "literature changed since it was loaded",
                ))));
            }
            let previous_publication_id = stored.as_ref().and_then(|(_, _, id)| id.clone());
            if let Some((_, Some(json), _)) = stored {
                let previous: models::BibtexData = serde_json::from_str(&json).map_err(|e| {
                    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
                })?;
                previous.validate().map_err(|message| rusqlite::Error::ToSqlConversionFailure(
                    Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, message)),
                ))?;
                if lit.bibtex_data.is_none() {
                    return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData, "refusing to discard existing BibTeX data",
                    ))));
                }
            }
            if let Some(data) = lit.bibtex_data.as_ref() {
                data.validate().map_err(|message| rusqlite::Error::ToSqlConversionFailure(
                    Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, message)),
                ))?;
            }
            // 首先处理出版源，获取 publication_id
            let publication_id = Self::set_publication(tx, lit.publication.as_ref())?;
            let bibtex_data = lit.bibtex_data.as_ref().map(serde_json::to_string)
                .transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

            let sql = "INSERT INTO literatures (
                    id, title, year, month, day, publication_id, volume, issue, pages,
                    abstract_text, doi, arxiv_id, url,
                    rating, reading_status, is_dirty, is_deleted, version,
                    created_at, updated_at, bibtex_data
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21) ON CONFLICT(id) DO UPDATE SET title=excluded.title,year=excluded.year,month=excluded.month,day=excluded.day,publication_id=excluded.publication_id,volume=excluded.volume,issue=excluded.issue,pages=excluded.pages,abstract_text=excluded.abstract_text,doi=excluded.doi,arxiv_id=excluded.arxiv_id,url=excluded.url,rating=excluded.rating,reading_status=excluded.reading_status,is_dirty=1,is_deleted=excluded.is_deleted,version=literatures.version+1,updated_at=excluded.updated_at,bibtex_data=excluded.bibtex_data WHERE literatures.version = excluded.version";
            let written = tx.execute(
                sql,
                params![
                    lit.id, lit.title, lit.year, lit.month, lit.day,
                    publication_id, lit.volume, lit.issue, lit.pages,
                    lit.abstract_text, lit.doi, lit.arxiv_id, lit.url,
                    lit.rating, lit.reading_status.to_string(), lit.is_dirty, lit.is_deleted, lit.version, lit.created_at, lit.updated_at, bibtex_data,
                ],
            )?;
            if written != 1 {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData, "literature changed during save",
                ))));
            }

            if let Some(previous_id) = previous_publication_id
                && publication_id.as_deref() != Some(previous_id.as_str())
            {
                tx.execute(
                    "UPDATE publications SET is_deleted=1, is_dirty=1, version=version+1, updated_at=?1 WHERE id=?2 AND is_deleted=0 AND NOT EXISTS (SELECT 1 FROM literatures WHERE publication_id=?2)",
                    params![Local::now().timestamp(), previous_id],
                )?;
            }

            debug!("数据库: 开始更新文献关联关系 (ID: {})", lit.id);
            Self::set_authors(tx, &lit.id, &lit.authors)?;
            Self::set_folders(tx, &lit.id, &lit.folder_ids)?;
            Self::set_tags(tx, &lit.id, &lit.tags)?;
            Self::set_attachments(tx, &lit.id, &lit.attachments)?;

            info!("数据库: 文献 {} 及其关联关系写入成功", lit.id);
            Ok(())
        })
    }

    pub fn update_reading_status(&self, id: &str, status: models::ReadingStatus) -> Result<()> {
        debug!("数据库: 正在更新文献阅读状态 (ID: {id}, status: {status:?})");
        self.with_conn(|conn| {
            let rows = conn.execute("UPDATE literatures SET reading_status = ?1, updated_at = ?2, is_dirty = 1, version = version + 1 WHERE id = ?3",
                params![status.to_string(), Local::now().timestamp(), id])?;
            if rows == 0 {
                warn!("数据库: 更新阅读状态失败，未找到 ID 为 {id} 的记录");
            } else {
                debug!("数据库: 文献阅读状态更新成功 (ID: {id})");
            }
            Ok(())
        })
    }

    pub fn update_literature_rating(&self, id: &str, rating: i32) -> Result<()> {
        debug!("数据库: 正在更新文献评分 (ID: {id}, rating: {rating})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE literatures SET rating = ?1, updated_at = ?2, is_dirty = 1, version = version + 1 WHERE id = ?3",
                params![rating, Local::now().timestamp(), id],
            )?;
            if rows == 0 {
                warn!("数据库: 更新评分失败，未找到 ID 为 {id} 的记录");
            } else {
                debug!("数据库: 文献评分更新成功 (ID: {id})");
            }
            Ok(())
        })
    }

    pub fn get_folders_for_literature(&self, literature_id: &str) -> anyhow::Result<Vec<String>> {
        debug!("数据库: 正在获取文献所属文件夹 (ID: {literature_id})");
        let conn = self.conn.lock().map_err(|e| anyhow!("Lock error: {e}"))?;
        let mut stmt = conn.prepare(
            "SELECT folder_id FROM literature_folders WHERE literature_id = ? AND is_deleted = 0",
        )?;
        let rows = stmt.query_map([literature_id], |row: &Row| row.get::<_, String>(0))?;
        let mut folders = Vec::new();
        for folder in rows {
            folders.push(folder?);
        }
        debug!(
            "数据库: 成功获取 {} 个所属文件夹 (ID: {})",
            folders.len(),
            literature_id
        );
        Ok(folders)
    }

    pub fn set_literature_authors(&self, literature_id: &str, authors: &[Author]) -> Result<()> {
        info!(
            "数据库: 正在设置文献作者 (ID: {}, 作者数量: {})",
            literature_id,
            authors.len()
        );
        self.with_transaction(|tx| {
            let mut statement = tx.prepare(
                "SELECT a.id, a.first_name, a.middle_name, a.last_name FROM authors a
                 JOIN literature_authors la ON la.author_id = a.id
                 WHERE la.literature_id = ?1 AND la.is_deleted = 0 AND a.is_deleted = 0
                 ORDER BY la.sort_order",
            )?;
            let old_authors = statement.query_map([literature_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, String>(3)?))
            })?.collect::<Result<Vec<_>>>()?;
            let changed = old_authors.len() != authors.len() || old_authors.iter().zip(authors).any(|(old, new)| {
                old.0 != new.id || old.1 != new.first_name || old.2 != new.middle_name || old.3 != new.last_name
            });
            drop(statement);
            let json: Option<String> = tx.query_row(
                "SELECT bibtex_data FROM literatures WHERE id = ?1", [literature_id], |row| row.get(0),
            ).optional()?.flatten();
            if changed && let Some(json) = json {
                let mut data: models::BibtexData = serde_json::from_str(&json)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                data.validate().map_err(|message| rusqlite::Error::ToSqlConversionFailure(
                    Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, message)),
                ))?;
                if let Some(source) = data.source.as_mut() {
                    source.invalidate("author");
                }
                let value = serde_json::to_string(&data)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                tx.execute("UPDATE literatures SET bibtex_data = ?1 WHERE id = ?2", params![value, literature_id])?;
            }
            Self::set_authors(tx, literature_id, authors)?;
            tx.execute("UPDATE literatures SET updated_at = ?1, is_dirty = 1, version = version + 1 WHERE id = ?2",
                params![Local::now().timestamp(), literature_id])?;
            Ok(())
        })
    }

    pub fn set_literature_folders(&self, literature_id: &str, folder_ids: &[String]) -> Result<()> {
        info!(
            "数据库: 正在设置文献文件夹关联 (ID: {}, 文件夹数量: {})",
            literature_id,
            folder_ids.len()
        );
        self.with_transaction(|tx| {
            Self::set_folders(tx, literature_id, folder_ids)?;
            tx.execute("UPDATE literatures SET updated_at = ?1, is_dirty = 1, version = version + 1 WHERE id = ?2",
                params![Local::now().timestamp(), literature_id])?;
            Ok(())
        })
    }

    pub fn set_literature_tags(&self, literature_id: &str, tags: &[String]) -> Result<()> {
        info!(
            "数据库: 正在设置文献标签 (ID: {}, 标签数量: {})",
            literature_id,
            tags.len()
        );
        self.with_transaction(|tx| {
            Self::set_tags(tx, literature_id, tags)?;
            tx.execute("UPDATE literatures SET updated_at = ?1, is_dirty = 1, version = version + 1 WHERE id = ?2",
                params![Local::now().timestamp(), literature_id])?;
            Ok(())
        })
    }

    /// 为文献添加单个标签（增量操作）
    pub fn add_tag_to_literature(&self, literature_id: &str, tag_name: &str) -> Result<()> {
        info!("数据库: 为文献添加标签 (ID: {literature_id}, 标签: {tag_name})");
        let now = Local::now().timestamp();

        self.with_transaction(|tx| {
            // 1. 确保标签存在（使用 create_tag 逻辑）
            let tag_id: Option<String> = tx.query_row(
                "SELECT id FROM tags WHERE name = ?1 AND is_deleted = 0",
                [tag_name],
                |row| row.get(0)
            ).optional()?;

            let tag_id = if let Some(id) = tag_id {
                id
            } else {
                // 标签不存在，创建新标签
                let new_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO tags (id, name, color, is_dirty, is_deleted, version, created_at, updated_at)
                     VALUES (?1, ?2, '#4A90E2', 1, 0, 1, ?3, ?3)",
                    params![new_id, tag_name, now]
                )?;
                debug!("数据库: 创建新标签 '{tag_name}' (ID: {new_id})");
                new_id
            };

            // 2. 检查文献-标签关联是否存在
            let existing: Option<(bool, i32)> = tx.query_row(
                "SELECT is_deleted, version FROM literature_tags WHERE literature_id = ?1 AND tag_id = ?2",
                params![literature_id, tag_id],
                |row| Ok((row.get(0)?, row.get(1)?))
            ).optional()?;

            if let Some((is_deleted, version)) = existing {
                if is_deleted {
                    // 恢复已删除的关联
                    tx.execute(
                        "UPDATE literature_tags SET is_deleted = 0, is_dirty = 1, version = ?1, updated_at = ?2
                         WHERE literature_id = ?3 AND tag_id = ?4",
                        params![version + 1, now, literature_id, tag_id]
                    )?;
                    debug!("数据库: 恢复文献-标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");
                } else {
                    debug!("数据库: 文献已有该标签，跳过 (LiteratureID: {literature_id}, Tag: {tag_name})");
                }
            } else {
                // 创建新关联
                tx.execute(
                    "INSERT INTO literature_tags (literature_id, tag_id, is_dirty, is_deleted, version, updated_at)
                     VALUES (?1, ?2, 1, 0, 1, ?3)",
                    params![literature_id, tag_id, now]
                )?;
                debug!("数据库: 创建新文献-标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");
            }

            // 3. 更新文献的 updated_at 和 version
            tx.execute(
                "UPDATE literatures SET updated_at = ?1, is_dirty = 1, version = version + 1 WHERE id = ?2",
                params![now, literature_id]
            )?;

            Ok(())
        })
    }

    /// 从文献移除单个标签（软删除）
    pub fn remove_tag_from_literature(&self, literature_id: &str, tag_name: &str) -> Result<()> {
        info!("数据库: 从文献移除标签 (ID: {literature_id}, 标签: {tag_name})");
        let now = Local::now().timestamp();

        self.with_transaction(|tx| {
            // 1. 获取标签 ID
            let tag_id: Option<String> = tx.query_row(
                "SELECT id FROM tags WHERE name = ?1",
                [tag_name],
                |row| row.get(0)
            ).optional()?;

            if let Some(tag_id) = tag_id {
                // 2. 软删除关联
                let rows = tx.execute(
                    "UPDATE literature_tags SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1
                     WHERE literature_id = ?2 AND tag_id = ?3 AND is_deleted = 0",
                    params![now, literature_id, tag_id]
                )?;

                if rows > 0 {
                    debug!("数据库: 成功移除文献-标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");

                    // 3. 更新文献的 updated_at 和 version
                    tx.execute(
                        "UPDATE literatures SET updated_at = ?1, is_dirty = 1, version = version + 1 WHERE id = ?2",
                        params![now, literature_id]
                    )?;
                } else {
                    warn!("数据库: 未找到需要删除的文献-标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");
                }
            } else {
                warn!("数据库: 标签不存在，无法移除 (Tag: {tag_name})");
            }

            Ok(())
        })
    }

    pub fn get_literature(&self, id: &str) -> Result<Option<Literature>> {
        debug!("数据库: 正在获取文献详情 (ID: {id})");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT id, title, year, month, day, volume, issue, pages, abstract_text, doi, arxiv_id, url, rating, reading_status, is_dirty, is_deleted, version, created_at, updated_at, publication_id, bibtex_data FROM literatures WHERE id = ?1")?;
            let mut rows = stmt.query([id])?;
            if let Some(row) = rows.next()? {
                let lit = Self::map_literature_row(conn, row)?;
                debug!("数据库: 成功获取文献详情: {}", lit.title);
                Ok(Some(lit))
            } else {
                debug!("数据库: 未找到 ID 为 {id} 的文献记录");
                Ok(None)
            }
        })
    }

    pub fn get_all_literatures(&self) -> Result<Vec<Literature>> {
        debug!("数据库: 正在获取所有未删除的文献");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT id, title, year, month, day, volume, issue, pages, abstract_text, doi, arxiv_id, url, rating, reading_status, is_dirty, is_deleted, version, created_at, updated_at, publication_id, bibtex_data FROM literatures WHERE is_deleted = 0 ORDER BY created_at DESC")?;
            let lit_iter = stmt.query_map([], |row| Self::map_literature_row(conn, row))?;
            let mut literatures = Vec::new();
            for lit in lit_iter { literatures.push(lit?); }
            debug!("数据库: 成功加载 {} 条文献记录", literatures.len());
            Ok(literatures)
        })
    }

    pub fn get_deleted_literatures(&self) -> Result<Vec<Literature>> {
        debug!("数据库: 正在获取所有已删除的文献(回收站)");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT id, title, year, month, day, volume, issue, pages, abstract_text, doi, arxiv_id, url, rating, reading_status, is_dirty, is_deleted, version, created_at, updated_at, publication_id, bibtex_data FROM literatures WHERE is_deleted = 1 ORDER BY updated_at DESC")?;
            let lit_iter = stmt.query_map([], |row| Self::map_literature_row(conn, row))?;
            let mut literatures = Vec::new();
            for lit in lit_iter { literatures.push(lit?); }
            debug!("数据库: 成功加载 {} 条回收站文献记录", literatures.len());
            Ok(literatures)
        })
    }

    pub fn get_literatures_by_folder(&self, folder_id: &str) -> Result<Vec<Literature>> {
        debug!("数据库: 正在获取文件夹中的文献 (FolderID: {folder_id})");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT l.id, l.title, l.year, l.month, l.day, l.volume, l.issue, l.pages, l.abstract_text, l.doi, l.arxiv_id, l.url, l.rating, l.reading_status, l.is_dirty, l.is_deleted, l.version, l.created_at, l.updated_at, l.publication_id, l.bibtex_data FROM literatures l JOIN literature_folders lf ON l.id = lf.literature_id WHERE lf.folder_id = ?1 AND l.is_deleted = 0 AND lf.is_deleted = 0 ORDER BY l.created_at DESC")?;
            let lit_iter = stmt.query_map([folder_id], |row| Self::map_literature_row(conn, row))?;
            let mut literatures = Vec::new();
            for lit in lit_iter { literatures.push(lit?); }
            debug!("数据库: 文件夹 {} 中共有 {} 条文献记录", folder_id, literatures.len());
            Ok(literatures)
        })
    }

    pub fn delete_literature(&self, id: &str) -> Result<()> {
        info!("数据库: 准备软删除文献记录: {id}");
        self.with_transaction(|tx| {
            let now = Local::now().timestamp();

            // 记录关联的作者 ID 和出版源 ID，用于后续孤立检查
            let author_ids: Vec<String> = tx
                .prepare(
                    "SELECT author_id FROM literature_authors WHERE literature_id = ?1 AND is_deleted = 0",
                )?
                .query_map([id], |row| row.get(0))?
                .collect::<Result<Vec<_>>>()?;
            let pub_id: Option<String> = tx
                .query_row(
                    "SELECT publication_id FROM literatures WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();

            let rows = tx.execute(
                "UPDATE literatures SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            if rows > 0 {
                info!("数据库: 文献 {id} 已成功标记为软删除");
            } else {
                warn!("数据库: 软删除文献失败，找不到 ID 为 {id} 的记录");
            }

            // 一并软删除关联表记录，保持数据一致性
            tx.execute(
                "UPDATE literature_folders SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
                params![now, id],
            )?;
            tx.execute(
                "UPDATE literature_authors SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
                params![now, id],
            )?;
            tx.execute(
                "UPDATE literature_tags SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2",
                params![now, id],
            )?;

            // 补全遗漏的关联表软删除
            tx.execute(
                "UPDATE attachments SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2 AND is_deleted = 0",
                params![now, id],
            )?;
            tx.execute(
                "UPDATE literature_citations SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE (source_id = ?2 OR target_id = ?2) AND is_deleted = 0",
                params![now, id],
            )?;
            tx.execute(
                "UPDATE annotations SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE (document_id = ?2 OR document_id LIKE ?3) AND is_deleted = 0",
                params![now, id, format!("{id}::%")],
            )?;
            tx.execute(
                "UPDATE literature_notes SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2 AND is_deleted = 0",
                params![now, id],
            )?;

            // 孤立作者检查：该作者不再被任何未删除文献引用
            for aid in &author_ids {
                let remaining: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM literature_authors WHERE author_id = ?1 AND is_deleted = 0",
                    params![aid],
                    |row| row.get(0),
                )?;
                if remaining == 0 {
                    debug!("数据库: 作者 {aid} 已孤立，执行软删除");
                    tx.execute(
                        "UPDATE authors SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
                        params![now, aid],
                    )?;
                }
            }

            // 已删除文献仍保留出版物关联供恢复和同步使用。
            if let Some(ref pid) = pub_id {
                let remaining: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM literatures WHERE publication_id = ?1",
                    params![pid],
                    |row| row.get(0),
                )?;
                if remaining == 0 {
                    debug!("数据库: 出版源 {pid} 已孤立，执行软删除");
                    tx.execute(
                        "UPDATE publications SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
                        params![now, pid],
                    )?;
                }
            }

            Ok(())
        })
    }

    pub fn get_dirty_literatures(&self) -> Result<Vec<Literature>> {
        debug!("数据库: 正在获取所有标记为脏数据的文献");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT id, title, year, month, day, volume, issue, pages, abstract_text, doi, arxiv_id, url, rating, reading_status, is_dirty, is_deleted, version, created_at, updated_at, publication_id, bibtex_data FROM literatures WHERE is_dirty = 1")?;
            let lit_iter = stmt.query_map([], |row| Self::map_literature_row(conn, row))?;
            let mut literatures = Vec::new();
            for lit in lit_iter { literatures.push(lit?); }
            debug!("数据库: 成功加载 {} 条脏数据文献记录", literatures.len());
            Ok(literatures)
        })
    }

    fn map_literature_row(conn: &Connection, row: &Row) -> Result<Literature> {
        let id: String = row.get(0)?;
        let title: String = row.get(1)?;
        debug!("数据库: 正在从数据行映射文献对象 (ID: {id}, Title: {title})");
        let mut lit = create_literature(id.clone(), title);
        lit.year = row.get(2)?;
        lit.month = row.get(3)?;
        lit.day = row.get(4)?;

        lit.volume = row.get(5)?;
        lit.issue = row.get(6)?;
        lit.pages = row.get(7)?;
        lit.abstract_text = row.get(8)?;
        lit.doi = row.get(9)?;
        lit.arxiv_id = row.get(10)?;
        lit.url = row.get(11)?;
        lit.rating = row.get(12)?;
        lit.reading_status = match row.get::<_, String>(13) {
            Ok(s) => match s.as_str() {
                "ToRead" => models::ReadingStatus::ToRead,
                "Reading" => models::ReadingStatus::Reading,
                "Read" => models::ReadingStatus::Read,
                _ => models::ReadingStatus::Unread,
            },
            Err(_) => models::ReadingStatus::Unread,
        };
        lit.is_dirty = row.get(14)?;
        lit.is_deleted = row.get(15)?;
        lit.version = row.get(16)?;
        lit.created_at = row.get(17)?;
        lit.updated_at = row.get(18)?;
        let stored_bibtex = row.get::<_, Option<String>>(20)?;
        if let Some(json) = stored_bibtex.as_ref() {
            let data: models::BibtexData = serde_json::from_str(json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    20,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            data.validate().map_err(|message| {
                rusqlite::Error::FromSqlConversionFailure(
                    20,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        message,
                    )),
                )
            })?;
            lit.bibtex_data = Some(data);
        } else {
            lit.bibtex_data = Some(models::BibtexData::default());
        }

        // 加载出版源信息 (在 SELECT 列表 the last)
        let publication_id: Option<String> = row.get(19)?;
        if let Some(ref pub_id) = publication_id {
            lit.publication = Self::get_publication(conn, pub_id)?;
        }
        if stored_bibtex.is_none()
            && let Some(publisher) = lit.publication.as_ref().and_then(|p| p.publisher.as_ref())
            && !publisher.trim().is_empty()
            && let Some(data) = lit.bibtex_data.as_mut()
        {
            data.fields.insert("publisher".into(), publisher.clone());
        }

        debug!("数据库: 正在加载文献关联信息 (ID: {id})");
        let mut auth_stmt = conn.prepare("SELECT a.* FROM authors a JOIN literature_authors la ON a.id = la.author_id WHERE la.literature_id = ?1 AND la.is_deleted = 0 AND a.is_deleted = 0 ORDER BY la.sort_order")?;
        lit.authors = auth_stmt
            .query_map([id.clone()], |a_row| {
                Ok(Author {
                    id: a_row.get(0)?,
                    first_name: a_row.get(1)?,
                    last_name: a_row.get(2)?,
                    middle_name: a_row.get(3)?,
                    is_dirty: a_row.get(4)?,
                    is_deleted: a_row.get(5)?,
                    version: a_row.get(6)?,
                    created_at: a_row.get(7)?,
                    updated_at: a_row.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        debug!("数据库: 加载了 {} 位作者 (ID: {})", lit.authors.len(), id);

        let mut folder_stmt = conn.prepare(
            "SELECT folder_id FROM literature_folders WHERE literature_id = ?1 AND is_deleted = 0",
        )?;
        lit.folder_ids = folder_stmt
            .query_map([id.clone()], |f_row| f_row.get(0))?
            .collect::<Result<Vec<String>>>()?;
        debug!(
            "数据库: 加载了 {} 个文件夹关联 (ID: {})",
            lit.folder_ids.len(),
            id
        );

        let mut tag_stmt = conn.prepare("SELECT t.name FROM tags t JOIN literature_tags lt ON t.id = lt.tag_id WHERE lt.literature_id = ?1 AND lt.is_deleted = 0 AND t.is_deleted = 0")?;
        lit.tags = tag_stmt
            .query_map([id.clone()], |t_row| t_row.get(0))?
            .collect::<Result<Vec<String>>>()?;
        debug!("数据库: 加载了 {} 个标签 (ID: {})", lit.tags.len(), id);

        let mut att_stmt = conn.prepare("SELECT id, literature_id, file_path, file_name, file_size, mime_type, etag, hash, is_main, is_dirty, is_deleted, version, created_at, updated_at FROM attachments WHERE literature_id = ?1 AND is_deleted = 0")?;
        lit.attachments = att_stmt
            .query_map([id.clone()], |row| {
                Ok(Attachment {
                    id: row.get(0)?,
                    literature_id: row.get(1)?,
                    file_path: row.get(2)?,
                    file_name: row.get(3)?,
                    file_size: row.get::<_, i64>(4)? as u64,
                    mime_type: row.get(5)?,
                    etag: row.get(6)?,
                    hash: row.get(7)?,
                    is_main: row.get(8)?,
                    is_dirty: row.get(9)?,
                    is_deleted: row.get(10)?,
                    version: row.get(11)?,
                    created_at: row.get(12)?,
                    updated_at: row.get(13)?,
                })
            })?
            .collect::<Result<Vec<Attachment>>>()?;

        Ok(lit)
    }

    /// 处理出版源：查找已存在的或创建新的
    /// 返回出版源 ID（如果有）
    fn set_publication(
        conn: &Connection,
        publication: Option<&Publication>,
    ) -> Result<Option<String>> {
        let Some(pub_data) = publication else {
            return Ok(None);
        };
        if pub_data.name.trim().is_empty() {
            type ExistingPublication = (
                String,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                i32,
            );
            let existing: Option<ExistingPublication> = conn
                .query_row(
                    "SELECT publication_type, abbreviation, publisher, ccf_rank, jcr_rank, cas_rank, version FROM publications WHERE id = ?1 AND is_deleted = 0 AND name = ''",
                    [&pub_data.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
                )
                .optional()?;
            if let Some((kind, abbreviation, publisher, ccf, jcr, cas, version)) = existing {
                let target = pub_data.publication_type.to_string();
                let new_abbreviation = pub_data
                    .abbreviation
                    .clone()
                    .or_else(|| abbreviation.clone());
                let new_publisher = pub_data.publisher.clone().or_else(|| publisher.clone());
                let new_ccf = pub_data.ccf_rank.clone().or_else(|| ccf.clone());
                let new_jcr = pub_data.jcr_rank.clone().or_else(|| jcr.clone());
                let new_cas = pub_data.cas_rank.clone().or_else(|| cas.clone());
                if !kind.eq_ignore_ascii_case(&target)
                    || new_abbreviation != abbreviation
                    || new_publisher != publisher
                    || new_ccf != ccf
                    || new_jcr != jcr
                    || new_cas != cas
                {
                    if version != pub_data.version {
                        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "publication changed since it was loaded",
                            ),
                        )));
                    }
                    conn.execute(
                        "UPDATE publications SET publication_type=?1, abbreviation=?2, publisher=?3, ccf_rank=?4, jcr_rank=?5, cas_rank=?6, is_dirty=1, version=version+1, updated_at=?7 WHERE id=?8 AND version=?9",
                        params![target, new_abbreviation, new_publisher, new_ccf, new_jcr, new_cas, Local::now().timestamp(), pub_data.id, version],
                    )?;
                }
                return Ok(Some(pub_data.id.clone()));
            }
            let id = Uuid::new_v4().to_string();
            let now = Local::now().timestamp();
            conn.execute(
                "INSERT INTO publications (id, name, publication_type, abbreviation, publisher, ccf_rank, jcr_rank, cas_rank, is_dirty, is_deleted, version, created_at, updated_at) VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, ?7, 1, 0, 1, ?8, ?8)",
                params![id, pub_data.publication_type.to_string(), pub_data.abbreviation, pub_data.publisher, pub_data.ccf_rank, pub_data.jcr_rank, pub_data.cas_rank, now],
            )?;
            return Ok(Some(id));
        }

        let now = Local::now().timestamp();
        let pub_type_str = pub_data.publication_type.to_string();

        // 同名但不同类型的出版源不能视为同一条记录。
        let normalized_name = models::publication::normalize_publication_name(&pub_data.name);
        let mut stmt = conn.prepare(
            "SELECT id, name FROM publications
             WHERE is_deleted = 0 AND LOWER(publication_type) = LOWER(?1)
             ORDER BY (id = ?2) DESC, version DESC",
        )?;
        let mut rows = stmt.query(params![pub_type_str, pub_data.id])?;
        let mut existing_id = None;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if models::publication::normalize_publication_name(&name) == normalized_name {
                existing_id = Some(row.get::<_, String>(0)?);
                break;
            }
        }
        drop(rows);
        drop(stmt);

        if let Some(existing_id) = existing_id {
            // 合并：更新现有记录的元数据（如 rank 信息）
            info!(
                "数据库: 找到已存在的出版源 '{}' (ID: {}), 执行合并",
                pub_data.name, existing_id
            );

            let (ccf, jcr, cas, abbreviation, version): (Option<String>, Option<String>, Option<String>, Option<String>, i32) = conn.query_row(
                "SELECT ccf_rank,jcr_rank,cas_rank,abbreviation,version FROM publications WHERE id=?1 AND is_deleted=0",
                [&existing_id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
            )?;
            let same_publication = existing_id == pub_data.id;
            let merge = |existing: &Option<String>, incoming: &Option<String>| {
                if same_publication {
                    incoming.clone().or_else(|| existing.clone())
                } else {
                    existing
                        .as_ref()
                        .filter(|value| !value.trim().is_empty())
                        .cloned()
                        .or_else(|| incoming.clone())
                }
            };
            let new_ccf = merge(&ccf, &pub_data.ccf_rank);
            let new_jcr = merge(&jcr, &pub_data.jcr_rank);
            let new_cas = merge(&cas, &pub_data.cas_rank);
            let new_abbreviation = if pub_data.abbreviation_override {
                pub_data
                    .abbreviation
                    .clone()
                    .or_else(|| abbreviation.clone())
            } else {
                merge(&abbreviation, &pub_data.abbreviation)
            };
            if (
                new_ccf.as_ref(),
                new_jcr.as_ref(),
                new_cas.as_ref(),
                new_abbreviation.as_ref(),
            ) != (
                ccf.as_ref(),
                jcr.as_ref(),
                cas.as_ref(),
                abbreviation.as_ref(),
            ) {
                if same_publication && version != pub_data.version {
                    return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "publication changed since it was loaded",
                        ),
                    )));
                }
                conn.execute(
                    "UPDATE publications SET
                        ccf_rank = ?1,
                        jcr_rank = ?2,
                        cas_rank = ?3,
                        abbreviation = ?4,
                        updated_at = ?5,
                        is_dirty = 1,
                        version = version + 1
                    WHERE id = ?6 AND version = ?7",
                    params![
                        new_ccf,
                        new_jcr,
                        new_cas,
                        new_abbreviation,
                        now,
                        existing_id,
                        version
                    ],
                )?;
            }

            Ok(Some(existing_id))
        } else {
            // Reuse an existing publication of the requested name and type
            // before changing the currently shared publication record.
            let stored: Option<(String, String, i32)> = conn
                .query_row(
                    "SELECT name, publication_type, version FROM publications WHERE id = ?1 AND is_deleted = 0",
                    [&pub_data.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            if let Some((name, kind, version)) = stored
                && models::publication::normalize_publication_name(&name) == normalized_name
                && !kind.eq_ignore_ascii_case(&pub_type_str)
            {
                if version != pub_data.version {
                    return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "publication changed since it was loaded",
                        ),
                    )));
                }
                conn.execute(
                    "UPDATE publications SET publication_type = ?1, abbreviation = ?2, is_dirty = 1, version = version + 1, updated_at = ?3 WHERE id = ?4 AND version = ?5",
                    params![pub_type_str, pub_data.abbreviation, now, pub_data.id, version],
                )?;
                return Ok(Some(pub_data.id.clone()));
            }

            // 创建新的出版源
            let new_id = Uuid::new_v4().to_string();
            info!(
                "数据库: 创建新的出版源 '{}' (ID: {})",
                pub_data.name, new_id
            );

            conn.execute(
                "INSERT INTO publications (id, name, publication_type, abbreviation, publisher, ccf_rank, jcr_rank, cas_rank, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, 0, 1, ?9, ?10)",
                params![
                    new_id, pub_data.name, pub_type_str,
                    pub_data.abbreviation, pub_data.publisher,
                    pub_data.ccf_rank, pub_data.jcr_rank, pub_data.cas_rank,
                    now, now
                ],
            )?;

            Ok(Some(new_id))
        }
    }

    /// 根据 ID 获取出版源信息
    fn get_publication(conn: &Connection, id: &str) -> Result<Option<Publication>> {
        let pub_opt: Option<Publication> = conn
            .query_row(
                "SELECT id, name, publication_type, abbreviation, publisher, ccf_rank, jcr_rank, cas_rank, is_dirty, is_deleted, version, created_at, updated_at
                 FROM publications WHERE id = ?1 AND is_deleted = 0",
                params![id],
                |row| {
                    let pub_type_str: String = row.get(2)?;
                    let pub_type = pub_type_str.parse::<PublicationType>().map_err(|()| rusqlite::Error::FromSqlConversionFailure(
                        2, rusqlite::types::Type::Text,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("unknown publication type: {pub_type_str}"))),
                    ))?;
                    Ok(Publication {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        publication_type: pub_type,
                        abbreviation: row.get(3)?,
                        abbreviation_override: false,
                        publisher: row.get(4)?,
                        ccf_rank: row.get(5)?,
                        jcr_rank: row.get(6)?,
                        cas_rank: row.get(7)?,
                        is_dirty: row.get(8)?,
                        is_deleted: row.get(9)?,
                        version: row.get(10)?,
                        created_at: row.get(11)?,
                        updated_at: row.get(12)?,
                    })
                },
            )
            .optional()?;

        Ok(pub_opt)
    }

    fn set_authors(conn: &Connection, literature_id: &str, authors: &[Author]) -> Result<()> {
        debug!(
            "数据库: 正在更新文献作者关联关系 (ID: {}, 作者数: {})",
            literature_id,
            authors.len()
        );
        let now = Local::now().timestamp();
        let mut stmt = conn.prepare("SELECT author_id, is_deleted, version, sort_order FROM literature_authors WHERE literature_id = ?1")?;
        let current_relations: Vec<(String, bool, i32, i32)> = stmt
            .query_map([literature_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut canonical_authors = Vec::new();
        for author in authors {
            let existing_id = Database::find_author_id_by_name(
                conn,
                &author.first_name,
                &author.last_name,
                author.middle_name.as_deref(),
            )?;

            if let Some(id) = existing_id {
                let mut a = author.clone();
                if a.id != id {
                    info!(
                        "数据库: 发现同名作者 '{} {}', 执行合并: 将临时 ID {} 修正为现有 ID {}",
                        author.first_name, author.last_name, a.id, id
                    );
                    a.id = id;
                }
                canonical_authors.push(a);
            } else {
                info!(
                    "数据库: 未发现同名作者, 使用新解析的 ID: {} (姓名: {} {})",
                    author.id, author.first_name, author.last_name
                );
                canonical_authors.push(author.clone());
            }
        }

        let target_ids: Vec<String> = canonical_authors.iter().map(|a| a.id.clone()).collect();
        let mut deleted_count = 0;
        for (auth_id, is_deleted, version, _) in &current_relations {
            if !target_ids.contains(auth_id) && !is_deleted {
                conn.execute("UPDATE literature_authors SET is_deleted = 1, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND author_id = ?4", params![version + 1, now, literature_id, auth_id])?;
                deleted_count += 1;
            }
        }
        if deleted_count > 0 {
            debug!("数据库: 标记删除了 {deleted_count} 条过时的作者关联 (ID: {literature_id})");
        }

        for (i, author) in canonical_authors.iter().enumerate() {
            info!(
                "数据库: 正在关联作者, 文献ID: {}, 作者ID: {}, 姓名: {} {}, 排序: {}",
                literature_id, author.id, author.first_name, author.last_name, i
            );
            Database::upsert_author(conn, author)?;
            let existing = current_relations
                .iter()
                .find(|(id, _, _, _)| id == &author.id);
            match existing {
                Some((_, is_deleted, version, old_sort_order)) => {
                    let changed = *is_deleted || *old_sort_order != i as i32;
                    conn.execute("UPDATE literature_authors SET sort_order = ?1, is_deleted = 0, is_dirty = CASE WHEN ?2 THEN 1 ELSE is_dirty END, version = CASE WHEN ?2 THEN ?3 ELSE version END, updated_at = CASE WHEN ?2 THEN ?4 ELSE updated_at END WHERE literature_id = ?5 AND author_id = ?6", params![i as i32, changed, version + 1, now, literature_id, author.id])?;
                }
                None => {
                    conn.execute("INSERT INTO literature_authors (literature_id, author_id, sort_order, is_dirty, is_deleted, version, updated_at) VALUES (?1, ?2, ?3, 1, 0, 1, ?4)", params![literature_id, author.id, i as i32, now])?;
                }
            }
        }
        Ok(())
    }

    fn set_folders(conn: &Connection, literature_id: &str, folder_ids: &[String]) -> Result<()> {
        debug!(
            "数据库: 正在更新文献文件夹关联 (ID: {}, 文件夹数: {})",
            literature_id,
            folder_ids.len()
        );
        let now = Local::now().timestamp();
        let mut stmt = conn.prepare("SELECT folder_id, is_deleted, version FROM literature_folders WHERE literature_id = ?1")?;
        let current_relations: Vec<(String, bool, i32)> = stmt
            .query_map([literature_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut deleted_count = 0;
        for (f_id, is_deleted, version) in &current_relations {
            if !folder_ids.contains(f_id) && !is_deleted {
                conn.execute("UPDATE literature_folders SET is_deleted = 1, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND folder_id = ?4", params![version + 1, now, literature_id, f_id])?;
                deleted_count += 1;
            }
        }
        if deleted_count > 0 {
            debug!("数据库: 标记删除了 {deleted_count} 条过时的文件夹关联 (ID: {literature_id})");
        }

        let mut seen = std::collections::HashSet::new();
        for fid in folder_ids.iter().filter(|fid| seen.insert(*fid)) {
            let existing = current_relations.iter().find(|(id, _, _)| id == fid);
            if let Some((_, is_deleted, version)) = existing {
                if *is_deleted {
                    debug!(
                        "数据库: 恢复文件夹关联 (LiteratureID: {literature_id}, FolderID: {fid})"
                    );
                    conn.execute("UPDATE literature_folders SET is_deleted = 0, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND folder_id = ?4", params![version + 1, now, literature_id, fid])?;
                }
            } else {
                debug!("数据库: 创建新文件夹关联 (LiteratureID: {literature_id}, FolderID: {fid})");
                conn.execute("INSERT INTO literature_folders (literature_id, folder_id, is_dirty, is_deleted, version, updated_at) VALUES (?1, ?2, 1, 0, 1, ?3)", params![literature_id, fid, now])?;
            }
        }
        Ok(())
    }

    fn set_tags(conn: &Connection, literature_id: &str, tags: &[String]) -> Result<()> {
        debug!(
            "数据库: 正在更新文献标签关联 (ID: {}, 标签数: {})",
            literature_id,
            tags.len()
        );
        let now = Local::now().timestamp();
        let mut stmt = conn.prepare("SELECT t.name, lt.is_deleted, lt.version FROM tags t JOIN literature_tags lt ON t.id = lt.tag_id WHERE lt.literature_id = ?1")?;
        let current_relations: Vec<(String, bool, i32)> = stmt
            .query_map([literature_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut deleted_count = 0;
        for (tag_name, is_deleted, version) in &current_relations {
            if !tags.contains(tag_name) && !is_deleted {
                let tag_id: String =
                    conn.query_row("SELECT id FROM tags WHERE name = ?1", [tag_name], |row| {
                        row.get(0)
                    })?;
                conn.execute("UPDATE literature_tags SET is_deleted = 1, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND tag_id = ?4", params![version + 1, now, literature_id, tag_id])?;
                deleted_count += 1;
            }
        }
        if deleted_count > 0 {
            debug!("数据库: 标记删除了 {deleted_count} 条过时的标签关联 (ID: {literature_id})");
        }

        for tag_name in tags {
            let tag_id: String = match Database::find_tag_id_by_name(conn, tag_name)? {
                Some(id) => id,
                None => {
                    let new_id = Uuid::new_v4().to_string();
                    Database::upsert_tag(conn, &new_id, tag_name, DEFAULT_TAG_COLOR, now)?;
                    new_id
                }
            };
            let existing = current_relations
                .iter()
                .find(|(name, _, _)| name == tag_name);
            if let Some((_, is_deleted, version)) = existing {
                if *is_deleted {
                    debug!("数据库: 恢复标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");
                    conn.execute("UPDATE literature_tags SET is_deleted = 0, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND tag_id = ?4", params![version + 1, now, literature_id, tag_id])?;
                }
            } else {
                debug!("数据库: 创建新标签关联 (LiteratureID: {literature_id}, Tag: {tag_name})");
                conn.execute("INSERT INTO literature_tags (literature_id, tag_id, is_dirty, is_deleted, version, updated_at) VALUES (?1, ?2, 1, 0, 1, ?3)", params![literature_id, tag_id, now])?;
            }
        }
        Ok(())
    }

    fn set_attachments(
        conn: &Connection,
        literature_id: &str,
        attachments: &[Attachment],
    ) -> Result<()> {
        debug!(
            "数据库: 正在更新文献附件关联 (ID: {}, 附件数: {})",
            literature_id,
            attachments.len()
        );
        let now = Local::now().timestamp();
        let mut stmt = conn
            .prepare("SELECT id, is_deleted, version FROM attachments WHERE literature_id = ?1 AND is_deleted = 0")?;
        let current_relations: Vec<(String, bool, i32)> = stmt
            .query_map([literature_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut deleted_count = 0;
        for (att_id, is_deleted, version) in &current_relations {
            if !attachments.iter().any(|a| &a.id == att_id) && !is_deleted {
                Database::soft_delete_attachment_conn(conn, att_id, version + 1, now)?;
                deleted_count += 1;
            }
        }
        if deleted_count > 0 {
            debug!("数据库: 标记删除了 {deleted_count} 条过时的附件关联 (ID: {literature_id})");
        }

        for att in attachments {
            let existing = current_relations.iter().find(|(id, _, _)| id == &att.id);
            if let Some((_, _, version)) = existing {
                let changed = {
                    let old = conn.query_row(
                        "SELECT file_path, file_name, file_size, mime_type, etag, is_main FROM attachments WHERE id = ?1",
                        params![att.id],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, i64>(2)?,
                                row.get::<_, Option<String>>(3)?,
                                row.get::<_, Option<String>>(4)?,
                                row.get::<_, bool>(5)?,
                            ))
                        },
                    ).optional()?;
                    match old {
                        Some((old_path, old_name, old_size, old_mime, old_etag, old_main)) => {
                            old_path != att.file_path
                                || old_name != att.file_name
                                || old_size != att.file_size as i64
                                || old_mime != att.mime_type
                                || old_etag != att.etag
                                || old_main != att.is_main
                        }
                        None => true,
                    }
                };
                debug!(
                    "数据库: 更新现有附件 (ID: {}, FileName: {}, changed: {changed})",
                    att.id, att.file_name
                );
                Database::update_attachment_conn(conn, att, changed, version + 1, now)?;
            } else {
                debug!(
                    "数据库: 创建新附件关联 (ID: {}, FileName: {})",
                    att.id, att.file_name
                );
                Database::insert_attachment_conn(conn, att, literature_id, now)?;
                info!(
                    "数据库: 成功插入附件 {} 到文献 {}",
                    att.file_name, literature_id
                );
            }
        }
        Ok(())
    }

    pub fn get_dirty_relations(
        &self,
    ) -> Result<(
        Vec<AuthorRelationTuple>,
        Vec<CommonRelationTuple>,
        Vec<CommonRelationTuple>,
    )> {
        debug!("数据库: 正在获取所有标记为脏数据的文献关联关系");
        self.with_conn(|conn| {
            let mut authors = Vec::new(); let mut folders = Vec::new(); let mut tags = Vec::new();
            let mut stmt = conn.prepare("SELECT literature_id, author_id, sort_order, is_deleted, version FROM literature_authors WHERE is_dirty = 1")?;
            let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, Some(row.get::<_, i32>(2)?), row.get::<_, bool>(3)?, row.get::<_, i32>(4)?)))?;
            for r in rows { authors.push(r?); }

            let mut stmt = conn.prepare("SELECT literature_id, folder_id, is_deleted, version FROM literature_folders WHERE is_dirty = 1")?;
            let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?, row.get::<_, i32>(3)?)))?;
            for r in rows { folders.push(r?); }

            let mut stmt = conn.prepare("SELECT literature_id, tag_id, is_deleted, version FROM literature_tags WHERE is_dirty = 1")?;
            let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?, row.get::<_, i32>(3)?)))?;
            for r in rows { tags.push(r?); }

            debug!("数据库: 获取到脏数据关联: authors={}, folders={}, tags={}", authors.len(), folders.len(), tags.len());
            Ok((authors, folders, tags))
        })
    }

    /// 合并文献关联关系（将源文献的关联迁移到目标文献）
    pub fn merge_literature_relations(&self, source_id: &str, target_id: &str) -> Result<()> {
        info!("数据库: 开始合并文献关联关系 ({source_id} -> {target_id})");

        // 1. 合并标签
        self.merge_literature_tags(source_id, target_id)?;

        // 2. 合并文件夹
        self.merge_literature_folders(source_id, target_id)?;

        // 3. 合并附件
        self.merge_attachments(source_id, target_id)?;

        // 4. 合并引用关系
        self.merge_citations(source_id, target_id)?;

        // 5. 合并元数据 (Rating, ReadingStatus)
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT rating, reading_status FROM literatures WHERE id = ?1")?;

            let source_data = stmt.query_row([source_id], |row| {
                Ok((
                    row.get::<_, i32>(0)?,
                    row.get::<_, String>(1)?,
                ))
            }).optional()?;

            let target_data = stmt.query_row([target_id], |row| {
                Ok((
                    row.get::<_, i32>(0)?,
                    row.get::<_, String>(1)?,
                ))
            }).optional()?;

            if let (Some((s_rating, s_status)), Some((t_rating, t_status))) = (source_data, target_data) {
                let now = Local::now().timestamp();

                let new_rating = std::cmp::max(s_rating, t_rating);

                fn status_score(s: &str) -> i32 {
                    match s {
                        "Read" => 3,
                        "Reading" => 2,
                        _ => 1,
                    }
                }
                let new_status = if status_score(&s_status) > status_score(&t_status) { s_status } else { t_status };

                conn.execute(
                    "UPDATE literatures SET rating = ?1, reading_status = ?2, is_dirty = 1, version = version + 1, updated_at = ?3 WHERE id = ?4",
                    params![new_rating, new_status, now, target_id]
                )?;
            }

            // 6. 合并笔记：将源文献的所有笔记改挂到目标文献
            conn.execute(
                "UPDATE literature_notes SET literature_id = ?1, is_dirty = 1, version = version + 1, updated_at = ?3 WHERE literature_id = ?2",
                params![target_id, source_id, Local::now().timestamp()],
            )?;

            Ok(())
        })
    }

    /// 内部方法：合并文献标签关联
    fn merge_literature_tags(&self, source_id: &str, target_id: &str) -> Result<()> {
        self.with_conn(|conn| {
            let now = Local::now().timestamp();
            // 找出源文献的所有标签
            let mut stmt = conn.prepare("SELECT tag_id, version FROM literature_tags WHERE literature_id = ?1 AND is_deleted = 0")?;
            let tag_relations: Vec<(String, i32)> = stmt.query_map([source_id], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<Vec<_>>>()?;

            for (tag_id, version) in tag_relations {
                // 检查目标文献是否已有关联
                let exists: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM literature_tags WHERE literature_id = ?1 AND tag_id = ?2)",
                    [target_id, &tag_id],
                    |row| row.get(0)
                )?;

                if exists {
                    // 如果已存在关联，确保它是未删除状态
                    conn.execute(
                        "UPDATE literature_tags SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2 AND tag_id = ?3",
                        params![now, target_id, tag_id]
                    )?;
                } else {
                    // 插入新关联
                    conn.execute(
                        "INSERT INTO literature_tags (literature_id, tag_id, is_dirty, is_deleted, version, updated_at) VALUES (?1, ?2, 1, 0, 1, ?3)",
                        params![target_id, tag_id, now]
                    )?;
                }
                // 软删除源文献关联
                conn.execute(
                    "UPDATE literature_tags SET is_deleted = 1, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND tag_id = ?4",
                    params![version + 1, now, source_id, tag_id]
                )?;
            }
            Ok(())
        })
    }

    /// 内部方法：合并文献文件夹关联
    fn merge_literature_folders(&self, source_id: &str, target_id: &str) -> Result<()> {
        self.with_conn(|conn| {
            let now = Local::now().timestamp();
            let mut stmt = conn.prepare("SELECT folder_id, version FROM literature_folders WHERE literature_id = ?1 AND is_deleted = 0")?;
            let folder_relations: Vec<(String, i32)> = stmt.query_map([source_id], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<Vec<_>>>()?;

            for (folder_id, version) in folder_relations {
                let exists: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM literature_folders WHERE literature_id = ?1 AND folder_id = ?2)",
                    [target_id, &folder_id],
                    |row| row.get(0)
                )?;

                if exists {
                    conn.execute(
                        "UPDATE literature_folders SET is_deleted = 0, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE literature_id = ?2 AND folder_id = ?3",
                        params![now, target_id, folder_id]
                    )?;
                } else {
                    conn.execute(
                        "INSERT INTO literature_folders (literature_id, folder_id, is_dirty, is_deleted, version, updated_at) VALUES (?1, ?2, 1, 0, 1, ?3)",
                        params![target_id, folder_id, now]
                    )?;
                }
                conn.execute(
                    "UPDATE literature_folders SET is_deleted = 1, is_dirty = 1, version = ?1, updated_at = ?2 WHERE literature_id = ?3 AND folder_id = ?4",
                    params![version + 1, now, source_id, folder_id]
                )?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod generation_tests {
    use super::*;
    use models::Author;

    #[test]
    fn author_relation_edit_invalidates_provenance_only_when_changed() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("work", "Title");
        item.authors = vec![models::create_author("Smith", "Jane")];
        let mut data = models::BibtexData::from_legacy_type("article");
        let mut source = models::BibtexSource::default();
        source.expressions.insert(
            "AUTHOR".into(),
            models::BibtexExpression {
                expression: "{Smith, Jane}".into(),
                value_fingerprint: "original".into(),
                valid: true,
                dependencies: Vec::new(),
            },
        );
        data.source = Some(source);
        item.bibtex_data = Some(data);
        db.insert_literature(&item).unwrap();
        let saved = db.get_literature("work").unwrap().unwrap();
        db.set_literature_authors("work", &saved.authors).unwrap();
        let same = db.get_literature("work").unwrap().unwrap();
        assert!(same.bibtex_data.unwrap().source.unwrap().expressions["AUTHOR"].valid);
        db.set_literature_authors("work", &[models::create_author("Other", "Person")])
            .unwrap();
        let changed = db.get_literature("work").unwrap().unwrap();
        assert!(!changed.bibtex_data.unwrap().source.unwrap().expressions["AUTHOR"].valid);
    }

    #[test]
    fn bibtex_data_round_trips_and_stale_writes_are_rejected() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("work", "标题");
        let mut data = models::BibtexData::from_legacy_type("conference");
        data.entry_type = Some("inproceedings".into());
        data.editors.push(models::BibtexEditor::Organization {
            name: "示例组织".into(),
            source: Some("{{示例组织}}".into()),
        });
        data.editors.push(models::BibtexEditor::Person {
            family: "李".into(),
            given: Some("明".into()),
            middle: Some("文".into()),
            prefix: None,
            suffix: None,
            source: None,
        });
        data.fields.insert("publisher".into(), "出版社".into());
        data.fields.insert("note".into(), "长文本".repeat(30_000));
        let mut source = models::BibtexSource {
            original_booktitle: Some("Thirty-Fifth Conference".into()),
            ..Default::default()
        };
        source
            .retained_fields
            .insert("journal".into(), "Original Journal Field".into());
        data.source = Some(source);
        item.bibtex_data = Some(data.clone());
        db.insert_literature(&item).unwrap();
        let stale = db.get_literature("work").unwrap().unwrap();
        assert_eq!(stale.bibtex_data, Some(data.clone()));
        let mut edited = stale.clone();
        edited.title = "Changed".into();
        db.insert_literature(&edited).unwrap();
        assert!(db.insert_literature(&stale).is_err());
        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.title, "Changed");
        assert_eq!(saved.bibtex_data, Some(data));
    }

    #[test]
    fn bibtex_data_is_included_in_all_literature_read_paths() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("work", "Title");
        item.folder_ids.push(models::ids::FOLDER_ALL.into());
        let mut data = models::BibtexData::from_legacy_type("article");
        data.fields.insert("note".into(), "Retained".into());
        item.bibtex_data = Some(data.clone());
        db.insert_literature(&item).unwrap();
        for items in [
            db.get_all_literatures().unwrap(),
            db.get_literatures_by_folder(models::ids::FOLDER_ALL)
                .unwrap(),
            db.get_dirty_literatures().unwrap(),
        ] {
            let found = items.iter().find(|item| item.id == "work").unwrap();
            assert_eq!(found.bibtex_data.as_ref(), Some(&data));
        }
    }

    #[test]
    fn relation_failure_rolls_back_literature_and_bibtex_update() {
        let db = Database::new(":memory:").unwrap();
        let mut original = create_literature("work", "Before");
        original.bibtex_data = Some(models::BibtexData::from_legacy_type("article"));
        db.insert_literature(&original).unwrap();
        let mut edited = db.get_literature("work").unwrap().unwrap();
        edited.title = "After".into();
        edited
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "new".into());
        edited.authors.push(models::create_author("Name", "Given"));
        db.with_conn(|conn| {
            conn.execute_batch("CREATE TRIGGER deny_author BEFORE INSERT ON literature_authors BEGIN SELECT RAISE(ABORT, 'injected failure'); END;")?;
            Ok(())
        }).unwrap();
        assert!(db.insert_literature(&edited).is_err());
        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.title, "Before");
        assert_eq!(saved.bibtex_data, original.bibtex_data);
        assert_eq!(saved.version, 1);
        assert!(saved.authors.is_empty());
    }

    #[test]
    fn sqlite_full_does_not_partially_write_literature() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("work", "Original");
        item.bibtex_data = Some(models::BibtexData::from_legacy_type("article"));
        db.insert_literature(&item).unwrap();
        let mut edited = db.get_literature("work").unwrap().unwrap();
        edited.title = "Edited".into();
        edited
            .bibtex_data
            .as_mut()
            .unwrap()
            .fields
            .insert("note".into(), "x".repeat(2_000_000));
        db.with_conn(|conn| {
            let pages: i64 = conn.query_row("PRAGMA page_count", [], |row| row.get(0))?;
            conn.pragma_update(None, "max_page_count", pages)?;
            Ok(())
        })
        .unwrap();
        let error = db.insert_literature(&edited).unwrap_err();
        assert!(
            matches!(error, rusqlite::Error::SqliteFailure(ref inner, _) if inner.code == rusqlite::ErrorCode::DiskFull),
            "{error:?}"
        );
        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.title, "Original");
        assert_eq!(saved.bibtex_data, item.bibtex_data);
        assert_eq!(saved.version, 1);
    }

    #[test]
    fn malformed_or_newer_bibtex_data_is_never_overwritten() {
        let db = Database::new(":memory:").unwrap();
        let item = create_literature("work", "Title");
        db.insert_literature(&item).unwrap();
        for invalid in ["{broken", r#"{"schema_version":99}"#] {
            db.with_conn(|conn| {
                conn.execute(
                    "UPDATE literatures SET bibtex_data = ?1 WHERE id = 'work'",
                    [invalid],
                )?;
                Ok(())
            })
            .unwrap();
            assert!(db.get_literature("work").is_err());
            assert!(db.insert_literature(&item).is_err());
            let stored: String = db
                .with_conn(|conn| {
                    conn.query_row(
                        "SELECT bibtex_data FROM literatures WHERE id = 'work'",
                        [],
                        |row| row.get(0),
                    )
                })
                .unwrap();
            assert_eq!(stored, invalid);
        }
    }

    #[test]
    fn conflicting_bibtex_extension_fields_are_rejected_atomically() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("work", "Before");
        item.bibtex_data = Some(models::BibtexData::from_legacy_type("article"));
        db.insert_literature(&item).unwrap();
        let mut edited = db.get_literature("work").unwrap().unwrap();
        edited.title = "After".into();
        edited.bibtex_data.as_mut().unwrap().unknown_fields.insert(
            "TiTle".into(),
            models::BibtexUnknownField {
                value: "collision".into(),
            },
        );
        assert!(db.insert_literature(&edited).is_err());
        let saved = db.get_literature("work").unwrap().unwrap();
        assert_eq!(saved.title, "Before");
        assert!(saved.bibtex_data.unwrap().unknown_fields.is_empty());
        assert_eq!(saved.version, 1);
    }

    #[test]
    fn startup_migration_removes_legacy_literature_type_column() {
        let path = std::env::temp_dir().join(format!(
            "lumen-literature-type-migration-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        {
            let db = Database::new(&path).unwrap();
            db.insert_literature(&create_literature("old", "Old title"))
                .unwrap();
            db.with_conn(|conn| {
                conn.execute(
                    "ALTER TABLE literatures ADD COLUMN type TEXT NOT NULL DEFAULT 'other'",
                    [],
                )?;
                conn.execute("UPDATE literatures SET type='thesis' WHERE id='old'", [])?;
                Ok(())
            })
            .unwrap();
        }

        {
            let db = Database::new(&path).unwrap();
            let has_type: bool = db
                .with_conn(|conn| {
                    conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='type')",
                        [],
                        |row| row.get(0),
                    )
                })
                .unwrap();
            assert!(!has_type);

            let mut old = db.get_literature("old").unwrap().unwrap();
            assert_eq!(old.title, "Old title");
            old.title = "Edited".into();
            db.insert_literature(&old).unwrap();
            db.insert_literature(&create_literature("new", "New title"))
                .unwrap();
            db.init_tables().unwrap();
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn publication_reuse_normalizes_unicode_case_and_whitespace() {
        let db = Database::new(":memory:").unwrap();
        let mut first = create_literature("one", "One");
        first.publication = Some(create_publication("École", PublicationType::Journal));
        db.insert_literature(&first).unwrap();
        let mut second = create_literature("two", "Two");
        second.publication = Some(create_publication(
            "\u{a0}école\u{a0}",
            PublicationType::Journal,
        ));
        db.insert_literature(&second).unwrap();
        let first_id = db
            .get_literature("one")
            .unwrap()
            .unwrap()
            .publication
            .unwrap()
            .id;
        let second_id = db
            .get_literature("two")
            .unwrap()
            .unwrap()
            .publication
            .unwrap()
            .id;
        assert_eq!(first_id, second_id);
        let mut third = create_literature("three", "Three");
        third.publication = Some(create_publication("école", PublicationType::Conference));
        db.insert_literature(&third).unwrap();
        let third_id = db
            .get_literature("three")
            .unwrap()
            .unwrap()
            .publication
            .unwrap()
            .id;
        assert_ne!(first_id, third_id);
    }

    #[test]
    fn changing_publication_type_updates_all_linked_literature() {
        let db = Database::new(":memory:").unwrap();
        let mut first = create_literature("one", "One");
        first.publication = Some(create_publication("Shared venue", PublicationType::Journal));
        db.insert_literature(&first).unwrap();
        let mut first = db.get_literature("one").unwrap().unwrap();
        let mut second = create_literature("two", "Two");
        second.publication = first.publication.clone();
        db.insert_literature(&second).unwrap();
        first.publication.as_mut().unwrap().publication_type = PublicationType::Conference;
        first.publication.as_mut().unwrap().abbreviation = Some("Manual abbreviation".into());
        db.insert_literature(&first).unwrap();
        let a = db
            .get_literature("one")
            .unwrap()
            .unwrap()
            .publication
            .unwrap();
        let b = db
            .get_literature("two")
            .unwrap()
            .unwrap()
            .publication
            .unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(b.publication_type, PublicationType::Conference);
        assert_eq!(b.abbreviation.as_deref(), Some("Manual abbreviation"));
        assert!(b.is_dirty);
    }

    #[test]
    fn publication_type_change_reuses_matching_cross_type_record_first() {
        for (source_type, target_type) in [
            (PublicationType::Journal, PublicationType::Conference),
            (PublicationType::Conference, PublicationType::Book),
            (PublicationType::Book, PublicationType::Journal),
        ] {
            let db = Database::new(":memory:").unwrap();
            let mut item = create_literature("one", "One");
            item.publication = Some(create_publication("Shared venue", source_type));
            db.insert_literature(&item).unwrap();
            let mut item = db.get_literature("one").unwrap().unwrap();
            let source_id = item.publication.as_ref().unwrap().id.clone();
            let mut matching = create_literature("two", "Two");
            matching.publication = Some(create_publication("Shared venue", target_type));
            db.insert_literature(&matching).unwrap();
            let target_id = db
                .get_literature("two")
                .unwrap()
                .unwrap()
                .publication
                .unwrap()
                .id;

            item.publication.as_mut().unwrap().publication_type = target_type;
            db.insert_literature(&item).unwrap();

            let updated = db.get_literature("one").unwrap().unwrap();
            assert_eq!(updated.publication.as_ref().unwrap().id, target_id);
            assert_eq!(
                updated.publication.as_ref().unwrap().publication_type,
                target_type
            );
            let original = db
                .get_literature("two")
                .unwrap()
                .unwrap()
                .publication
                .unwrap();
            assert_eq!(original.id, target_id);
            assert_eq!(original.publication_type, target_type);
            assert_ne!(source_id, target_id);
        }
    }

    #[test]
    fn publication_reuse_trims_names_and_ignores_ascii_case() {
        let db = Database::new(":memory:").unwrap();
        let mut first = create_literature("one", "One");
        first.publication = Some(create_publication("CVPR", PublicationType::Conference));
        db.insert_literature(&first).unwrap();
        let first = db.get_literature("one").unwrap().unwrap();
        let publication_id = first.publication.as_ref().unwrap().id.clone();

        let mut second = create_literature("two", "Two");
        second.publication = Some(create_publication("  cvpr  ", PublicationType::Conference));
        db.insert_literature(&second).unwrap();

        let second = db.get_literature("two").unwrap().unwrap();
        let publication = second.publication.unwrap();
        assert_eq!(publication.id, publication_id);
        assert_eq!(publication.name, "CVPR");
    }

    #[test]
    fn switching_publication_soft_deletes_only_after_last_reference() {
        let db = Database::new(":memory:").unwrap();
        for id in ["one", "two"] {
            let mut item = create_literature(id, id);
            item.publication = Some(create_publication("Original", PublicationType::Journal));
            db.insert_literature(&item).unwrap();
        }
        let mut first = db.get_literature("one").unwrap().unwrap();
        let original_id = first.publication.as_ref().unwrap().id.clone();
        first.publication.as_mut().unwrap().name = "Replacement".into();
        db.insert_literature(&first).unwrap();
        let active: i64 = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT is_deleted FROM publications WHERE id=?1",
                    [&original_id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(active, 0);

        let mut second = db.get_literature("two").unwrap().unwrap();
        second.publication.as_mut().unwrap().name = "Replacement".into();
        db.insert_literature(&second).unwrap();
        let state: (i64, i64) = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT is_deleted,is_dirty FROM publications WHERE id=?1",
                    [&original_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(state, (1, 1));
    }

    #[test]
    fn switching_publication_keeps_record_referenced_by_deleted_literature() {
        let db = Database::new(":memory:").unwrap();
        for id in ["one", "deleted"] {
            let mut item = create_literature(id, id);
            item.publication = Some(create_publication("Original", PublicationType::Journal));
            db.insert_literature(&item).unwrap();
        }
        let mut item = db.get_literature("one").unwrap().unwrap();
        let original_id = item.publication.as_ref().unwrap().id.clone();
        db.with_conn(|conn| {
            conn.execute("UPDATE literatures SET is_deleted=1 WHERE id='deleted'", [])
                .map(|_| ())
        })
        .unwrap();
        item.publication.as_mut().unwrap().name = "Replacement".into();
        db.insert_literature(&item).unwrap();
        let deleted: i64 = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT is_deleted FROM publications WHERE id=?1",
                    [&original_id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(deleted, 0);
    }

    #[test]
    fn reusing_publication_preserves_target_metadata_but_same_record_can_be_edited() {
        let db = Database::new(":memory:").unwrap();
        let mut target = create_literature("target", "Target");
        let mut journal = create_publication("Shared", PublicationType::Journal);
        journal.abbreviation = Some("Correct".into());
        journal.ccf_rank = Some("A".into());
        target.publication = Some(journal);
        db.insert_literature(&target).unwrap();
        let target = db.get_literature("target").unwrap().unwrap();
        let target_publication = target.publication.as_ref().unwrap();

        let mut source = create_literature("source", "Source");
        source.publication = Some(create_publication("Shared", PublicationType::Conference));
        db.insert_literature(&source).unwrap();
        let mut source = db.get_literature("source").unwrap().unwrap();
        let publication = source.publication.as_mut().unwrap();
        publication.publication_type = PublicationType::Journal;
        publication.abbreviation = Some("Wrong".into());
        publication.ccf_rank = Some("B".into());
        db.insert_literature(&source).unwrap();
        let mut source = db.get_literature("source").unwrap().unwrap();
        let publication = source.publication.as_ref().unwrap();
        assert_eq!(publication.id, target_publication.id);
        assert_eq!(publication.abbreviation.as_deref(), Some("Correct"));
        assert_eq!(publication.ccf_rank.as_deref(), Some("A"));
        assert_eq!(publication.version, target_publication.version);

        source.publication.as_mut().unwrap().abbreviation = Some("Manual".into());
        db.insert_literature(&source).unwrap();
        let target = db.get_literature("target").unwrap().unwrap();
        assert_eq!(
            target.publication.unwrap().abbreviation.as_deref(),
            Some("Manual")
        );
    }

    #[test]
    fn explicit_abbreviation_edit_updates_reused_publication() {
        let db = Database::new(":memory:").unwrap();
        let mut target = create_literature("target", "Target");
        let mut journal = create_publication("Shared", PublicationType::Journal);
        journal.abbreviation = Some("Original".into());
        target.publication = Some(journal);
        db.insert_literature(&target).unwrap();
        let mut source = create_literature("source", "Source");
        source.publication = Some(create_publication("Shared", PublicationType::Conference));
        db.insert_literature(&source).unwrap();
        let mut source = db.get_literature("source").unwrap().unwrap();
        let publication = source.publication.as_mut().unwrap();
        publication.publication_type = PublicationType::Journal;
        publication.abbreviation = Some("Manual".into());
        publication.abbreviation_override = true;
        assert!(
            serde_json::to_value(&*publication)
                .unwrap()
                .get("abbreviation_override")
                .is_none()
        );
        db.insert_literature(&source).unwrap();
        let target = db
            .get_literature("target")
            .unwrap()
            .unwrap()
            .publication
            .unwrap();
        let source = db
            .get_literature("source")
            .unwrap()
            .unwrap()
            .publication
            .unwrap();
        assert_eq!(target.id, source.id);
        assert_eq!(target.abbreviation.as_deref(), Some("Manual"));
        assert!(!target.abbreviation_override);
    }

    #[test]
    fn publication_type_case_and_shared_publisher_are_preserved() {
        let db = Database::new(":memory:").unwrap();
        let mut first = create_literature("one", "One");
        let mut publication = create_publication("Example", PublicationType::Conference);
        publication.publisher = Some("Original publisher".into());
        first.publication = Some(publication);
        db.insert_literature(&first).unwrap();
        let mut first = db.get_literature("one").unwrap().unwrap();
        let shared_id = first.publication.as_ref().unwrap().id.clone();
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE publications SET publication_type='Conference' WHERE id=?1",
                [&shared_id],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            db.get_literature("one")
                .unwrap()
                .unwrap()
                .publication
                .unwrap()
                .publication_type,
            PublicationType::Conference
        );

        first
            .bibtex_data
            .as_mut()
            .unwrap()
            .set_publisher(Some("Work publisher".into()));
        db.insert_literature(&first).unwrap();
        let saved = db.get_literature("one").unwrap().unwrap();
        assert_eq!(
            saved.publisher().map(String::as_str),
            Some("Work publisher")
        );
        assert_eq!(
            saved.publication.unwrap().publisher.as_deref(),
            Some("Original publisher")
        );

        let mut second = create_literature("two", "Two");
        second.publication = Some(create_publication("Example", PublicationType::Journal));
        db.insert_literature(&second).unwrap();
        let journal = db
            .get_literature("two")
            .unwrap()
            .unwrap()
            .publication
            .unwrap();
        assert_eq!(journal.publication_type, PublicationType::Journal);
        assert_ne!(journal.id, shared_id);
    }

    #[test]
    fn unknown_publication_type_is_classified_as_other() {
        let db = Database::new(":memory:").unwrap();
        let mut item = create_literature("one", "One");
        item.publication = Some(create_publication("Example", PublicationType::Journal));
        db.insert_literature(&item).unwrap();
        let id = db
            .get_literature("one")
            .unwrap()
            .unwrap()
            .publication
            .unwrap()
            .id;
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE publications SET publication_type='future_kind' WHERE id=?1",
                [&id],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            db.get_literature("one")
                .unwrap()
                .unwrap()
                .publication
                .unwrap()
                .publication_type,
            PublicationType::Other
        );
        assert_eq!(
            db.get_dirty_publications().unwrap()[0].publication_type,
            PublicationType::Other
        );
        db.init_tables().unwrap();
        let stored: String = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT publication_type FROM publications WHERE id=?1",
                    [&id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(stored, "other");
    }

    #[test]
    fn author_sort_change_advances_relation_generation_only_when_changed() {
        let db = Database::new(":memory:").unwrap();
        let author = Author {
            id: "a".into(),
            first_name: "A".into(),
            last_name: "B".into(),
            middle_name: None,
            is_dirty: true,
            is_deleted: false,
            version: 1,
            created_at: 0,
            updated_at: 0,
        };
        db.with_conn(|c| { c.execute("INSERT INTO literature_authors (literature_id,author_id,sort_order,is_dirty,is_deleted,version,updated_at) VALUES ('l','a',0,0,0,1,0)", [])?; Database::set_authors(c, "l", std::slice::from_ref(&author))?; let v: i32 = c.query_row("SELECT version FROM literature_authors", [], |r| r.get(0))?; assert_eq!(v, 1); Database::set_authors(c, "l", &[author])?; c.execute("UPDATE literature_authors SET sort_order=1,is_dirty=0 WHERE literature_id='l'", [])?; Ok(()) }).unwrap();
        db.with_conn(|c| {
            let author = Author {
                id: "a".into(),
                first_name: "A".into(),
                last_name: "B".into(),
                middle_name: None,
                is_dirty: true,
                is_deleted: false,
                version: 1,
                created_at: 0,
                updated_at: 0,
            };
            Database::set_authors(c, "l", &[author])?;
            let v: i32 = c.query_row("SELECT version FROM literature_authors", [], |r| r.get(0))?;
            assert_eq!(v, 2);
            Ok(())
        })
        .unwrap();
    }
}
