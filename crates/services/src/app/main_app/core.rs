use crate::analysis::CCFService;
use crate::database_sync::{DatabaseSetupDirection, DatabaseSyncTarget};
use crate::feed::FeedService;
use crate::feed::FetcherService;
use crate::library::{AttachmentService, FolderService, LiteratureService, TagService};
use crate::sync::FileSyncSummaryView;
use crate::sync::SyncRunOutcome;
use crate::sync::SyncService;
use crate::sync::SyncStateInner;
use anyhow::{Result, anyhow};
use i18n::Language;
use log::{debug, info};
use models::config::AppConfig;
use models::file_sync::WebDavSetupDirection;
use models::sync::DatabaseSyncSummary;
use parser::export::ExportManager;
use std::sync::{Arc, Mutex};
use translate::TranslationService;

use super::MainApp;

impl MainApp {
    #[must_use]
    pub fn new(
        config: AppConfig,
        local_state_manager: Arc<database::state::LocalStateManager>,
        initial_state: models::local_state::AppUiState,
    ) -> (Self, tokio::sync::mpsc::Receiver<()>) {
        info!("开始创建 MainApp 实例...");
        let (backend_name, backend_config_json) =
            if config.webdav.enabled && !initial_state.webdav_password.is_empty() {
                let cfg = serde_json::to_string(&file::WebDavConfig {
                    enabled: true,
                    endpoint: config.webdav.endpoint.clone(),
                    username: config.webdav.username.clone(),
                    password: initial_state.webdav_password.clone(),
                    remote_path: config.webdav.remote_path.clone(),
                })
                .unwrap_or_default();
                ("webdav", cfg)
            } else if config.google_drive.enabled
                && !initial_state.google_drive_refresh_token.is_empty()
            {
                let cfg = serde_json::to_string(&file::GoogleDriveConfig {
                    enabled: true,
                    client_id: config.google_drive.client_id.clone(),
                    client_secret: config.google_drive.client_secret.clone(),
                    refresh_token: initial_state.google_drive_refresh_token.clone(),
                })
                .unwrap_or_default();
                ("google_drive", cfg)
            } else {
                ("noop", String::new())
            };
        let on_demand = config.webdav.on_demand;
        info!("MainApp 同步配置: backend={backend_name}, on_demand={on_demand}");

        // 跨线程通知通道：先建 Arc，供注入闭包捕获；UI 后续把真实 Sender 写入此 Arc。
        let refresh_tx: Arc<
            Mutex<Option<tokio::sync::broadcast::Sender<crate::notify::RefreshMsg>>>,
        > = Arc::new(Mutex::new(None));

        let notify_ui: Arc<dyn Fn() + Send + Sync> = {
            let tx = refresh_tx.clone();
            Arc::new(move || {
                if let Some(tx) = tx.lock().unwrap().as_ref() {
                    let _ = tx.send(crate::notify::RefreshMsg::UiChanged);
                }
            })
        };
        let notify_data: Arc<dyn Fn() + Send + Sync> = {
            let tx = refresh_tx.clone();
            Arc::new(move || {
                if let Some(tx) = tx.lock().unwrap().as_ref() {
                    let _ = tx.send(crate::notify::RefreshMsg::DataChanged);
                }
            })
        };
        let sync_state: Arc<Mutex<SyncStateInner>> = Arc::new(Mutex::new(SyncStateInner::new()));

        let (sync_service, sync_rx) = SyncService::new(
            &config,
            backend_name,
            &backend_config_json,
            on_demand,
            sync_state.clone(),
            notify_ui,
            notify_data,
        )
        .expect("Failed to initialize sync_service");
        let sync_service = Arc::new(sync_service);
        let db = sync_service.db.clone();
        let file_manager = sync_service.file_manager.clone();
        // STATE-002: 启动时从持久化冲突恢复同步状态提醒
        if let Err(e) = sync_service.restore_status_from_persistent_conflicts() {
            debug!("MainApp: 恢复持久化冲突状态失败: {e}");
        }
        if let Err(e) = sync_service.restore_file_status_from_persistent_conflicts() {
            debug!("MainApp: 恢复文件冲突状态失败: {e}");
        }
        (
            Self {
                sync_state,
                dangerous_op_confirm: Mutex::new(None),
                refresh_tx,
                literature_service: Arc::new(LiteratureService::new()),
                attachment_service: Arc::new(AttachmentService::new()),
                folder_service: Arc::new(FolderService::new()),
                tag_service: Arc::new(TagService::new()),
                feed_service: Arc::new(FeedService::new()),
                db,
                file_manager,
                sync_service,
                fetcher_service: Arc::new(FetcherService::new()),
                export_manager: Arc::new(ExportManager::new()),
                ccf_service: Arc::new(CCFService::new()),
                local_state: Arc::new(std::sync::RwLock::new(initial_state.clone())),
                local_state_manager,
                translation_service: Arc::new(Mutex::new(TranslationService::new(
                    &config.translation.engine,
                    &initial_state.translation_keys,
                ))),
                config: Mutex::new(config),
                language_preview: Mutex::new(None),
            },
            sync_rx,
        )
    }

    /// OPS-001: 危险维护操作二次确认。
    /// - 同步运行中：返回 Err
    /// - 首次调用：记录 op，返回 Ok(false)（UI 提示再次点击）
    /// - 30s 内对同一 op 再次调用：清除确认，返回 Ok(true)（允许执行）
    pub fn begin_dangerous_op(&self, op: &str) -> Result<bool> {
        if self.sync_service.is_sync_running() {
            return Err(anyhow::anyhow!(
                "同步正在进行中，请等待完成后再执行维护操作"
            ));
        }
        let mut slot = self.dangerous_op_confirm.lock().unwrap();
        if let Some((prev, at)) = slot.as_ref() {
            if prev == op && at.elapsed() < std::time::Duration::from_secs(30) {
                *slot = None;
                return Ok(true);
            }
        }
        *slot = Some((op.to_string(), std::time::Instant::now()));
        Ok(false)
    }

    pub fn update_config(&self, new_config: AppConfig) -> Result<()> {
        debug!("MainApp: 正在更新配置...");
        self.reject_live_sync_config_change(&new_config)?;
        if self.database_setup_for_settings(&new_config)?.is_some() {
            return Err(anyhow!("请先在设置中确认数据库同步方向"));
        }
        if self.webdav_setup_for_settings(&new_config)? {
            return Err(anyhow!("请先在设置中确认 WebDAV 切换方向"));
        }
        crate::config::save_config(&self.local_state_manager, &new_config)?;
        let local_state = self.local_state.read().unwrap().clone();
        self.apply_committed_config(new_config, local_state, false, None, None)
            .map(|_| ())
    }

    /// 密码、按需下载及普通同步开关变更不属于文件目标切换。
    pub fn webdav_setup_for_settings(&self, new_config: &AppConfig) -> Result<bool> {
        if !new_config.webdav.enabled {
            return Ok(false);
        }
        let current = self.config.lock().unwrap();
        let target_changed = !current.webdav.enabled
            || current.webdav.endpoint != new_config.webdav.endpoint
            || current.webdav.username != new_config.webdav.username
            || current.webdav.remote_path != new_config.webdav.remote_path;
        let needs_setup = self.db.webdav_setup_pending()?
            || matches!(
                self.sync_state.lock().unwrap().file_sync_status,
                crate::sync::FileSyncStatus::InitializationRequired
                    | crate::sync::FileSyncStatus::UnidentifiedRemote
            );
        // 旧配置缺少文件库时也走同一确认入口；单纯关闭同步不执行文件切换。
        let disabling = current.sync_enabled && !new_config.sync_enabled;
        Ok(target_changed || (needs_setup && !disabling))
    }

    /// 在提交目标变更或启用未确认的数据库前，要求用户选择覆盖方向。
    pub fn database_setup_for_settings(
        &self,
        new_config: &AppConfig,
    ) -> Result<Option<DatabaseSyncTarget>> {
        if !new_config.database.use_remote {
            return Ok(None);
        }
        let current = self.config.lock().unwrap().clone();
        let target = DatabaseSyncTarget::for_config(&new_config.database);
        let target_changed =
            target.fingerprint != DatabaseSyncTarget::for_config(&current.database).fingerprint;
        let activating = (!current.sync_enabled && new_config.sync_enabled)
            || (!current.database.use_remote && new_config.database.use_remote);
        let state = self.db.get_local_sync_state()?;
        if target_changed
            || state.setup_pending
            || (activating && state.target.as_deref() != Some(target.fingerprint.as_str()))
        {
            Ok(Some(target))
        } else {
            Ok(None)
        }
    }

    /// 先验证方向确认，再保存配置；确认与目标一起进入协调队列。
    pub fn commit_settings_config(
        &self,
        new_config: AppConfig,
        new_local_state: models::local_state::AppUiState,
        database_setup: Option<(DatabaseSyncTarget, DatabaseSetupDirection)>,
        webdav_setup: Option<WebDavSetupDirection>,
    ) -> Result<Option<tokio::sync::oneshot::Receiver<Result<(), String>>>> {
        self.reject_live_sync_config_change(&new_config)?;
        match (
            self.database_setup_for_settings(&new_config)?,
            database_setup.as_ref(),
        ) {
            (Some(expected), Some((target, _))) if &expected == target => {}
            (Some(_), _) => return Err(anyhow!("数据库目标未确认或已经变化，请重新选择同步方向")),
            (None, Some(_)) => return Err(anyhow!("数据库设置已变化，请重新保存")),
            (None, None) => {}
        }
        if self.webdav_setup_for_settings(&new_config)? != webdav_setup.is_some() {
            return Err(anyhow!(
                "WebDAV 目标未确认或设置已变化，请重新保存并选择方向"
            ));
        }
        if webdav_setup.is_some() && new_local_state.webdav_password.is_empty() {
            return Err(anyhow!("请先填写并验证 WebDAV 密码"));
        }
        let old_local_state = self.local_state.read().unwrap().clone();
        let was_pending = self.db.webdav_setup_pending()?;
        self.local_state_manager.save_all(&new_local_state)?;
        if webdav_setup.is_some() {
            // 在新配置落盘前留下中断标记；重启或失败后必须重新确认，不能自动覆盖。
            if let Err(error) = self.db.set_webdav_setup_pending(true) {
                let _ = self.local_state_manager.save_all(&old_local_state);
                return Err(error.into());
            }
        }
        if let Err(error) = crate::config::save_config(&self.local_state_manager, &new_config) {
            let _ = self.local_state_manager.save_all(&old_local_state);
            if webdav_setup.is_some() {
                let _ = self.db.set_webdav_setup_pending(was_pending);
            }
            return Err(error);
        }
        let secrets_changed = old_local_state.webdav_password != new_local_state.webdav_password
            || old_local_state.google_drive_refresh_token
                != new_local_state.google_drive_refresh_token;
        *self.local_state.write().unwrap() = new_local_state.clone();
        self.apply_committed_config(
            new_config,
            new_local_state,
            secrets_changed,
            database_setup,
            webdav_setup,
        )
    }

    fn apply_committed_config(
        &self,
        new_config: AppConfig,
        local_state: models::local_state::AppUiState,
        secrets_changed: bool,
        database_setup: Option<(DatabaseSyncTarget, DatabaseSetupDirection)>,
        webdav_setup: Option<WebDavSetupDirection>,
    ) -> Result<Option<tokio::sync::oneshot::Receiver<Result<(), String>>>> {
        let old_config = self.config.lock().unwrap().clone();
        let (backend_name, backend_config_json) =
            if new_config.webdav.enabled && !local_state.webdav_password.is_empty() {
                let cfg = serde_json::to_string(&file::WebDavConfig {
                    enabled: true,
                    endpoint: new_config.webdav.endpoint.clone(),
                    username: new_config.webdav.username.clone(),
                    password: local_state.webdav_password.clone(),
                    remote_path: new_config.webdav.remote_path.clone(),
                })
                .unwrap_or_default();
                ("webdav", cfg)
            } else if new_config.google_drive.enabled
                && !local_state.google_drive_refresh_token.is_empty()
            {
                let cfg = serde_json::to_string(&file::GoogleDriveConfig {
                    enabled: true,
                    client_id: new_config.google_drive.client_id.clone(),
                    client_secret: new_config.google_drive.client_secret.clone(),
                    refresh_token: local_state.google_drive_refresh_token.clone(),
                })
                .unwrap_or_default();
                ("google_drive", cfg)
            } else {
                ("noop", String::new())
            };
        let on_demand = new_config.webdav.on_demand;
        let sync_config_changed = secrets_changed
            || old_config.sync_enabled != new_config.sync_enabled
            || old_config.database != new_config.database
            || old_config.webdav != new_config.webdav
            || old_config.google_drive != new_config.google_drive;
        let completion =
            if sync_config_changed || database_setup.is_some() || webdav_setup.is_some() {
                self.sync_service.queue_config_update(
                    &new_config,
                    backend_name,
                    &backend_config_json,
                    on_demand,
                    database_setup,
                    webdav_setup,
                )
            } else {
                None
            };
        let keys = self.local_state.read().unwrap().translation_keys.clone();
        self.translation_service
            .lock()
            .unwrap()
            .switch_engine(&new_config.translation.engine, &keys);
        *self.config.lock().unwrap() = new_config;
        self.notify_ui_changed();
        Ok(completion)
    }

    fn reject_live_sync_config_change(&self, new_config: &AppConfig) -> Result<()> {
        let current = self.config.lock().unwrap();
        if !current.sync_enabled {
            return Ok(());
        }
        let connection_changed = current.database != new_config.database
            || current.webdav != new_config.webdav
            || current.google_drive != new_config.google_drive;
        if connection_changed {
            return Err(anyhow!(
                "同步已开启；请先关闭同步后再修改数据库或文件同步配置"
            ));
        }
        Ok(())
    }

    /// 设置窗口中的可撤销局部预览；不持久化，也不触碰同步配置。
    pub fn preview_translation_engine(&self, engine: &str) {
        let keys = self.local_state.read().unwrap().translation_keys.clone();
        self.translation_service
            .lock()
            .unwrap()
            .switch_engine(engine, &keys);
    }

    /// 设置窗口的可撤销语言预览；不持久化，也不改变正式 AppConfig。
    pub fn preview_language(&self, language: &str) {
        *self.language_preview.lock().unwrap() = Some(language.to_string());
        self.notify_ui_changed();
    }

    /// 结束语言预览，恢复从正式 AppConfig 读取语言。
    pub fn clear_language_preview(&self) {
        *self.language_preview.lock().unwrap() = None;
        self.notify_ui_changed();
    }

    pub fn current_language(&self) -> Language {
        if let Some(language) = self.language_preview.lock().unwrap().as_deref() {
            return language.parse().unwrap_or_default();
        }
        self.config
            .lock()
            .unwrap()
            .ui
            .language
            .parse()
            .unwrap_or_default()
    }

    pub fn notify_data_changed(&self) {
        self.sync_service.request_sync();
        if let Some(ref tx) = *self.refresh_tx.lock().unwrap() {
            let _ = tx.send(crate::notify::RefreshMsg::DataChanged);
        }
    }

    /// 构造一个后台刷新通知闭包，供服务层异步任务回调使用。
    ///
    /// 仅发送 `RefreshMsg::DataChanged`（等价于 `notify_data_changed` 的刷新半部分）；
    /// 同步请求由调用方在需要时显式触发。闭包是 `'static + Send + Sync`，可移入 Tokio 任务。
    pub(super) fn data_changed_notify(&self) -> Arc<dyn Fn() + Send + Sync> {
        let refresh_tx = self.refresh_tx.lock().unwrap().clone();
        Arc::new(move || {
            if let Some(tx) = &refresh_tx {
                let _ = tx.send(crate::notify::RefreshMsg::DataChanged);
            }
        })
    }

    pub fn notify_ui_changed(&self) {
        if let Some(ref tx) = *self.refresh_tx.lock().unwrap() {
            let _ = tx.send(crate::notify::RefreshMsg::UiChanged);
        }
    }

    pub async fn perform_sync(self: Arc<Self>) -> SyncRunOutcome {
        self.sync_service.perform_full_sync().await
    }
    pub async fn perform_file_only_sync(self: Arc<Self>) -> SyncRunOutcome {
        self.sync_service.perform_file_only_sync().await
    }

    /// Immediately closes the synchronization admission gate. Call this
    /// before persisting a disabled session so a concurrent trigger cannot
    /// start another round with the old configuration.
    pub fn begin_disable_sync_session(&self) {
        self.sync_service.begin_disable();
    }

    /// Reopen the admission gate when the settings transaction that requested
    /// a disable could not be persisted.
    pub fn cancel_disable_sync_session(&self) {
        self.sync_service.cancel_disable();
    }

    /// Wait for an in-flight synchronization round to leave the coordinator
    /// after `begin_disable_sync_session` has closed the admission gate.
    pub async fn wait_for_sync_quiescence(&self) -> Result<()> {
        let sync_service = self.sync_service.clone();
        crate::runtime::RUNTIME
            .spawn(async move { sync_service.wait_for_quiescence().await })
            .await
            .map_err(|error| anyhow!("停止同步任务失败: {error}"))?;
        self.notify_ui_changed();
        Ok(())
    }

    /// 只读接口：最近一次文件同步摘要（UI 不得直接访问 database）。
    pub fn file_sync_summary(&self) -> Result<Option<FileSyncSummaryView>> {
        self.sync_service.file_sync_summary()
    }

    pub async fn test_webdav_config(
        &self,
        endpoint: String,
        username: String,
        password: String,
        remote_path: String,
    ) -> Result<(), String> {
        let config_json = serde_json::to_string(&file::WebDavConfig {
            enabled: true,
            endpoint,
            username,
            password,
            remote_path,
        })
        .map_err(|e| e.to_string())?;
        self.sync_service
            .test_backend_config("webdav", &config_json)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn test_mysql_config(&self, config: models::DatabaseConfig) -> Result<(), String> {
        let sync_service = self.sync_service.clone();
        crate::runtime::RUNTIME
            .spawn(async move { sync_service.test_mysql_config(config).await })
            .await
            .map_err(|e| format!("MySQL 测试任务失败: {e}"))?
            .map_err(|e| e.to_string())
    }

    /// 设置界面的授权操作只返回令牌；是否保存由设置提交流程决定。
    pub async fn authorize_google_drive(client_id: &str, client_secret: &str) -> Result<String> {
        file::google_drive::complete_oauth_flow(client_id, client_secret).await
    }

    /// Database-sync facade for UI callers. The UI never reaches database or
    /// MySQL primitives directly.
    pub fn database_sync_target(&self) -> Result<DatabaseSyncTarget> {
        self.sync_service.database_sync_target()
    }

    pub async fn confirm_database_setup(
        &self,
        target: DatabaseSyncTarget,
        direction: DatabaseSetupDirection,
    ) -> Result<()> {
        let sync_service = self.sync_service.clone();
        crate::runtime::RUNTIME
            .spawn(async move { sync_service.confirm_database_setup(target, direction).await })
            .await
            .map_err(|error| anyhow!("数据库同步设置失败: {error}"))?
    }

    pub async fn clear_remote_database(&self) -> Result<()> {
        let sync_service = self.sync_service.clone();
        crate::runtime::RUNTIME
            .spawn(async move { sync_service.clear_remote_database().await })
            .await
            .map_err(|e| anyhow!("清空远程数据库任务失败: {e}"))??;
        self.notify_data_changed();
        self.notify_ui_changed();
        Ok(())
    }

    pub async fn clear_remote_files(&self) -> Result<()> {
        let sync_service = self.sync_service.clone();
        crate::runtime::RUNTIME
            .spawn(async move { sync_service.clear_remote_files().await })
            .await
            .map_err(|e| anyhow!("清空远程文件任务失败: {e}"))??;
        self.notify_ui_changed();
        Ok(())
    }

    pub fn list_database_sync_conflicts(&self) -> Result<Vec<models::sync::SyncConflict>> {
        self.sync_service.list_database_sync_conflicts()
    }

    /// UI-002: 文件冲突列表
    pub fn list_attachment_file_conflicts(
        &self,
    ) -> Result<Vec<models::file_sync::AttachmentFileConflict>> {
        self.sync_service.list_all_file_conflicts()
    }

    pub async fn resolve_attachment_file_conflict_keep_local(
        &self,
        attachment_id: &str,
        file_library_id: &str,
        reason: &str,
    ) -> Result<()> {
        self.sync_service
            .resolve_file_conflict_keep_local(attachment_id, file_library_id, reason)
            .await
    }

    pub async fn resolve_attachment_file_conflict_take_remote(
        &self,
        attachment_id: &str,
        file_library_id: &str,
        reason: &str,
    ) -> Result<()> {
        self.sync_service
            .resolve_file_conflict_take_remote(attachment_id, file_library_id, reason)
            .await
    }

    pub async fn recheck_attachment_file_conflict(
        &self,
        attachment_id: &str,
        file_library_id: &str,
        reason: &str,
    ) -> Result<bool> {
        self.sync_service
            .recheck_file_conflict(attachment_id, file_library_id, reason)
            .await
    }

    /// OBS-001: 读取复合 flags（冲突计数等）
    pub fn sync_composite_flags(&self) -> crate::sync::SyncCompositeFlags {
        self.sync_state
            .lock()
            .map(|s| s.composite.clone())
            .unwrap_or_default()
    }

    pub fn choose_remote_database_conflict(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<()> {
        self.sync_service
            .choose_remote_database_conflict(entity_type, entity_id)
    }

    pub fn keep_local_database_conflict(&self, entity_type: &str, entity_id: &str) -> Result<()> {
        self.sync_service
            .keep_local_database_conflict(entity_type, entity_id)
    }

    pub fn database_sync_summary(&self) -> Result<Option<DatabaseSyncSummary>> {
        self.sync_service.database_sync_summary()
    }

    pub async fn prepare_attachment_for_open(
        &self,
        attachment_id: &str,
    ) -> Result<crate::sync::attachments::PreparedAttachment> {
        self.sync_service
            .prepare_attachment_for_open(attachment_id)
            .await
    }

    pub async fn get_attachment_sync_issue(
        &self,
        attachment_id: &str,
    ) -> Result<Option<crate::sync::attachments::AttachmentSyncIssue>> {
        self.sync_service
            .get_attachment_sync_issue(attachment_id)
            .await
    }

    /// 内部助手：消除“操作 -> 通知 -> 返回”模板代码
    pub(super) fn op_notify<R>(&self, op: impl FnOnce() -> Result<R>) -> Result<R> {
        let res = op()?;
        self.notify_data_changed();
        Ok(res)
    }
}
