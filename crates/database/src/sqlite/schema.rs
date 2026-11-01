use log::debug;
use rusqlite::{OptionalExtension, Result, params};

use super::Database;

impl Database {
    pub(super) fn init_tables(&self) -> Result<()> {
        debug!("正在初始化数据库表结构...");
        let added_sync_columns = self.with_conn(|conn| {
            // 1. 文献主表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literatures (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    year INTEGER,
                    month INTEGER,
                    day INTEGER,
                    publication_id TEXT,
                    volume TEXT,
                    issue TEXT,
                    pages TEXT,
                    abstract_text TEXT,
                    doi TEXT,
                    arxiv_id TEXT,
                    url TEXT,
                    rating INTEGER DEFAULT 0,
                    reading_status TEXT DEFAULT 'Unread',
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 出版源表 (期刊/会议/书籍)
            conn.execute(
                "CREATE TABLE IF NOT EXISTS publications (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    publication_type TEXT NOT NULL,
                    abbreviation TEXT,
                    publisher TEXT,
                    ccf_rank TEXT,
                    jcr_rank TEXT,
                    cas_rank TEXT,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 2. 作者表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS authors (
                    id TEXT PRIMARY KEY,
                    first_name TEXT NOT NULL,
                    last_name TEXT NOT NULL,
                    middle_name TEXT,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 3. 关联表：文献-作者 (多对多)
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literature_authors (
                    literature_id TEXT NOT NULL,
                    author_id TEXT NOT NULL,
                    sort_order INTEGER DEFAULT 0,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (literature_id, author_id)
                )",
                [],
            )?;

            // 4. 文件夹/分类表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS folders (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    folder_type TEXT NOT NULL,
                    parent_id TEXT,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 5. 关联表：文献-文件夹
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literature_folders (
                    literature_id TEXT NOT NULL,
                    folder_id TEXT NOT NULL,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (literature_id, folder_id)
                )",
                [],
            )?;

            // 6. 标签表 (升级为独立实体)
            conn.execute(
                "CREATE TABLE IF NOT EXISTS tags (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    color TEXT DEFAULT '#808080',
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 确保未删除的标签名称唯一 (应用层辅助，但数据库层也加上唯一索引以防万一)
            // 注意：这里使用部分索引 (Partial Index) 来允许软删除的同名标签存在
            conn.execute(
                "CREATE UNIQUE INDEX IF NOT EXISTS idx_tags_name_active ON tags(name) WHERE is_deleted = 0",
                [],
            )?;

            // 7. 关联表：文献-标签
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literature_tags (
                    literature_id TEXT NOT NULL,
                    tag_id TEXT NOT NULL,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (literature_id, tag_id)
                )",
                [],
            )?;

            // 8. 附件表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS attachments (
                    id TEXT PRIMARY KEY,
                    literature_id TEXT NOT NULL,
                    file_path TEXT NOT NULL,
                    file_name TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    mime_type TEXT,
                    etag TEXT,
                    hash TEXT,
                    is_main BOOLEAN DEFAULT 0,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 9. 订阅 Feeds 表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS feeds (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    title TEXT,
                    feed_type TEXT NOT NULL,
                    url TEXT,
                    last_updated_at TEXT,
                    update_interval INTEGER DEFAULT 24,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    created_at INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;
            // 兼容旧库：已存在的 feeds 表可能缺少 title 列
            let has_title: bool = conn
                .query_row(
                    "SELECT COUNT(*) FROM pragma_table_info('feeds') WHERE name='title'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .map(|c| c > 0)
                .unwrap_or(false);
            if !has_title {
                conn.execute("ALTER TABLE feeds ADD COLUMN title TEXT", [])?;
            }

            // 10. 订阅条目表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS feed_items (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    feed_id TEXT NOT NULL,
                    is_read BOOLEAN DEFAULT 0,
                    is_added_to_library BOOLEAN DEFAULT 0,
                    added_at TEXT NOT NULL,
                    authors TEXT,
                    year INTEGER,
                    type TEXT,
                    journal TEXT,
                    publisher TEXT,
                    abstract_text TEXT,
                    doi TEXT,
                    url TEXT,
                    volume TEXT,
                    issue TEXT,
                    pages TEXT,
                    published_at TEXT,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    updated_at INTEGER NOT NULL DEFAULT 0
                )",
                [],
            )?;

            // 11. 引用关系表 (文献之间的引用关系)
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literature_citations (
                    source_id TEXT NOT NULL,
                    target_id TEXT NOT NULL,
                    is_dirty BOOLEAN DEFAULT 1,
                    is_deleted BOOLEAN DEFAULT 0,
                    version INTEGER DEFAULT 1,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY (source_id, target_id)
                )",
                [],
            )?;

            // 12. 同步元数据表 (记录上次同步时间等)
            conn.execute(
                "CREATE TABLE IF NOT EXISTS sync_meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                )",
                [],
            )?;

            // 13. PDF 注释表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS annotations (
                    id TEXT PRIMARY KEY,
                    document_id TEXT NOT NULL,
                    page INTEGER NOT NULL,
                    kind TEXT NOT NULL,
                    color TEXT NOT NULL,
                    range TEXT, -- JSON
                    note TEXT,
                    rect_x REAL,
                    rect_y REAL,
                    rect_w REAL,
                    rect_h REAL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    version INTEGER DEFAULT 1,
                    is_deleted INTEGER DEFAULT 0,
                    is_dirty INTEGER DEFAULT 0
                )",
                [],
            )?;

            // 为文档 ID 和页码创建索引
            conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_annotations_doc_page ON annotations(document_id, page)",
                [],
            )?;

            // 14. 文献笔记独立表（从 literatures.notes 拆分，1:N 多笔记）
            conn.execute(
                "CREATE TABLE IF NOT EXISTS literature_notes (
                    id              TEXT PRIMARY KEY,
                    literature_id   TEXT NOT NULL,
                    title           TEXT NOT NULL DEFAULT '',
                    content         TEXT NOT NULL DEFAULT '',
                    sort_order      INTEGER NOT NULL DEFAULT 0,
                    created_at      INTEGER NOT NULL,
                    updated_at      INTEGER NOT NULL DEFAULT 0,
                    is_deleted      INTEGER DEFAULT 0,
                    is_dirty        INTEGER DEFAULT 0,
                    version         INTEGER DEFAULT 1
                )",
                [],
            )?;

            // 新数据库同步使用云端版本，而不是现有的本地 `version`。
            // 这里同时处理新库和历史库：SQLite 无法为 ALTER TABLE 使用
            // `IF NOT EXISTS`，因此先查询实际列再补齐。
            let mut added_sync_columns = false;
            for entity in models::SyncEntityType::ALL {
                let table = entity.as_str();
                let has_synced_version: bool = conn
                    .query_row(
                        &format!(
                            "SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = 'synced_version'"
                        ),
                        [],
                        |row| row.get::<_, i64>(0),
                    )
                    .map(|count| count > 0)?;
                if !has_synced_version {
                    conn.execute(
                        &format!("ALTER TABLE {table} ADD COLUMN synced_version INTEGER NOT NULL DEFAULT 0"),
                        [],
                    )?;
                    added_sync_columns = true;
                }
            }

            conn.execute(
                "CREATE TABLE IF NOT EXISTS sync_conflicts (
                    entity_type TEXT NOT NULL,
                    entity_id TEXT NOT NULL,
                    local_record TEXT NOT NULL,
                    remote_record TEXT NOT NULL,
                    remote_version INTEGER NOT NULL,
                    detected_at INTEGER NOT NULL,
                    PRIMARY KEY (entity_type, entity_id)
                )",
                [],
            )?;

            // 文件同步协议状态表
            conn.execute(
                "CREATE TABLE IF NOT EXISTS file_sync_local_cache (
                    attachment_id TEXT PRIMARY KEY,
                    attachment_version INTEGER NOT NULL,
                    file_path TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    modified_secs INTEGER NOT NULL,
                    modified_nanos INTEGER NOT NULL,
                    sha256 TEXT NOT NULL
                )",
                [],
            )?;

            conn.execute(
                "CREATE TABLE IF NOT EXISTS file_sync_baselines (
                    attachment_id TEXT NOT NULL,
                    target_fingerprint TEXT NOT NULL,
                    object_key TEXT NOT NULL,
                    remote_version TEXT NOT NULL,
                    local_sha256 TEXT NOT NULL,
                    local_presence BOOLEAN NOT NULL,
                    last_success_at INTEGER NOT NULL,
                    PRIMARY KEY (attachment_id, target_fingerprint)
                )",
                [],
            )?;

            conn.execute(
                "CREATE TABLE IF NOT EXISTS file_sync_conflicts (
                    attachment_id TEXT NOT NULL,
                    target_fingerprint TEXT NOT NULL,
                    object_key TEXT NOT NULL,
                    remote_version TEXT NOT NULL,
                    local_sha256 TEXT NOT NULL,
                    reason TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (attachment_id, target_fingerprint, reason)
                )",
                [],
            )?;

            conn.execute(
                "CREATE TABLE IF NOT EXISTS file_sync_downloads (
                    attachment_id TEXT NOT NULL,
                    target_fingerprint TEXT NOT NULL,
                    object_key TEXT NOT NULL,
                    remote_version TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY (attachment_id, target_fingerprint)
                )",
                [],
            )?;

            Ok(added_sync_columns)
        })?;

        // The marker distinguishes a pre-stage-1 database (which needs a
        // conservative dirty migration) from a database that already has the
        // new columns and may contain successfully synchronized records.
        // Run the data change in one transaction so a failed startup cannot
        // leave a partially migrated set of entities.
        self.migrate_legacy_sync_state(added_sync_columns)?;
        self.with_transaction(|tx| {
            tx.execute(
                "UPDATE publications SET publication_type='other' WHERE LOWER(publication_type) NOT IN ('journal','conference','book','book_chapter','book_part','proceedings','booklet','manual','masters_thesis','phd_thesis','technical_report','unpublished','preprint','webpage','other')",
                [],
            )?;
            let missing_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT l.id FROM literatures l WHERE l.is_deleted=0 AND NOT EXISTS (SELECT 1 FROM publications p WHERE p.id=l.publication_id AND p.is_deleted=0)",
                )?;
                let ids = stmt.query_map([], |row| row.get(0))?.collect::<Result<_>>()?;
                ids
            };
            let now = chrono::Utc::now().timestamp();
            for id in missing_ids {
                let publication_id = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO publications (id,name,publication_type,is_dirty,is_deleted,version,created_at,updated_at,synced_version) VALUES (?1,'','other',1,0,1,?2,?2,0)",
                    params![publication_id, now],
                )?;
                tx.execute(
                    "UPDATE literatures SET publication_id=?1,is_dirty=1,version=version+1,updated_at=?2 WHERE id=?3",
                    params![publication_id, now, id],
                )?;
            }
            let has_legacy_type: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name = 'type')",
                [],
                |row| row.get(0),
            )?;
            if has_legacy_type {
                tx.execute("ALTER TABLE literatures DROP COLUMN type", [])?;
            }

            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name = 'bibtex_data')",
                [],
                |row| row.get(0),
            )?;
            if !exists {
                tx.execute("ALTER TABLE literatures ADD COLUMN bibtex_data TEXT", [])?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO sync_meta (key, value) VALUES ('bibtex_storage_schema', '1')",
                [],
            )?;
            let version: String = tx.query_row(
                "SELECT value FROM sync_meta WHERE key = 'bibtex_storage_schema'", [], |row| row.get(0),
            )?;
            if version != "1" {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(())
        })
    }

    fn migrate_legacy_sync_state(&self, added_sync_columns: bool) -> Result<()> {
        const MARKER: &str = "database_sync_state_migrated_v1";
        self.with_transaction(|tx| {
            let already_migrated: Option<String> = tx
                .query_row(
                    "SELECT value FROM sync_meta WHERE key = ?1",
                    [MARKER],
                    |row| row.get(0),
                )
                .optional()?;
            if already_migrated.is_none() {
                if added_sync_columns {
                    for entity in models::SyncEntityType::ALL {
                        let table = entity.as_str();
                        tx.execute(
                            &format!("UPDATE {table} SET is_dirty = 1, synced_version = 0"),
                            [],
                        )?;
                    }
                }
                tx.execute(
                    "INSERT INTO sync_meta (key, value) VALUES (?1, '1')",
                    [MARKER],
                )?;
            }
            Ok(())
        })
    }

    pub(super) fn init_default_data(&self) -> Result<()> {
        debug!("初始化默认数据（内置文件夹和订阅源）");
        self.with_conn(Self::insert_default_data)
    }

    pub(crate) fn insert_default_data(conn: &rusqlite::Connection) -> Result<()> {
        let now = chrono::Local::now().timestamp();

        // 内置文件夹（INSERT OR IGNORE 确保仅首次创建）
        conn.execute(
                "INSERT OR IGNORE INTO folders (id, name, folder_type, parent_id, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, NULL, 1, 0, 1, ?4, ?4)",
                params![models::ids::FOLDER_ALL, "All Literature", "all", now],
            )?;
        conn.execute(
                "INSERT OR IGNORE INTO folders (id, name, folder_type, parent_id, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, NULL, 1, 0, 1, ?4, ?4)",
                params![models::ids::FOLDER_UNCATEGORIZED, "Uncategorized", "uncategorized", now],
            )?;
        conn.execute(
                "INSERT OR IGNORE INTO folders (id, name, folder_type, parent_id, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, NULL, 1, 0, 1, ?4, ?4)",
                params![models::ids::FOLDER_TRASH, "Trash", "trash", now],
            )?;

        // 内置订阅源
        conn.execute(
                "INSERT OR IGNORE INTO feeds (id, name, feed_type, url, update_interval, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, NULL, 24, 1, 0, 1, ?4, ?4)",
                params![models::ids::FEED_ALL, "All Subscriptions", "rss", now],
            )?;
        conn.execute(
                "INSERT OR IGNORE INTO feeds (id, name, feed_type, url, update_interval, is_dirty, is_deleted, version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, NULL, 24, 1, 0, 1, ?4, ?4)",
                params![models::ids::FEED_UNREAD, "Unread", "rss", now],
            )?;

        debug!("默认数据初始化完成");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Database;
    use crate::{SyncEntityKey, SyncEntityType};

    #[test]
    fn disk_full_during_bibtex_migration_rolls_back_new_column() {
        let db = Database::new(":memory:").unwrap();
        db.insert_literature(&models::create_literature("legacy", "Original"))
            .unwrap();
        db.with_conn(|conn| {
            conn.execute("ALTER TABLE literatures DROP COLUMN bibtex_data", [])?;
            conn.execute("DELETE FROM sync_meta WHERE key='bibtex_storage_schema'", [])?;
            conn.execute_batch("CREATE TRIGGER fill_on_bibtex_marker BEFORE INSERT ON sync_meta WHEN NEW.key='bibtex_storage_schema' BEGIN INSERT INTO sync_meta(key,value) VALUES ('test_padding', printf('%.*c', 2000000, 'x')); END;")?;
            let pages: i64 = conn.query_row("PRAGMA page_count", [], |row| row.get(0))?;
            conn.pragma_update(None, "max_page_count", pages)?;
            Ok(())
        }).unwrap();
        let error = db.init_tables().unwrap_err();
        assert!(
            matches!(error, rusqlite::Error::SqliteFailure(ref inner, _) if inner.code == rusqlite::ErrorCode::DiskFull),
            "{error:?}"
        );
        db.with_conn(|conn| {
            let has_column: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='bibtex_data')", [], |row| row.get(0))?;
            assert!(!has_column);
            let title: String = conn.query_row("SELECT title FROM literatures WHERE id='legacy'", [], |row| row.get(0))?;
            assert_eq!(title, "Original");
            let marker_exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_meta WHERE key='bibtex_storage_schema')", [], |row| row.get(0))?;
            assert!(!marker_exists);
            Ok(())
        }).unwrap();
    }

    #[test]
    fn interrupted_sqlite_transaction_preserves_original_data() {
        const CHILD: &str = "LUMEN_BIBTEX_INTERRUPTION_DB";
        if let Some(path) = std::env::var_os(CHILD) {
            let conn = rusqlite::Connection::open(path).unwrap();
            conn.execute_batch(
                "BEGIN IMMEDIATE; UPDATE literatures SET title='Uncommitted' WHERE id='legacy';",
            )
            .unwrap();
            std::process::exit(23);
        }
        let path = std::env::temp_dir().join(format!(
            "lumen-bibtex-interrupt-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        {
            let db = Database::new(&path).unwrap();
            db.insert_literature(&models::create_literature("legacy", "Original"))
                .unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("sqlite::schema::tests::interrupted_sqlite_transaction_preserves_original_data")
            .env(CHILD, &path)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(23));
        {
            let db = Database::new(&path).unwrap();
            let saved = db.get_literature("legacy").unwrap().unwrap();
            assert_eq!(saved.title, "Original");
            assert_eq!(saved.version, 2);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn interrupted_bibtex_migration_can_restart() {
        const CHILD: &str = "LUMEN_BIBTEX_MIGRATION_INTERRUPT_DB";
        if let Some(path) = std::env::var_os(CHILD) {
            let conn = rusqlite::Connection::open(path).unwrap();
            conn.execute_batch("BEGIN IMMEDIATE; ALTER TABLE literatures ADD COLUMN bibtex_data TEXT; INSERT INTO sync_meta(key,value) VALUES ('bibtex_storage_schema','1');").unwrap();
            std::process::exit(24);
        }
        let path = std::env::temp_dir().join(format!(
            "lumen-bibtex-schema-interrupt-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        {
            let db = Database::new(&path).unwrap();
            db.insert_literature(&models::create_literature("legacy", "Original"))
                .unwrap();
            db.with_conn(|conn| {
                conn.execute("ALTER TABLE literatures DROP COLUMN bibtex_data", [])?;
                conn.execute(
                    "DELETE FROM sync_meta WHERE key='bibtex_storage_schema'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("sqlite::schema::tests::interrupted_bibtex_migration_can_restart")
            .env(CHILD, &path)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(24));
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            let has_column: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='bibtex_data')", [], |row| row.get(0)).unwrap();
            assert!(!has_column);
        }
        {
            let db = Database::new(&path).unwrap();
            let item = db.get_literature("legacy").unwrap().unwrap();
            assert_eq!(item.title, "Original");
            assert_eq!(item.bibtex_data.as_ref().unwrap().legacy_type, None);
            assert_eq!(item.bibtex_data.unwrap().entry_type, None);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn bibtex_column_is_added_to_legacy_database_and_reopen_is_idempotent() {
        let path = std::env::temp_dir().join(format!(
            "lumen-bibtex-migration-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let backup_path = path.with_extension("backup.sqlite");
        {
            let db = Database::new(&path).unwrap();
            let mut legacy = models::create_literature("legacy", "Old title");
            legacy.authors.push(models::create_author("Smith", "Jane"));
            legacy.folder_ids.push(models::ids::FOLDER_ALL.into());
            legacy.attachments.push(models::create_attachment(
                "legacy-att".into(),
                "legacy".into(),
                "/tmp/legacy-isolated.pdf".into(),
                "legacy.pdf".into(),
                42,
            ));
            db.insert_literature(&legacy).unwrap();
            db.with_conn(|conn| {
                conn.execute("ALTER TABLE literatures DROP COLUMN bibtex_data", [])?;
                conn.execute(
                    "DELETE FROM sync_meta WHERE key = 'bibtex_storage_schema'",
                    [],
                )?;
                let mut backup = rusqlite::Connection::open(&backup_path)?;
                rusqlite::backup::Backup::new(conn, &mut backup)?.run_to_completion(
                    16,
                    std::time::Duration::from_millis(1),
                    None,
                )?;
                Ok(())
            })
            .unwrap();
        }
        for _ in 0..2 {
            let db = Database::new(&path).unwrap();
            let item = db.get_literature("legacy").unwrap().unwrap();
            assert_eq!(item.title, "Old title");
            assert_eq!(item.bibtex_data.as_ref().unwrap().legacy_type, None);
            assert_eq!(item.authors.len(), 1);
            assert_eq!(item.authors[0].last_name, "Smith");
            assert!(
                item.folder_ids
                    .iter()
                    .any(|id| id == models::ids::FOLDER_ALL)
            );
            assert_eq!(item.attachments.len(), 1);
            assert_eq!(item.attachments[0].id, "legacy-att");
            assert_eq!(item.attachments[0].file_size, 42);
            let data = item.bibtex_data.unwrap();
            assert_eq!(data.entry_type, None);
            assert_eq!(data.legacy_type, None);
            assert_eq!(item.version, 2);
        }
        let backup = rusqlite::Connection::open(&backup_path).unwrap();
        let title: String = backup
            .query_row(
                "SELECT title FROM literatures WHERE id='legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(title, "Old title");
        let has_column: bool = backup.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='bibtex_data')", [], |row| row.get(0),
        ).unwrap();
        assert!(!has_column);
        drop(backup);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(backup_path).unwrap();
    }

    #[test]
    fn publication_type_migration_repairs_missing_and_unknown_publications_once() {
        let path = std::env::temp_dir().join(format!(
            "lumen-publication-type-migration-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let unknown_publication_id;
        {
            let db = Database::new(&path).unwrap();
            let first = models::create_literature("missing-a", "Missing A");
            let second = models::create_literature("missing-b", "Missing B");
            let mut third = models::create_literature("unknown", "Unknown type");
            third.publication = Some(models::create_publication(
                "Existing venue",
                models::PublicationType::Journal,
            ));
            db.insert_literature(&first).unwrap();
            db.insert_literature(&second).unwrap();
            db.insert_literature(&third).unwrap();
            unknown_publication_id = db
                .get_literature("unknown")
                .unwrap()
                .unwrap()
                .publication
                .unwrap()
                .id;
            db.with_conn(|conn| {
                conn.execute(
                    "UPDATE literatures SET publication_id = NULL WHERE id IN ('missing-a', 'missing-b')",
                    [],
                )?;
                conn.execute(
                    "UPDATE publications SET publication_type = 'conference_paper' WHERE id = ?1",
                    [&unknown_publication_id],
                )?;
                conn.execute(
                    "ALTER TABLE literatures ADD COLUMN type TEXT NOT NULL DEFAULT 'conference'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        }

        let publication_ids = {
            let db = Database::new(&path).unwrap();
            let first = db.get_literature("missing-a").unwrap().unwrap();
            let second = db.get_literature("missing-b").unwrap().unwrap();
            let third = db.get_literature("unknown").unwrap().unwrap();
            let first_publication = first.publication.unwrap();
            let second_publication = second.publication.unwrap();
            let third_publication = third.publication.unwrap();
            assert_ne!(first_publication.id, second_publication.id);
            assert!(first_publication.name.is_empty());
            assert!(second_publication.name.is_empty());
            assert_eq!(
                first_publication.publication_type,
                models::PublicationType::Other
            );
            assert_eq!(
                second_publication.publication_type,
                models::PublicationType::Other
            );
            assert_eq!(third_publication.id, unknown_publication_id);
            assert_eq!(third_publication.name, "Existing venue");
            assert_eq!(
                third_publication.publication_type,
                models::PublicationType::Other
            );
            let has_legacy_type: bool = db
                .with_conn(|conn| {
                    conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name = 'type')",
                        [],
                        |row| row.get(0),
                    )
                })
                .unwrap();
            assert!(!has_legacy_type);
            (
                first_publication.id,
                second_publication.id,
                first.version,
                second.version,
                third.version,
            )
        };

        {
            let db = Database::new(&path).unwrap();
            for (id, version) in [
                ("missing-a", publication_ids.2),
                ("missing-b", publication_ids.3),
                ("unknown", publication_ids.4),
            ] {
                let literature = db.get_literature(id).unwrap().unwrap();
                assert_eq!(literature.version, version);
            }
            assert_eq!(
                db.get_literature("missing-a")
                    .unwrap()
                    .unwrap()
                    .publication
                    .unwrap()
                    .id,
                publication_ids.0
            );
            assert_eq!(
                db.get_literature("missing-b")
                    .unwrap()
                    .unwrap()
                    .publication
                    .unwrap()
                    .id,
                publication_ids.1
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn unsupported_bibtex_schema_rolls_back_column_migration() {
        let path = std::env::temp_dir().join(format!(
            "lumen-bibtex-rollback-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        {
            let db = Database::new(&path).unwrap();
            db.with_conn(|conn| {
                conn.execute("ALTER TABLE literatures DROP COLUMN bibtex_data", [])?;
                conn.execute(
                    "UPDATE sync_meta SET value='2' WHERE key='bibtex_storage_schema'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        }
        assert!(Database::new(&path).is_err());
        let conn = rusqlite::Connection::open(&path).unwrap();
        let has_column: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='bibtex_data')", [], |row| row.get(0),
        ).unwrap();
        assert!(!has_column);
        let version: String = conn
            .query_row(
                "SELECT value FROM sync_meta WHERE key='bibtex_storage_schema'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, "2");
        drop(conn);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn legacy_sync_migration_marks_existing_rows_dirty_once() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("legacy", Some("#123456".into())).unwrap();
        let tombstone = db.create_tag("removed", None).unwrap();
        db.delete_tag(&tombstone.id).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(tag.id.clone()),
            1,
            0,
            11,
        )
        .unwrap();
        db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM sync_meta WHERE key = 'database_sync_state_migrated_v1'",
                [],
            )?;
            Ok(())
        })
        .unwrap();

        // This is the production path's "a legacy table lacked the column"
        // branch, exercised against a populated clean row and tombstone.
        db.migrate_legacy_sync_state(true).unwrap();
        let state = db
            .get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
            .unwrap();
        assert_eq!(state, Some((0, true)));
        let value = db
            .get_all_tags_with_counts()
            .unwrap()
            .into_iter()
            .find(|(value, _)| value.id == tag.id)
            .unwrap()
            .0;
        assert_eq!(value.name, "legacy");
        assert_eq!(value.color, "#123456");
        assert_eq!(
            db.get_download_state(
                SyncEntityType::Tag,
                &SyncEntityKey::Id(tombstone.id.clone())
            )
            .unwrap(),
            Some((0, true))
        );

        db.migrate_legacy_sync_state(false).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(tag.id.clone()),
            1,
            0,
            12,
        )
        .unwrap();
        db.migrate_legacy_sync_state(false).unwrap();
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id))
                .unwrap(),
            Some((12, false))
        );
    }
}
