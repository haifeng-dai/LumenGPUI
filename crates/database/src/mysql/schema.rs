use super::MySqlManager;
use anyhow::{Result, anyhow};
use log::info;
use mysql_async::prelude::*;

pub(super) async fn verify_bibtex_schema(conn: &mut mysql_async::Conn) -> Result<()> {
    let column: Option<(String, Option<String>, String)> = conn.exec_first(
        "SELECT DATA_TYPE, CHARACTER_SET_NAME, IS_NULLABLE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='literatures' AND COLUMN_NAME='bibtex_data'", (),
    ).await?;
    if column != Some(("mediumtext".into(), Some("utf8mb4".into()), "YES".into())) {
        return Err(anyhow!("remote database requires BibTeX schema upgrade"));
    }
    Ok(())
}

async fn acquire_schema_lock(conn: &mut mysql_async::Conn) -> Result<String> {
    let lock_name: String = conn
        .query_first("SELECT CONCAT('lumen-schema-', LEFT(SHA2(DATABASE(), 256), 48))")
        .await?
        .ok_or_else(|| anyhow!("database is not selected"))?;
    let acquired: Option<u8> = conn
        .exec_first("SELECT GET_LOCK(?, 30)", (&lock_name,))
        .await?;
    if acquired != Some(1) {
        return Err(anyhow!("could not acquire remote schema migration lock"));
    }
    Ok(lock_name)
}

async fn release_schema_lock(conn: &mut mysql_async::Conn, lock_name: &str) -> Result<()> {
    let released: Option<u8> = conn
        .exec_first("SELECT RELEASE_LOCK(?)", (lock_name,))
        .await?;
    if released != Some(1) {
        return Err(anyhow!("could not release remote schema migration lock"));
    }
    Ok(())
}

async fn drop_legacy_literature_type(conn: &mut mysql_async::Conn) -> Result<()> {
    let exists: bool = conn
        .exec_first(
            "SELECT EXISTS(SELECT 1 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='literatures' AND COLUMN_NAME='type')",
            (),
        )
        .await?
        .unwrap_or(false);
    if exists {
        conn.query_drop("ALTER TABLE literatures DROP COLUMN `type`")
            .await?;
    }
    conn.query_drop("UPDATE publications SET publication_type='other', version=version+1, updated_at=UNIX_TIMESTAMP() WHERE LOWER(publication_type) NOT IN ('journal','conference','book','book_chapter','book_part','proceedings','booklet','manual','masters_thesis','phd_thesis','technical_report','unpublished','preprint','webpage','other')").await?;
    Ok(())
}

pub async fn migrate_legacy_literature_type(conn: &mut mysql_async::Conn) -> Result<()> {
    let lock_name = acquire_schema_lock(conn).await?;
    let result = drop_legacy_literature_type(conn).await;
    let release = release_schema_lock(conn, &lock_name).await;
    result?;
    release?;
    Ok(())
}

pub async fn ensure_remote_tables(conn: &mut mysql_async::Conn) -> Result<()> {
    let lock_name = acquire_schema_lock(conn).await?;
    let result = ensure_remote_tables_locked(conn).await;
    let release = release_schema_lock(conn, &lock_name).await;
    result?;
    release?;
    Ok(())
}

async fn ensure_remote_tables_locked(conn: &mut mysql_async::Conn) -> Result<()> {
    let create_tables = [
        "CREATE TABLE IF NOT EXISTS literatures (id VARCHAR(64) PRIMARY KEY, title TEXT NOT NULL, year INT, month INT, day INT, publication_id VARCHAR(64), volume TEXT, issue TEXT, pages TEXT, abstract_text MEDIUMTEXT, doi TEXT, arxiv_id TEXT, url TEXT, rating INT DEFAULT 0, reading_status TEXT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0, bibtex_data MEDIUMTEXT CHARACTER SET utf8mb4 NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS publications (id VARCHAR(64) PRIMARY KEY, name TEXT NOT NULL, publication_type TEXT NOT NULL, abbreviation TEXT, publisher TEXT, ccf_rank TEXT, jcr_rank TEXT, cas_rank TEXT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS authors (id VARCHAR(64) PRIMARY KEY, first_name TEXT NOT NULL, last_name TEXT NOT NULL, middle_name TEXT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS literature_authors (literature_id VARCHAR(64) NOT NULL, author_id VARCHAR(64) NOT NULL, sort_order INT DEFAULT 0, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, updated_at BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (literature_id, author_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS folders (id VARCHAR(64) PRIMARY KEY, name TEXT NOT NULL, folder_type TEXT NOT NULL, parent_id VARCHAR(64), is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS literature_folders (literature_id VARCHAR(64) NOT NULL, folder_id VARCHAR(64) NOT NULL, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, updated_at BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (literature_id, folder_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS tags (id VARCHAR(64) PRIMARY KEY, name TEXT NOT NULL, color TEXT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS literature_tags (literature_id VARCHAR(64) NOT NULL, tag_id VARCHAR(64) NOT NULL, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, updated_at BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (literature_id, tag_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS attachments (id VARCHAR(64) PRIMARY KEY, literature_id VARCHAR(64) NOT NULL, file_path TEXT NOT NULL, file_name TEXT NOT NULL, file_size BIGINT UNSIGNED NOT NULL, mime_type TEXT, etag TEXT, hash TEXT, is_main BOOLEAN DEFAULT 0, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS feeds (id VARCHAR(64) PRIMARY KEY, name TEXT NOT NULL, title TEXT, feed_type TEXT NOT NULL, url TEXT, last_updated_at TEXT, update_interval INT DEFAULT 24, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL DEFAULT 0, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS feed_items (id VARCHAR(64) PRIMARY KEY, title TEXT NOT NULL, feed_id VARCHAR(64) NOT NULL, is_read BOOLEAN DEFAULT 0, is_added_to_library BOOLEAN DEFAULT 0, added_at TEXT NOT NULL, authors TEXT, year INT, type TEXT, journal TEXT, publisher TEXT, abstract_text MEDIUMTEXT, doi TEXT, url TEXT, volume TEXT, issue TEXT, pages TEXT, published_at TEXT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, updated_at BIGINT NOT NULL DEFAULT 0) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS literature_citations (source_id VARCHAR(64) NOT NULL, target_id VARCHAR(64) NOT NULL, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, updated_at BIGINT NOT NULL DEFAULT 0, PRIMARY KEY (source_id, target_id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS annotations (id VARCHAR(64) PRIMARY KEY, document_id TEXT NOT NULL, page INT NOT NULL, kind TEXT NOT NULL, color TEXT NOT NULL, `range` TEXT, note TEXT, rect_x FLOAT, rect_y FLOAT, rect_w FLOAT, rect_h FLOAT, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1, created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
        "CREATE TABLE IF NOT EXISTS literature_notes (id VARCHAR(64) PRIMARY KEY, literature_id VARCHAR(64) NOT NULL, title TEXT NOT NULL, content TEXT NOT NULL, sort_order INT NOT NULL DEFAULT 0, created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL DEFAULT 0, is_deleted BOOLEAN DEFAULT 0, version INT DEFAULT 1) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;",
    ];
    for sql in create_tables {
        conn.query_drop(sql).await?;
    }

    let column: Option<(String, Option<String>, String)> = conn.exec_first(
        "SELECT DATA_TYPE, CHARACTER_SET_NAME, IS_NULLABLE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME='literatures' AND COLUMN_NAME='bibtex_data'",
        (),
    ).await?;
    if column.is_none() {
        conn.query_drop(
            "ALTER TABLE literatures ADD COLUMN bibtex_data MEDIUMTEXT CHARACTER SET utf8mb4 NULL",
        )
        .await?;
    } else if column != Some(("mediumtext".into(), Some("utf8mb4".into()), "YES".into())) {
        return Err(anyhow!(
            "incompatible remote literatures.bibtex_data column"
        ));
    }
    let indexes = [
        "CREATE INDEX idx_annotations_doc_page ON annotations(document_id(64), page)",
        "CREATE INDEX idx_tags_name ON tags(name(64))",
        "CREATE INDEX idx_literatures_updated ON literatures(updated_at)",
        "CREATE INDEX idx_authors_updated ON authors(updated_at)",
        "CREATE INDEX idx_folders_updated ON folders(updated_at)",
        "CREATE INDEX idx_publications_updated ON publications(updated_at)",
        "CREATE INDEX idx_attachments_updated ON attachments(updated_at)",
        "CREATE INDEX idx_feeds_updated ON feeds(updated_at)",
        "CREATE INDEX idx_feed_items_updated ON feed_items(updated_at)",
        "CREATE INDEX idx_lit_authors_updated ON literature_authors(updated_at)",
        "CREATE INDEX idx_lit_folders_updated ON literature_folders(updated_at)",
        "CREATE INDEX idx_lit_tags_updated ON literature_tags(updated_at)",
        "CREATE INDEX idx_lit_citations_updated ON literature_citations(updated_at)",
        "CREATE INDEX idx_annotations_updated ON annotations(updated_at)",
        "CREATE INDEX idx_lit_notes_updated ON literature_notes(updated_at)",
    ];
    for sql in indexes {
        if let Err(e) = conn.query_drop(sql).await {
            info!("MySQL: 索引创建跳过 (可能已存在): {e}");
        }
    }

    Ok(())
}

/// 用户确认后的开发维护清空，仅替换 Lumen 的业务表，历史日志表保持不动。
pub async fn clear_all_data(manager: &MySqlManager) -> Result<()> {
    let (use_remote, host, db_name) = {
        let c = manager.config.read().unwrap();
        (c.use_remote, c.host.clone(), c.database.clone())
    };
    if !use_remote {
        return Err(anyhow!("远程数据库未启用，未执行清空"));
    }
    info!("MySQL: 清空远程 Lumen 数据: {host} (库名: {db_name})");
    manager.ensure_remote_tables().await?;
    manager.replace_sync_snapshot(&[]).await?;

    Ok(())
}
