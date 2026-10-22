use super::Database;
use log::{debug, info, warn};
use models::constructors::*;
use models::{Feed, FeedType};
use rusqlite::{Result, params};
use serde_json;

impl Database {
    // --- Feed Operations (Main DB) ---

    pub fn insert_feed(&self, feed: &Feed) -> Result<()> {
        info!("数据库: 准备写入订阅源 '{}' (ID: {})", feed.name, feed.id);
        let type_str = serde_json::to_string(&feed.feed_type)
            .unwrap_or_else(|_| "\"rss\"".to_string())
            .trim_matches('"')
            .to_string();

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO feeds (id, name, title, feed_type, url, last_updated_at, update_interval, is_dirty, is_deleted, version, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![feed.id, feed.name, feed.title, type_str, feed.url, feed.last_updated_at, feed.update_interval, feed.is_dirty, feed.is_deleted, feed.version, feed.created_at, feed.updated_at],
            )?;
            Ok(())
        })
    }

    /// Persist only fields returned by a subscription refresh.
    pub fn update_feed_source(&self, id: &str, title: Option<&str>, updated: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute("UPDATE feeds SET title=COALESCE(?1,title),last_updated_at=?2,is_dirty=1,version=version+1,updated_at=?3 WHERE id=?4 AND is_deleted=0 AND (title IS NOT COALESCE(?1,title) OR last_updated_at IS NOT ?2)", params![title,updated,chrono::Local::now().timestamp(),id])?;
            Ok(())
        })
    }

    pub fn get_all_feeds(&self) -> Result<Vec<Feed>> {
        debug!("数据库: 正在获取所有订阅源列表");
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT id, name, title, feed_type, url, last_updated_at, update_interval, is_dirty, is_deleted, version, created_at, updated_at FROM feeds WHERE is_deleted = 0")?;
            let feed_iter = stmt.query_map([], |row| {
                let type_str: String = row.get(3)?;
                let feed_type: FeedType =
                    serde_json::from_str(&format!("\"{type_str}\"")).unwrap_or(FeedType::Rss);

                let mut feed = create_feed(
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    feed_type,
                );
                feed.title = row.get(2)?;
                feed.url = row.get(4)?;
                feed.last_updated_at = row.get(5)?;
                feed.update_interval = row.get(6)?;
                feed.is_dirty = row.get(7)?;
                feed.is_deleted = row.get(8)?;
                feed.version = row.get(9)?;
                feed.created_at = row.get(10)?;
                feed.updated_at = row.get(11)?;
                Ok(feed)
            })?;

            let mut feeds = Vec::new();
            for f in feed_iter {
                feeds.push(f?);
            }
            debug!("数据库: 成功获取 {} 个订阅源", feeds.len());
            Ok(feeds)
        })
    }

    pub fn get_feed(&self, id: &str) -> Result<Option<Feed>> {
        debug!("数据库: 正在获取订阅源 (ID: {id})");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, title, feed_type, url, last_updated_at, update_interval, is_dirty, is_deleted, version, created_at, updated_at FROM feeds WHERE id = ?1 AND is_deleted = 0",
            )?;
            let mut rows = stmt.query([id])?;
            if let Some(row) = rows.next()? {
                let type_str: String = row.get(3)?;
                let feed_type: FeedType =
                    serde_json::from_str(&format!("\"{type_str}\"")).unwrap_or(FeedType::Rss);
                let mut feed = create_feed(row.get::<_, String>(0)?, row.get::<_, String>(1)?, feed_type);
                feed.title = row.get(2)?;
                feed.url = row.get(4)?;
                feed.last_updated_at = row.get(5)?;
                feed.update_interval = row.get(6)?;
                feed.is_dirty = row.get(7)?;
                feed.is_deleted = row.get(8)?;
                feed.version = row.get(9)?;
                feed.created_at = row.get(10)?;
                feed.updated_at = row.get(11)?;
                Ok(Some(feed))
            } else {
                Ok(None)
            }
        })
    }

    pub fn update_feed(&self, feed: &Feed) -> Result<()> {
        info!(
            "数据库: 正在更新订阅源信息 '{}' (ID: {})",
            feed.name, feed.id
        );
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feeds SET name = ?1, url = ?2, update_interval = ?3, is_dirty = 1, version = version + 1, updated_at = ?4 WHERE id = ?5 AND is_deleted=0 AND (name IS NOT ?1 OR url IS NOT ?2 OR update_interval IS NOT ?3)",
                params![feed.name, feed.url, feed.update_interval, chrono::Local::now().timestamp(), feed.id],
            )?;
            if rows == 0 {
                debug!("数据库: 订阅源无需更新或已移除 (ID: {})", feed.id);
            }
            Ok(())
        })
    }

    pub fn delete_feed(&self, id: &str) -> Result<()> {
        info!("数据库: 准备删除订阅源 (ID: {id})");
        self.with_conn(|conn| {
            let rows = conn.execute(
                "UPDATE feeds SET is_deleted = 1, is_dirty = 1, version = version + 1, updated_at = ?1 WHERE id = ?2",
                params![chrono::Local::now().timestamp(), id]
            )?;
            if rows > 0 {
                debug!("数据库: 订阅源 (ID: {id}) 已标记为删除");
            } else {
                warn!("数据库: 删除订阅源失败，未找到 ID 为 {id} 的记录");
            }
            Ok(())
        })
    }

    // --- 同步支持方法 ---

    pub fn get_dirty_feeds(&self) -> Result<Vec<Feed>> {
        debug!("数据库: 正在获取待同步订阅源记录");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, title, feed_type, url, last_updated_at, update_interval, is_dirty, is_deleted, version, created_at, updated_at FROM feeds WHERE is_dirty = 1"
            )?;
            let iter = stmt.query_map([], |row| {
                let type_str: String = row.get(3)?;
                let feed_type: FeedType =
                    serde_json::from_str(&format!("\"{type_str}\"")).unwrap_or(FeedType::Rss);

                let mut feed = create_feed(
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    feed_type,
                );
                feed.title = row.get(2)?;
                feed.url = row.get(4)?;
                feed.last_updated_at = row.get(5)?;
                feed.update_interval = row.get(6)?;
                feed.is_dirty = row.get(7)?;
                feed.is_deleted = row.get(8)?;
                feed.version = row.get(9)?;
                feed.created_at = row.get(10)?;
                feed.updated_at = row.get(11)?;
                Ok(feed)
            })?;
            let feeds = iter.collect::<Result<Vec<_>>>()?;
            debug!("数据库: 获取到 {} 个待同步订阅源", feeds.len());
            Ok(feeds)
        })
    }
}
