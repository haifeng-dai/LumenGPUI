use crate::ai_chat::AiAppService;
use crate::analysis::CCFService;
use crate::citation_export::CitationExportService;
use crate::context::AppContext;
use crate::database_sync::{DatabaseSetupDirection, DatabaseSyncTarget};
use crate::domains::{
    AttachmentDomainService, ConfigDomainService, DuplicateReviewDomainService,
    LiteratureDomainService, MetadataFetchDomainService, SubscriptionDomainService,
};
use crate::feed::{FeedService, FetcherService};
use crate::library::{AttachmentService, FolderService, LiteratureService, TagService};
use crate::sync::{FileSyncSummaryView, SyncError, SyncService, SyncStateInner};
use crate::translation::TranslationAppService;
use anyhow::{Result, anyhow};
use i18n::Language;
use log::{debug, info};
use models::config::AppConfig;
use models::file_sync::WebDavSetupDirection;
use models::sync::DatabaseSyncSummary;
use std::sync::{Arc, Mutex};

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
        let notify_download_started: Arc<dyn Fn() + Send + Sync> = {
            let tx = refresh_tx.clone();
            Arc::new(move || {
                if let Some(tx) = tx.lock().unwrap().as_ref() {
                    let _ = tx.send(crate::notify::RefreshMsg::AttachmentDownloadStarted);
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
            notify_download_started,
        )
        .expect("Failed to initialize sync_service");
        let sync_service = Arc::new(sync_service);
        let db = sync_service.db.clone();
        let file_manager = sync_service.file_manager.clone();
        if let Err(e) = sync_service.restore_status_from_persistent_conflicts() {
            debug!("MainApp: 恢复持久化冲突状态失败: {e}");
        }
        if let Err(e) = sync_service.restore_file_status_from_persistent_conflicts() {
            debug!("MainApp: 恢复文件冲突状态失败: {e}");
        }
        let ctx = Arc::new(AppContext::new(
            db,
            Arc::new(std::sync::RwLock::new(initial_state)),
            local_state_manager,
            file_manager,
            config,
            refresh_tx,
        ));
        let literature_service = Arc::new(LiteratureService::new());
        let attachment_service = Arc::new(AttachmentService::new());
        let folder_service = Arc::new(FolderService::new());
        let tag_service = Arc::new(TagService::new());
        let feed_service = Arc::new(FeedService::new());
        let fetcher_service = Arc::new(FetcherService::new());

        let request_sync: Arc<dyn Fn() + Send + Sync> = {
            let sync = sync_service.clone();
            Arc::new(move || sync.request_sync())
        };
        let notify_data_changed: Arc<dyn Fn() + Send + Sync> = {
            let sync = sync_service.clone();
            let ctx_ref = ctx.clone();
            Arc::new(move || {
                sync.request_sync();
                ctx_ref.notify_data_changed();
            })
        };

        let translation_service = Arc::new(TranslationAppService::new(ctx.clone()));
        let ai_service = Arc::new(AiAppService::new(ctx.clone(), literature_service.clone()));
        let citation_export_service = Arc::new(CitationExportService::new(ctx.clone()));

        let literature_domain = Arc::new(LiteratureDomainService::new(
            ctx.clone(),
            literature_service.clone(),
            folder_service.clone(),
            tag_service.clone(),
            notify_data_changed.clone(),
        ));
        let attachment_domain = Arc::new(AttachmentDomainService::new(
            ctx.clone(),
            literature_service.clone(),
            attachment_service.clone(),
            sync_service.clone(),
            notify_data_changed.clone(),
        ));
        let subscription_domain = Arc::new(SubscriptionDomainService::new(
            ctx.clone(),
            feed_service.clone(),
            literature_service.clone(),
            notify_data_changed.clone(),
            request_sync,
        ));
        let metadata_fetch_domain = Arc::new(MetadataFetchDomainService::new(
            fetcher_service.clone(),
        ));
        let duplicate_review_domain = Arc::new(DuplicateReviewDomainService::new(
            ctx.clone(),
            literature_service.clone(),
            attachment_domain.clone(),
            notify_data_changed,
        ));
        let config_domain = Arc::new(ConfigDomainService::new(
            ctx.clone(),
            translation_service.clone(),
        ));

        (
            Self {
                sync_state,
                dangerous_op_confirm: Mutex::new(None),
                refresh_tx: ctx.refresh_tx().clone(),
                literature_domain,
                attachment_domain,
                subscription_domain,
                metadata_fetch_domain,
                duplicate_review_domain,
                config_domain,
                literature_service,
                attachment_service,
                folder_service,
                tag_service,
                feed_service,
                db: ctx.db().clone(),
                file_manager: ctx.file_manager().clone(),
                sync_service,
                fetcher_service,
                citation_export_service,
                ccf_service: Arc::new(CCFService::new()),
                local_state: ctx.local_state().clone(),
                local_state_manager: ctx.local_state_manager().clone(),
                translation_service,
                ai_service,
                config: ctx.config().clone(),
                ctx,
            },
            sync_rx,
        )
    }

    /// 获取共享基础设施组合根。
    #[must_use]
    pub fn ctx(&self) -> &Arc<AppContext> {
        &self.ctx
    }

    #[must_use]
    pub fn literature_domain(&self) -> &Arc<LiteratureDomainService> {
        &self.literature_domain
    }

    #[must_use]
    pub fn attachment_domain(&self) -> &Arc<AttachmentDomainService> {
        &self.attachment_domain
    }

    #[must_use]
    pub fn subscription_domain(&self) -> &Arc<SubscriptionDomainService> {
        &self.subscription_domain
    }

    #[must_use]
    pub fn metadata_fetch_domain(&self) -> &Arc<MetadataFetchDomainService> {
        &self.metadata_fetch_domain
    }

    #[must_use]
    pub fn duplicate_review_domain(&self) -> &Arc<DuplicateReviewDomainService> {
        &self.duplicate_review_domain
    }

    #[must_use]
    pub fn config_domain(&self) -> &Arc<ConfigDomainService> {
        &self.config_domain
    }

    /// OPS-001: 危险维护操作二次确认。
    pub fn begin_dangerous_op(&self, op: &str) -> Result<bool> {
        if self.sync_service.is_sync_running() {
            return Err(anyhow::anyhow!(SyncError::Busy));
        }
        let mut slot = self.dangerous_op_confirm.lock().unwrap();
        if let Some((prev, at)) = slot.as_ref()
            && prev == op
            && at.elapsed() < std::time::Duration::from_secs(30)
        {
            *slot = None;
            return Ok(true);
        }
        *slot = Some((op.to_string(), std::time::Instant::now()));
        Ok(false)
    }

    pub fn update_config(&self, new_config: AppConfig) -> Result<()> {
        debug!("MainApp: 正在更新配置...");
        if self.database_setup_for_settings(&new_config)?.is_some() {
            return Err(anyhow!(SyncError::SetupRequired));
        }
        if self.webdav_setup_for_settings(&new_config)? {
            return Err(anyhow!(SyncError::SetupRequired));
        }
        crate::config::save_config(self.ctx.local_state_manager(), &new_config)?;
        let local_state = self.ctx.local_state().read().unwrap().clone();
        self.apply_committed_config(new_config, local_state, false, None, None)
            .map(|_| ())
    }

    /// 密码和按需下载变更不属于文件目标切换。
    pub fn webdav_setup_for_settings(&self, new_config: &AppConfig) -> Result<bool> {
        if !new_config.webdav.enabled {
            return Ok(false);
        }
        let current = self.ctx.config_snapshot();
        let fingerprint = |config: &AppConfig| {
            file::WebDavConfig {
                enabled: config.webdav.enabled,
                endpoint: config.webdav.endpoint.clone(),
                username: config.webdav.username.clone(),
                password: String::new(),
                remote_path: config.webdav.remote_path.clone(),
            }
            .target_fingerprint()
        };
        let new_target = fingerprint(new_config)?;
        let target_changed = !current.webdav.enabled
            || match fingerprint(&current) {
                Ok(old_target) => old_target != new_target,
                Err(_) => true,
            };
        Ok(target_changed)
    }

    /// 在提交目标变更或启用未确认的数据库前，要求用户选择覆盖方向。
    pub fn database_setup_for_settings(
        &self,
        new_config: &AppConfig,
    ) -> Result<Option<DatabaseSyncTarget>> {
        if !new_config.database.use_remote {
            return Ok(None);
        }
        let current = self.ctx.config_snapshot();
        let target = DatabaseSyncTarget::for_config(&new_config.database);
        let target_changed =
            target.fingerprint != DatabaseSyncTarget::for_config(&current.database).fingerprint;
        let activating = !current.database.use_remote && new_config.database.use_remote;
        let state = self.ctx.db().get_local_sync_state()?;
        if target_changed
            || (activating
                && (state.setup_pending
                    || state.target.as_deref() != Some(target.fingerprint.as_str())))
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
    ) -> Result<Option<tokio::sync::oneshot::Receiver<Result<(), SyncError>>>> {
        if self.sync_service.configuration_pending() {
            return Err(anyhow!(SyncError::Busy));
        }
        match (
            self.database_setup_for_settings(&new_config)?,
            database_setup.as_ref(),
        ) {
            (Some(expected), Some((target, _))) if &expected == target => {}
            (Some(_), _) => return Err(anyhow!(SyncError::TargetChanged)),
            (None, Some(_)) => return Err(anyhow!(SyncError::TargetChanged)),
            (None, None) => {}
        }
        if self.webdav_setup_for_settings(&new_config)? != webdav_setup.is_some() {
            return Err(anyhow!(SyncError::TargetChanged));
        }
        if webdav_setup.is_some() && new_local_state.webdav_password.is_empty() {
            return Err(anyhow!(SyncError::SetupRequired));
        }
        let old_local_state = self.ctx.local_state().read().unwrap().clone();
        let was_pending = self.ctx.db().webdav_setup_pending()?;
        self.ctx.local_state_manager().save_all(&new_local_state)?;
        if webdav_setup.is_some()
            && let Err(error) = self.ctx.db().set_webdav_setup_pending(true)
        {
            let _ = self.ctx.local_state_manager().save_all(&old_local_state);
            return Err(error.into());
        }
        if let Err(error) = crate::config::save_config(self.ctx.local_state_manager(), &new_config)
        {
            let _ = self.ctx.local_state_manager().save_all(&old_local_state);
            if webdav_setup.is_some() {
                let _ = self.ctx.db().set_webdav_setup_pending(was_pending);
            }
            return Err(error);
        }
        let secrets_changed = old_local_state.webdav_password != new_local_state.webdav_password
            || old_local_state.google_drive_refresh_token
                != new_local_state.google_drive_refresh_token;
        *self.ctx.local_state().write().unwrap() = new_local_state.clone();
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
    ) -> Result<Option<tokio::sync::oneshot::Receiver<Result<(), SyncError>>>> {
        let old_config = self.ctx.config_snapshot();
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
            || old_config.database != new_config.database
            || old_config.webdav != new_config.webdav
            || old_config.google_drive != new_config.google_drive;
        let completion =
            if sync_config_changed || database_setup.is_some() || webdav_setup.is_some() {
                Some(self.sync_service.queue_config_update(
                    &new_config,
                    backend_name,
                    &backend_config_json,
                    on_demand,
                    database_setup,
                    webdav_setup,
                ))
            } else {
                None
            };
        self.config_domain.apply_non_sync_config(new_config);
        Ok(completion)
    }

    pub fn preview_translation_engine(&self, engine: &str) {
        self.config_domain.preview_translation_engine(engine);
    }

    pub fn preview_language(&self, language: &str) {
        self.config_domain.preview_language(language);
    }

    pub fn clear_language_preview(&self) {
        self.config_domain.clear_language_preview();
    }

    pub fn current_language(&self) -> Language {
        self.config_domain.current_language()
    }

    pub fn notify_data_changed(&self) {
        self.sync_service.request_sync();
        self.ctx.notify_data_changed();
    }

    pub fn notify_ui_changed(&self) {
        self.ctx.notify_ui_changed();
    }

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

    pub async fn authorize_google_drive(client_id: &str, client_secret: &str) -> Result<String> {
        file::google_drive::complete_oauth_flow(client_id, client_secret).await
    }

    pub fn database_sync_target(&self) -> Result<DatabaseSyncTarget> {
        self.sync_service.database_sync_target()
    }

    pub fn confirm_database_setup(
        &self,
        target: DatabaseSyncTarget,
        direction: DatabaseSetupDirection,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.sync_service.confirm_database_setup(target, direction)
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

    pub fn list_database_sync_conflicts(
        &self,
    ) -> Result<Vec<models::sync::SyncConflictConfirmation>> {
        self.sync_service
            .list_database_sync_conflicts()
            .inspect_err(|error| {
                log::error!(
                    "Database conflict list read failed: {}",
                    crate::sync::diagnostics::error_details(error)
                );
            })
    }

    pub fn list_attachment_file_conflicts(
        &self,
    ) -> Result<Vec<models::file_sync::AttachmentFileConflict>> {
        self.sync_service
            .list_all_file_conflicts()
            .inspect_err(|error| {
                log::error!(
                    "File conflict list read failed: {}",
                    crate::sync::diagnostics::error_details(error)
                );
            })
    }

    pub async fn resolve_attachment_file_conflict_keep_local(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        self.sync_service
            .resolve_file_conflict_keep_local(attachment_id, target_fingerprint, reason)
            .await.inspect_err(|error| {
                log::error!("File conflict operation=keep_local attachment_id={attachment_id} target={target_fingerprint} reason={reason} {}", crate::sync::diagnostics::error_details(error));
            })
    }

    pub async fn resolve_attachment_file_conflict_take_remote(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        self.sync_service
            .resolve_file_conflict_take_remote(attachment_id, target_fingerprint, reason)
            .await.inspect_err(|error| {
                log::error!("File conflict operation=take_remote attachment_id={attachment_id} target={target_fingerprint} reason={reason} {}", crate::sync::diagnostics::error_details(error));
            })
    }

    pub async fn recheck_attachment_file_conflict(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<bool> {
        self.sync_service
            .recheck_file_conflict(attachment_id, target_fingerprint, reason)
            .await.inspect_err(|error| {
                log::error!("File conflict operation=recheck attachment_id={attachment_id} target={target_fingerprint} reason={reason} {}", crate::sync::diagnostics::error_details(error));
            })
    }

    pub fn sync_composite_flags(&self) -> crate::sync::SyncCompositeFlags {
        self.sync_state
            .lock()
            .map(|s| s.composite.clone())
            .unwrap_or_default()
    }

    pub fn choose_remote_database_conflict(
        &self,
        expected: models::sync::SyncConflictConfirmation,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.sync_service.choose_remote_database_conflict(expected)
    }

    pub fn keep_local_database_conflict(
        &self,
        expected: models::sync::SyncConflictConfirmation,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.sync_service.keep_local_database_conflict(expected)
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

    /// 开发维护入口；UI 完成二次确认后调用。
    pub fn clear_local_database(&self) -> Result<()> {
        self.sync_service.clear_local_database()
    }

    pub fn clear_local_files(&self) -> Result<()> {
        self.sync_service.clear_local_files()
    }
}
