//! 应用基础设施组合根（`AppContext`）
//!
//! 集中持有跨领域服务共享的底层基础设施句柄（数据库、本地状态、文件管理器、
//! 应用配置与跨线程刷新通道），供 `MainApp` 及后续各领域服务通过 `Arc<AppContext>` 注入使用。
//!
//! 架构红线：本模块零 UI 框架依赖。

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use database::Database;
use database::state::LocalStateManager;
use file::LocalFileManager;
use log::error;
use models::config::AppConfig;
use models::local_state::AppUiState;
use tokio::sync::broadcast;

use crate::notify::RefreshMsg;

/// 启动引导产物：把本地状态库初始化、配置加载与初始 UI 状态读取封装在服务层，
/// 避免主 crate 启动路径直接构造 `database::state::LocalStateManager`。
pub struct BootstrapContext {
    pub local_state_manager: Arc<LocalStateManager>,
    pub config: AppConfig,
    pub initial_state: AppUiState,
}

/// 跨领域服务共享的基础设施组合根。
pub struct AppContext {
    db: Arc<Database>,
    local_state: Arc<RwLock<AppUiState>>,
    local_state_manager: Arc<LocalStateManager>,
    file_manager: LocalFileManager,
    config: Arc<Mutex<AppConfig>>,
    refresh_tx: Arc<Mutex<Option<broadcast::Sender<RefreshMsg>>>>,
}

impl AppContext {
    /// 使用已初始化的基础设施组件构造 `AppContext`。
    #[must_use]
    pub fn new(
        db: Arc<Database>,
        local_state: Arc<RwLock<AppUiState>>,
        local_state_manager: Arc<LocalStateManager>,
        file_manager: LocalFileManager,
        config: AppConfig,
        refresh_tx: Arc<Mutex<Option<broadcast::Sender<RefreshMsg>>>>,
    ) -> Self {
        Self {
            db,
            local_state,
            local_state_manager,
            file_manager,
            config: Arc::new(Mutex::new(config)),
            refresh_tx,
        }
    }

    /// 按指定根目录执行启动引导：初始化 `state.db`、加载配置、应用代理、创建目录并加载初始 UI 状态。
    #[must_use]
    pub fn bootstrap_from_dir(root_dir: PathBuf) -> BootstrapContext {
        let local_state_manager = Arc::new(LocalStateManager::new(root_dir));
        if let Err(e) = local_state_manager.init() {
            eprintln!("[FATAL] 本地状态数据库初始化失败: {e:?}");
            error!("无法初始化本地状态数据库: {e}");
        }

        let config = crate::config::load_config(&local_state_manager);
        crate::config::apply_proxy_config(&config.proxy);

        if let Err(e) = crate::config::ensure_dirs(&config) {
            eprintln!("无法创建应用目录: {e}");
        }

        let initial_state = local_state_manager.load_all().unwrap_or_else(|e| {
            error!("加载本地状态失败: {e}, 将使用默认状态");
            AppUiState::default()
        });

        BootstrapContext {
            local_state_manager,
            config,
            initial_state,
        }
    }

    /// 使用默认应用根目录执行启动引导。
    #[must_use]
    pub fn bootstrap() -> BootstrapContext {
        Self::bootstrap_from_dir(crate::config::get_app_root_dir())
    }

    /// 只读访问底层 SQLite 数据库句柄。
    #[must_use]
    pub fn db(&self) -> &Arc<Database> {
        &self.db
    }

    /// 访问内存中的本地 UI 状态。
    #[must_use]
    pub fn local_state(&self) -> &Arc<RwLock<AppUiState>> {
        &self.local_state
    }

    /// 访问持久化本地状态管理器（`state.db`）。
    #[must_use]
    pub fn local_state_manager(&self) -> &Arc<LocalStateManager> {
        &self.local_state_manager
    }

    /// 访问本地附件文件管理器。
    #[must_use]
    pub fn file_manager(&self) -> &LocalFileManager {
        &self.file_manager
    }

    /// 访问共享配置锁（供受控读写与兼容层透传）。
    #[must_use]
    pub fn config(&self) -> &Arc<Mutex<AppConfig>> {
        &self.config
    }

    /// 获取当前应用配置的快照副本。
    #[must_use]
    pub fn config_snapshot(&self) -> AppConfig {
        self.config.lock().unwrap().clone()
    }

    /// 更新内存中的应用配置。
    pub fn set_config(&self, config: AppConfig) {
        *self.config.lock().unwrap() = config;
    }

    /// 访问跨线程刷新通道槽位。
    #[must_use]
    pub fn refresh_tx(&self) -> &Arc<Mutex<Option<broadcast::Sender<RefreshMsg>>>> {
        &self.refresh_tx
    }

    /// 注入 UI 侧的刷新广播发送端。
    pub fn set_refresh_tx(&self, tx: broadcast::Sender<RefreshMsg>) {
        *self.refresh_tx.lock().unwrap() = Some(tx);
    }

    /// 广播数据变更通知（仅发送 `RefreshMsg::DataChanged`，不主动触发同步请求）。
    pub fn notify_data_changed(&self) {
        if let Ok(guard) = self.refresh_tx.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(RefreshMsg::DataChanged);
        }
    }

    /// 广播 UI 变更通知（`RefreshMsg::UiChanged`）。
    pub fn notify_ui_changed(&self) {
        if let Ok(guard) = self.refresh_tx.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.send(RefreshMsg::UiChanged);
        }
    }

    /// 构造一个后台刷新通知闭包，供服务层异步任务回调使用。
    ///
    /// 仅发送 `RefreshMsg::DataChanged`；同步请求由调用方在需要时显式触发。
    /// 闭包捕获共享的 `refresh_tx` 槽位，即使在 UI 注入真实 `Sender` 之前构造也可生效。
    #[must_use]
    pub fn data_changed_notify(&self) -> Arc<dyn Fn() + Send + Sync> {
        let refresh_tx = self.refresh_tx.clone();
        Arc::new(move || {
            if let Ok(guard) = refresh_tx.lock()
                && let Some(tx) = guard.as_ref()
            {
                let _ = tx.send(RefreshMsg::DataChanged);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_context_exposes_shared_infrastructure_and_notifications() {
        let root = std::env::temp_dir().join(format!("lumen-ctx-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();

        let db = Arc::new(Database::new(":memory:").unwrap());
        let local_state_manager = Arc::new(LocalStateManager::new(root.clone()));
        local_state_manager.init().unwrap();
        let file_manager = LocalFileManager::new(root.join("attachments")).unwrap();
        let mut config = crate::config::default_app_config();
        config.base_dir = root.clone();
        config.attachment_path = root.join("attachments");
        let refresh_tx = Arc::new(Mutex::new(None));

        let ctx = AppContext::new(
            db.clone(),
            Arc::new(RwLock::new(AppUiState::default())),
            local_state_manager.clone(),
            file_manager,
            config.clone(),
            refresh_tx,
        );

        assert!(Arc::ptr_eq(ctx.db(), &db));
        assert!(Arc::ptr_eq(ctx.local_state_manager(), &local_state_manager));
        assert_eq!(ctx.config_snapshot().base_dir, config.base_dir);

        let mut updated = config;
        updated.filename_template = "Custom-{title}".to_string();
        ctx.set_config(updated);
        assert_eq!(ctx.config_snapshot().filename_template, "Custom-{title}");

        let notify_cb = ctx.data_changed_notify();
        let (tx, mut rx) = broadcast::channel(8);
        ctx.set_refresh_tx(tx);

        ctx.notify_data_changed();
        assert!(matches!(rx.try_recv(), Ok(RefreshMsg::DataChanged)));

        ctx.notify_ui_changed();
        assert!(matches!(rx.try_recv(), Ok(RefreshMsg::UiChanged)));

        notify_cb();
        assert!(matches!(rx.try_recv(), Ok(RefreshMsg::DataChanged)));

        drop(ctx);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn bootstrap_from_dir_initializes_state_db_and_config() {
        let root =
            std::env::temp_dir().join(format!("lumen-bootstrap-test-{}", uuid::Uuid::new_v4()));
        let boot = AppContext::bootstrap_from_dir(root.clone());

        assert!(root.join("state.db").exists());
        assert!(!boot.config.filename_template.is_empty());
        assert!(boot.initial_state.selected_sidebar_item.is_none());

        drop(boot);
        std::fs::remove_dir_all(&root).ok();
    }
}
