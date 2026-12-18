use super::Database;
use log::{debug, info, warn};
use models::{FeedItem, LiteratureType};
use rusqlite::{Connection, OptionalExtension, Result, Row, params};

const COLUMNS: &str = "id,title,feed_id,is_read,is_added_to_library,added_at,authors,year,type,journal,publisher,abstract_text,doi,url,volume,issue,pages,published_at,is_dirty,is_deleted,version,updated_at";

pub(crate) fn parse_feed_item_type(value: &str) -> serde_json::Result<LiteratureType> {
    serde_json::from_str(value)
        .or_else(|_| serde::Deserialize::deserialize(serde::de::value::StrDeserializer::new(value)))
}

fn read_item(row: &Row<'_>) -> Result<FeedItem> {
    let mut item = models::create_feed_item(
        row.get::<_, String>(0)?,
        row.get::<_, String>(1)?,
        row.get::<_, String>(2)?,
    );
    item.is_read = row.get(3)?;
    item.is_added_to_library = row.get(4)?;
    item.added_at = row.get(5)?;
    item.authors = row
        .get::<_, Option<String>>(6)?
        .map(|v| {
            serde_json::from_str(&v).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    6,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()?
        .unwrap_or_default();
    item.year = row.get(7)?;
    item.literature_type = row
        .get::<_, Option<String>>(8)?
        .map(|v| {
            parse_feed_item_type(&v).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    8,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()?
        .unwrap_or(models::LiteratureType::Article);
    item.journal = row.get(9)?;
    item.publisher = row.get(10)?;
    item.abstract_text = row.get(11)?;
    item.doi = row.get(12)?;
    item.url = row.get(13)?;
    item.volume = row.get(14)?;
    item.issue = row.get(15)?;
    item.pages = row.get(16)?;
    item.published_at = row.get(17)?;
    item.is_dirty = row.get(18)?;
    item.is_deleted = row.get(19)?;
    item.version = row.get(20)?;
    item.updated_at = row.get(21)?;
    Ok(item)
}

fn items_for_feed(
    conn: &Connection,
    feed_id: &str,
    include_deleted: bool,
) -> Result<Vec<FeedItem>> {
    conn.prepare(&format!("SELECT {COLUMNS} FROM feed_items WHERE feed_id=?1 AND (?2 OR is_deleted=0) ORDER BY added_at DESC,id"))?
        .query_map(params![feed_id, include_deleted], read_item)?.collect()
}

impl Database {
    /// A consistent refresh source, including tombstones. Services decide matching.
    pub fn read_feed_refresh(&self, feed_id: &str) -> Result<(u64, Vec<FeedItem>)> {
        self.with_transaction(|tx| Ok((tx.total_changes(), items_for_feed(tx, feed_id, true)?)))
    }

    /// Atomic CRUD batch; reject a stale source before writing anything.
    pub fn apply_feed_refresh(
        &self,
        revision: u64,
        inserted: &[FeedItem],
        updated: &[(FeedItem, i32)],
    ) -> Result<()> {
        self.with_transaction(|tx| {
            if tx.total_changes() != revision { return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other("Subscription data changed; refresh again")))); }
            let mut insert = tx.prepare_cached("INSERT INTO feed_items (id,title,feed_id,is_read,is_added_to_library,added_at,authors,year,type,journal,publisher,abstract_text,doi,url,volume,issue,pages,published_at,is_dirty,is_deleted,version,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,1,?19,1,?20)")?;
            for item in inserted {
                let authors = serde_json::to_string(&item.authors).map_err(|_| rusqlite::Error::InvalidQuery)?;
                let kind = serde_json::to_string(&item.literature_type).map_err(|_| rusqlite::Error::InvalidQuery)?;
                insert.execute(params![item.id,item.title,item.feed_id,item.is_read,item.is_added_to_library,item.added_at,authors,item.year,kind,item.journal,item.publisher,item.abstract_text,item.doi,item.url,item.volume,item.issue,item.pages,item.published_at,item.is_deleted,item.updated_at])?;
            }
            let mut update = tx.prepare_cached("UPDATE feed_items SET title=?1,authors=?2,year=?3,type=?4,journal=?5,publisher=?6,abstract_text=?7,doi=?8,url=?9,volume=?10,issue=?11,pages=?12,published_at=?13,is_dirty=1,version=version+1,updated_at=?14 WHERE id=?15 AND version=?16 AND is_deleted=0")?;
            for (item, version) in updated {
                let authors = serde_json::to_string(&item.authors).map_err(|_| rusqlite::Error::InvalidQuery)?;
                let kind = serde_json::to_string(&item.literature_type).map_err(|_| rusqlite::Error::InvalidQuery)?;
                if update.execute(params![item.title,authors,item.year,kind,item.journal,item.publisher,item.abstract_text,item.doi,item.url,item.volume,item.issue,item.pages,item.published_at,chrono::Local::now().timestamp(),item.id,version])? != 1 { return Err(rusqlite::Error::QueryReturnedNoRows); }
            }
            Ok(())
        })
    }

    pub fn get_feed_items_by_feed(&self, feed_id: &str) -> Result<Vec<FeedItem>> {
        self.with_conn(|conn| items_for_feed(conn, feed_id, false))
    }

    pub fn get_feed_item(&self, id: &str) -> Result<Option<FeedItem>> {
        self.with_conn(|conn| {
            conn.query_row(
                &format!("SELECT {COLUMNS} FROM feed_items WHERE id=?1 AND is_deleted=0"),
                [id],
                read_item,
            )
            .optional()
        })
    }

    pub fn update_feed_item_read_status(&self, id: &str, is_read: bool) -> Result<()> {
        debug!("数据库: 更新订阅条目已读状态 (ID: {id}, is_read: {is_read})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feed_items SET is_read = ?1, is_dirty = 1, version = version + 1, updated_at = ?2 WHERE id = ?3 AND is_read != ?1",
                params![is_read, chrono::Local::now().timestamp(), id],
            )?;
            if rows == 0 {
                debug!("数据库: 订阅条目已读状态未变化或记录不存在 (ID: {id})");
            }
            Ok(())
        })
    }

    /// Update active subscription items atomically, returning the number changed.
    pub fn update_feed_items_read_status(&self, ids: &[String], is_read: bool) -> Result<usize> {
        self.with_transaction(|tx| {
            let mut stmt = tx.prepare_cached(
                "UPDATE feed_items SET is_read = ?1, is_dirty = 1, version = version + 1, updated_at = ?2 WHERE id = ?3 AND is_deleted = 0 AND is_read != ?1",
            )?;
            let now = chrono::Local::now().timestamp();
            let mut changed = 0;
            for id in ids {
                changed += stmt.execute(params![is_read, now, id])?;
            }
            Ok(changed)
        })
    }

    pub fn update_feed_item_added_status(&self, id: &str, is_added: bool) -> Result<()> {
        debug!("数据库: 更新订阅条目库状态 (ID: {id}, is_added: {is_added})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feed_items SET is_added_to_library = ?1, is_dirty = 1, version = version + 1, updated_at = ?2 WHERE id = ?3 AND is_added_to_library != ?1",
                params![is_added, chrono::Local::now().timestamp(), id],
            )?;
            if rows == 0 {
                debug!("数据库: 订阅条目入库状态未变化或记录不存在 (ID: {id})");
            }
            Ok(())
        })
    }

    pub fn delete_feed_item(&self, id: &str) -> Result<()> {
        info!("数据库: 准备删除订阅条目 (ID: {id})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feed_items SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
                params![chrono::Local::now().timestamp(), id],
            )?;
            if rows > 0 {
                debug!("数据库: 订阅条目 (ID: {id}) 已标记为删除");
            } else {
                warn!("数据库: 删除订阅条目失败，未找到 ID 为 {id} 的记录");
            }
            Ok(())
        })
    }

    pub fn delete_items_by_feed(&self, feed_id: &str) -> Result<()> {
        info!("数据库: 准备删除订阅源的所有条目 (FeedID: {feed_id})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feed_items SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE feed_id = ?2",
                params![chrono::Local::now().timestamp(), feed_id],
            )?;
            info!("数据库: 已将订阅源 {feed_id} 的 {rows} 个条目标记为删除");
            Ok(())
        })
    }

    pub fn get_dirty_feed_items(&self) -> Result<Vec<FeedItem>> {
        self.with_conn(|conn| {
            conn.prepare(&format!(
                "SELECT {COLUMNS} FROM feed_items WHERE is_dirty=1"
            ))?
            .query_map([], read_item)?
            .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_item_type_accepts_legacy_text_and_normalizes_sync_import() {
        let source = Database::new(":memory:").unwrap();
        let destination = Database::new(":memory:").unwrap();
        let feed_id = uuid::Uuid::new_v4().to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let feed = models::create_feed(&feed_id, "Test", models::FeedType::Rss);
        source.insert_feed(&feed).unwrap();
        destination.insert_feed(&feed).unwrap();
        let mut item = models::create_feed_item(&id, "Book", &feed_id);
        item.literature_type = LiteratureType::Book;
        let (revision, _) = source.read_feed_refresh(&feed_id).unwrap();
        source.apply_feed_refresh(revision, &[item], &[]).unwrap();
        source
            .with_conn(|conn| {
                conn.execute("UPDATE feed_items SET type='book' WHERE id=?1", [&id])?;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            source.read_feed_refresh(&feed_id).unwrap().1[0].literature_type,
            LiteratureType::Book
        );

        let record = source
            .read_sync_snapshot()
            .unwrap()
            .into_iter()
            .find(|row| {
                row.entity_type == crate::SyncEntityType::FeedItem
                    && row.payload["id"] == id.as_str()
            })
            .unwrap();
        assert_eq!(record.payload["type"], "book");
        destination
            .apply_remote_download_atomically(&[record], |_, _| models::sync::DownloadAction::Apply)
            .unwrap();
        let stored: String = destination
            .with_conn(|conn| {
                conn.query_row("SELECT type FROM feed_items WHERE id=?1", [&id], |row| {
                    row.get(0)
                })
            })
            .unwrap();
        assert_eq!(stored, r#""book""#);
        assert_eq!(
            destination
                .get_feed_item(&id)
                .unwrap()
                .unwrap()
                .literature_type,
            LiteratureType::Book
        );
    }

    #[test]
    fn batch_read_status_is_atomic_and_only_marks_changed_active_items() {
        let db = Database::new(":memory:").unwrap();
        db.insert_feed(&models::create_feed("feed", "Feed", models::FeedType::Rss))
            .unwrap();
        let items = ["unread", "already-read", "deleted"]
            .map(|id| models::create_feed_item(id, id, "feed"));
        let revision = db.read_feed_refresh("feed").unwrap().0;
        db.apply_feed_refresh(revision, &items, &[]).unwrap();
        db.update_feed_item_read_status("already-read", true)
            .unwrap();
        db.delete_feed_item("deleted").unwrap();
        let original = db.get_feed_item("already-read").unwrap().unwrap();
        let ids = ["unread", "already-read", "deleted", "missing", "unread"].map(str::to_owned);
        assert_eq!(db.update_feed_items_read_status(&ids, true).unwrap(), 1);
        let changed = db.get_feed_item("unread").unwrap().unwrap();
        assert!(changed.is_read && changed.is_dirty);
        assert_eq!(changed.version, items[0].version + 1);
        assert_eq!(
            db.get_feed_item("already-read").unwrap().unwrap().version,
            original.version
        );
        assert_eq!(db.update_feed_items_read_status(&ids, true).unwrap(), 0);

        db.with_conn(|conn| {
            conn.execute_batch("CREATE TRIGGER fail_batch_read BEFORE UPDATE ON feed_items WHEN OLD.id = 'already-read' BEGIN SELECT RAISE(ABORT, 'test failure'); END")
        }).unwrap();
        assert!(db.update_feed_items_read_status(&ids, false).is_err());
        assert!(db.get_feed_item("unread").unwrap().unwrap().is_read);
        assert!(db.get_feed_item("already-read").unwrap().unwrap().is_read);
    }
}
