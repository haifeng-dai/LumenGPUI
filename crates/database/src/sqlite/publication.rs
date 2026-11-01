use super::Database;
use log::debug;
use models::{Publication, PublicationType};
use rusqlite::Result;

impl Database {
    pub fn get_dirty_publications(&self) -> Result<Vec<Publication>> {
        debug!("数据库: 正在获取待同步出版源记录");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT id, name, publication_type, abbreviation, publisher, ccf_rank, jcr_rank, cas_rank, is_dirty, is_deleted, version, created_at, updated_at FROM publications WHERE is_dirty = 1")?;
            let iter = stmt.query_map([], |row| {
                 let pt_str: String = row.get(2)?;
                 let pt = pt_str.parse::<PublicationType>().map_err(|()| rusqlite::Error::FromSqlConversionFailure(
                     2, rusqlite::types::Type::Text,
                     Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("unknown publication type: {pt_str}"))),
                 ))?;
                 Ok(Publication {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    publication_type: pt,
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
            })?;
            let mut pubs = Vec::new();
            for p in iter { pubs.push(p?); }
            Ok(pubs)
        })
    }
}
