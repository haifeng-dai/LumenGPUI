mod schema;
mod snapshot;
mod sync;

pub use sync::{
    RelationAuthor, RelationFolder, RelationTag, RemoteAnnotationPayload, RemoteChange,
    SyncEntityPayload, VersionedWriteResult,
};

use anyhow::{Result, anyhow};
use log::{debug, info};
use models::DatabaseConfig;
pub use models::SyncEntityType;
use mysql_async::{Pool, prelude::*};
use std::sync::{Arc, Mutex, RwLock};

pub struct MySqlManager {
    pub(crate) config: RwLock<DatabaseConfig>,
    pub(crate) pool: Arc<Mutex<Option<Pool>>>,
    retired_pools: Arc<Mutex<Vec<Pool>>>,
}

impl MySqlManager {
    #[must_use]
    pub fn new(config: DatabaseConfig) -> Self {
        Self {
            config: RwLock::new(config),
            pool: Arc::new(Mutex::new(None)),
            retired_pools: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn update_config(&self, config: DatabaseConfig) -> bool {
        info!(
            "MySQL: 更新配置 (host: {}, port: {})",
            config.host, config.port
        );
        {
            let mut w = self.config.write().unwrap();
            *w = config;
        }
        let mut p = self.pool.lock().unwrap();
        let old = p.take();
        drop(p);
        if let Some(old) = old {
            info!("MySQL: 配置已更新，连接池待断开");
            self.retired_pools.lock().unwrap().push(old);
            true
        } else {
            false
        }
    }

    /// 异步关闭此前被配置更新或网络错误替换的连接池。
    pub async fn disconnect_retired_pools(&self) -> Result<()> {
        let pools = {
            let mut retired = self.retired_pools.lock().unwrap();
            std::mem::take(&mut *retired)
        };

        let mut first_error = None;
        for pool in pools {
            if let Err(error) = pool.disconnect().await
                && first_error.is_none()
            {
                first_error = Some(error);
            }
        }

        if let Some(error) = first_error {
            return Err(error.into());
        }
        Ok(())
    }

    pub fn get_config(&self) -> DatabaseConfig {
        self.config.read().unwrap().clone()
    }

    pub(crate) async fn get_pool(&self) -> Result<Pool> {
        let mut pool_lock = self.pool.lock().unwrap();
        if let Some(pool) = &*pool_lock {
            debug!("MySQL: 复用已有连接池");
            return Ok(pool.clone());
        }

        debug!("MySQL: 创建新连接池");
        let config = self.config.read().unwrap().clone();
        let pool_opts = mysql_async::PoolOpts::new()
            // 强制连接在固定寿命后重建，避免使用切换网络前残留的死连接，
            // 也能规避服务端 wait_timeout 踢掉空闲连接后复用导致的底层 I/O 错误。
            .with_abs_conn_ttl(Some(std::time::Duration::from_secs(300)));
        let opts = mysql_async::OptsBuilder::default()
            .ip_or_hostname(config.host)
            .tcp_port(config.port)
            .db_name(Some(&config.database))
            .user(Some(&config.username))
            .pass(Some(&config.password))
            .pool_opts(pool_opts)
            .ssl_opts(if config.use_ssl {
                Some(mysql_async::SslOpts::default())
            } else {
                None
            });
        let pool = Pool::new(opts);
        *pool_lock = Some(pool.clone());
        Ok(pool)
    }

    fn server_pool(&self) -> Pool {
        let config = self.get_config();
        Pool::new(
            mysql_async::OptsBuilder::default()
                .ip_or_hostname(config.host)
                .tcp_port(config.port)
                .user(Some(config.username))
                .pass(Some(config.password))
                .ssl_opts(if config.use_ssl {
                    Some(mysql_async::SslOpts::default())
                } else {
                    None
                }),
        )
    }

    /// Read-only test also works when the selected database does not exist yet.
    pub async fn test_connection(&self) -> Result<()> {
        let config = self.get_config();
        if config.host.is_empty() || config.database.is_empty() {
            return Err(anyhow!("主机名和数据库名不能为空"));
        }
        let pool = self.server_pool();
        let result = async {
            let mut conn = pool.get_conn().await?;
            let _: Option<i32> = conn.query_first("SELECT 1").await?;
            anyhow::Ok(())
        }
        .await;
        let _ = pool.disconnect().await;
        result
    }

    /// Only called after explicit initialization/overwrite confirmation.
    pub async fn ensure_database(&self) -> Result<()> {
        let name = self.get_config().database;
        if name.is_empty() || name.contains('\0') {
            return Err(anyhow!("数据库名无效"));
        }
        let pool = self.server_pool();
        let result = async {
            let mut conn = pool.get_conn().await?;
            let existing: Option<String> = conn
                .exec_first(
                    "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = ?",
                    (&name,),
                )
                .await?;
            if existing.is_none() {
                conn.query_drop(format!(
                    "CREATE DATABASE IF NOT EXISTS `{}` CHARACTER SET utf8mb4",
                    name.replace('`', "``")
                ))
                .await?;
            }
            anyhow::Ok(())
        }
        .await;
        let _ = pool.disconnect().await;
        result
    }

    pub async fn ensure_remote_tables(&self) -> Result<()> {
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        schema::ensure_remote_tables(&mut conn).await
    }

    pub async fn clear_all_data(&self) -> Result<()> {
        schema::clear_all_data(self).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(host: &str) -> DatabaseConfig {
        DatabaseConfig {
            use_remote: true,
            host: host.to_string(),
            port: 3306,
            database: "lumen".to_string(),
            username: "user".to_string(),
            password: "password".to_string(),
            use_ssl: false,
        }
    }

    #[test]
    fn config_update_retires_pool_inside_database() {
        let manager = MySqlManager::new(config("first.example"));
        let first_pool = Pool::new(mysql_async::OptsBuilder::default());
        *manager.pool.lock().unwrap() = Some(first_pool);

        assert!(manager.update_config(config("second.example")));
        assert_eq!(manager.get_config().host, "second.example");
        assert!(manager.pool.lock().unwrap().is_none());
        assert_eq!(manager.retired_pools.lock().unwrap().len(), 1);
    }
}
