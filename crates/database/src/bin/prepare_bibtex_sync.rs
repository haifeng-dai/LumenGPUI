//! Explicit administrator operation. See docs/bibtex-upgrade/05-sync.md.

use anyhow::{Context, Result, bail};
use database::mysql::MySqlManager;
use models::DatabaseConfig;
use std::path::Path;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(args.len() == 6 || args.len() == 7)
        || args[5] != "--old-clients-stopped"
        || (args.len() == 7 && args[6] != "--no-tls")
    {
        bail!(
            "usage: prepare_bibtex_sync HOST PORT DATABASE ADMIN_USER BACKUP_FILE --old-clients-stopped [--no-tls]; set LUMEN_MYSQL_ADMIN_PASSWORD"
        );
    }
    let backup = Path::new(&args[4]);
    if !backup.is_file() || backup.metadata()?.len() == 0 {
        bail!("a nonempty database backup file is required");
    }
    let config = DatabaseConfig {
        use_remote: true,
        host: args[0].clone(),
        port: args[1].parse().context("invalid MySQL port")?,
        database: args[2].clone(),
        username: args[3].clone(),
        password: std::env::var("LUMEN_MYSQL_ADMIN_PASSWORD")
            .context("missing administrator password")?,
        use_ssl: args.len() == 6,
    };
    let mysql = MySqlManager::new(config);
    mysql.prepare_bibtex_protection().await?;
    println!(
        "Protection installed; configure and verify the restricted synchronization account before resuming clients."
    );
    Ok(())
}
