//! Server-side compatibility checks for the literature format upgrade.

use anyhow::{Result, anyhow, bail};
use mysql_async::prelude::*;

const BODY: &str = "BEGIN IF COALESCE(@lumen_bibtex_sync, 0) <> 1 THEN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'unsupported client'; END IF; END";

/// Install the guard using an administrative connection after its database is backed up.
pub(super) async fn install(conn: &mut mysql_async::Conn) -> Result<()> {
    let name: String = conn
        .query_first("SELECT CONCAT('lumen-guard-', LEFT(SHA2(DATABASE(), 256), 48))")
        .await?
        .ok_or_else(|| anyhow!("database is not selected"))?;
    let acquired: Option<u8> = conn.exec_first("SELECT GET_LOCK(?, 30)", (&name,)).await?;
    if acquired != Some(1) {
        bail!("could not acquire protection installation lock");
    }
    let result = install_locked(conn).await;
    let release: Result<Option<u8>, _> = conn.exec_first("SELECT RELEASE_LOCK(?)", (&name,)).await;
    result?;
    if release? != Some(1) {
        bail!("could not release protection installation lock");
    }
    Ok(())
}

async fn install_locked(conn: &mut mysql_async::Conn) -> Result<()> {
    for entity in models::SyncEntityType::ALL {
        let table = entity.as_str();
        for (event, suffix) in [("INSERT", "i"), ("UPDATE", "u"), ("DELETE", "d")] {
            let name = format!("lumen_guard_{table}_{suffix}");
            let present: Option<u64> = conn.exec_first(
                "SELECT COUNT(*) FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA=DATABASE() AND TRIGGER_NAME=?",
                (&name,),
            ).await?;
            if present == Some(0) {
                conn.query_drop(format!(
                    "CREATE TRIGGER `{name}` BEFORE {event} ON `{table}` FOR EACH ROW {BODY}"
                ))
                .await?;
            }
        }
    }
    let present: Option<u64> = conn.query_first("SELECT COUNT(*) FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA=DATABASE() AND ROUTINE_NAME='lumen_guard_inventory' AND ROUTINE_TYPE='PROCEDURE'").await?;
    if present == Some(0) {
        conn.query_drop("CREATE PROCEDURE lumen_guard_inventory() SQL SECURITY DEFINER SELECT EVENT_OBJECT_TABLE, EVENT_MANIPULATION, ACTION_TIMING, ACTION_STATEMENT FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA=DATABASE()").await?;
    }
    let rows: Vec<(String, String, String, String)> =
        conn.query("CALL lumen_guard_inventory()").await?;
    check_rules(&rows)
}

/// Reject missing or changed rules before enabling writes on this connection.
pub(super) async fn verify(conn: &mut mysql_async::Conn) -> Result<()> {
    let rows: Vec<(String, String, String, String)> =
        conn.query("CALL lumen_guard_inventory()").await?;
    check_rules(&rows)?;
    conn.query_drop("SET @lumen_bibtex_sync = 1").await?;
    Ok(())
}

fn check_rules(rows: &[(String, String, String, String)]) -> Result<()> {
    let normalized = |s: &str| {
        s.split_whitespace()
            .collect::<String>()
            .to_ascii_lowercase()
    };
    for entity in models::SyncEntityType::ALL {
        for event in ["INSERT", "UPDATE", "DELETE"] {
            let matching = rows
                .iter()
                .filter(|(table, operation, timing, body)| {
                    table == entity.as_str()
                        && operation == event
                        && timing == "BEFORE"
                        && normalized(body) == normalized(BODY)
                })
                .count();
            if matching != 1 {
                bail!("database sync protection is incomplete");
            }
        }
    }
    Ok(())
}
