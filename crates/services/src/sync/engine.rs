//! 同步引擎模块
//!
//! 作为同步协调器，负责统一管理和调度附件同步和元数据同步任务，
//! 提供自动同步循环控制。
//!
//! 解耦说明：本模块不再依赖 `MainApp`。原 `Arc<MainApp>` 仅用于三件事——
//! 戳 `sync_state`、发 UI 变更通知、触发内存刷新——现统一改为构造时注入
//! `sync_state: Arc<Mutex<SyncStateInner>>` 与 `notify_data` / `notify_ui` 两个 `'static` 闭包。
//! `notify_data` 仅发 `DataChanged`（与 `MainApp::data_changed_notify` 语义一致，
//! 不再顺带 `request_sync`，避免同步成功后无限重触发）。

use super::diagnostics::{error_details, format_sync_event};
use crate::database_sync::{DatabaseSetupDirection, DatabaseSyncService, DatabaseSyncTarget};
use crate::runtime::RUNTIME;
use crate::sync::SyncError;
use crate::sync::attachments::{FilePreflight, FileRoundSummary, FileSyncService};
use crate::sync::progress::{
    DatabaseSyncStatus, FileSyncErrorKind, FileSyncStatus, FileSyncSummaryView, SyncStateInner,
};
use anyhow::Result;
use database::Database;
use file::LocalFileManager;
use log::{debug, error, info};
use models::config::AppConfig;
use models::file_sync::{FileSyncSummary, WebDavSetupDirection};
use models::sync::DatabaseSyncSummary;
use std::{sync::Arc, time::Instant};
use tokio::{
    sync::{Mutex, MutexGuard, mpsc},
    time::{Duration, interval, sleep},
};
use uuid::Uuid;

#[derive(Clone, Debug)]
struct SyncRunLog {
    run_id: String,
    started_at: Instant,
    /// 测试观察点：记录每条事件的原始文本；生产路径不读取，仅用于确定性验证。
    #[cfg(test)]
    recorded: Option<Arc<std::sync::Mutex<Vec<String>>>>,
}

impl SyncRunLog {
    fn new() -> Self {
        Self {
            run_id: Uuid::new_v4().simple().to_string()[..8].to_string(),
            started_at: Instant::now(),
            #[cfg(test)]
            recorded: None,
        }
    }

    #[cfg(test)]
    fn with_recorder() -> (Self, Arc<std::sync::Mutex<Vec<String>>>) {
        let recorded = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = Self {
            recorded: Some(recorded.clone()),
            ..Self::new()
        };
        (log, recorded)
    }

    fn event(&self, stage: &str, event: &str, fields: &str) {
        let elapsed_ms = self.started_at.elapsed().as_millis();
        let line = format_sync_event(&self.run_id, stage, event, elapsed_ms, fields);
        if event == "failed" {
            error!("{line}");
        } else {
            info!("{line}");
        }
        #[cfg(test)]
        if let Some(recorded) = &self.recorded
            && let Ok(mut entries) = recorded.lock()
        {
            entries.push(line);
        }
    }
}

/// 本轮整体 outcome（overall 阶段）：Error 视为失败，PartialFailure 单列；
/// 目标确认/禁用状态单列，绝不记为 complete。
/// STATE-002: 持久化文件冲突存在时，不得回到 Complete/Waiting。
fn apply_persistent_file_conflict_overlay(
    status: FileSyncStatus,
    persistent_conflicts: usize,
) -> FileSyncStatus {
    if persistent_conflicts == 0 {
        return status;
    }
    match status {
        FileSyncStatus::NeedsRecheck
        | FileSyncStatus::InitializationRequired
        | FileSyncStatus::Disabled
        | FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed)
        | FileSyncStatus::Error(FileSyncErrorKind::PreflightFailed) => status,
        _ => FileSyncStatus::NeedsAttention,
    }
}

fn overall_outcome(status: &FileSyncStatus) -> &'static str {
    match status {
        FileSyncStatus::Complete => "complete",
        FileSyncStatus::PartialFailure => "partial_failure",
        FileSyncStatus::NeedsAttention => "needs_attention",
        FileSyncStatus::Waiting => "waiting",
        FileSyncStatus::Error(_) => "failed",
        FileSyncStatus::Disabled => "disabled",
        FileSyncStatus::NeedsRecheck => "needs_recheck",
        FileSyncStatus::InitializationRequired => "initialization_required",
        // Idle/Syncing 不应作为一轮的终态出现，单列以便发现问题
        FileSyncStatus::Idle | FileSyncStatus::Syncing => "unexpected_terminal_state",
    }
}

#[derive(Debug)]
struct SyncConfigCandidate {
    config: AppConfig,
    backend_name: String,
    backend_config_json: String,
    on_demand: bool,
    database_setup: Option<(DatabaseSyncTarget, DatabaseSetupDirection)>,
    webdav_setup: Option<WebDavSetupDirection>,
}

enum SyncRequest {
    Database,
    Attachments,
    DatabaseSetup(DatabaseSyncTarget, DatabaseSetupDirection),
    WebDavSetup(WebDavSetupDirection),
    Configure(Box<SyncConfigCandidate>),
    DatabaseConflict {
        expected: models::sync::SyncConflictConfirmation,
        use_remote: bool,
    },
}

struct QueuedRequest {
    operation: SyncRequest,
    generation: u64,
    completion: tokio::sync::oneshot::Sender<Result<(), SyncError>>,
}

#[derive(Default)]
struct SyncQueue {
    requests: std::collections::VecDeque<QueuedRequest>,
    worker_running: bool,
    generation: u64,
    active_generation: u64,
    configuration_pending: bool,
    database_configuration_pending: bool,
    file_configuration_pending: bool,
    database_pending: bool,
    files_pending: bool,
    database_again: bool,
    files_again: bool,
    database_paused: bool,
    files_paused: bool,
}

#[cfg(test)]
type SummaryPersistOverride = Arc<dyn Fn(&FileSyncSummary) -> Result<()> + Send + Sync>;

/// 同步协调器
#[derive(Clone)]
pub struct SyncService {
    pub db: Arc<Database>,
    pub(crate) file_manager: LocalFileManager,
    file_sync: Arc<FileSyncService>,
    database_sync: Arc<DatabaseSyncService>,
    sync_trigger: mpsc::Sender<()>,
    /// 统一协调锁（RAII）：完整同步、配置切换和冲突处理共用同一把锁，guard 在整个协调过程中持有，
    /// 提前返回 / 任务取消 / panic 时自动释放，禁止手工复位 bool。
    coordinator_lock: Arc<Mutex<()>>,
    /// 数据库、附件与配置请求共用 FIFO 队列；不替换已确认的操作。
    queue: Arc<std::sync::Mutex<SyncQueue>>,
    /// 共享同步状态（数据库/file 状态真源），由协调器与内部服务共同写入。
    sync_state: Arc<std::sync::Mutex<SyncStateInner>>,
    notify_ui: Arc<dyn Fn() + Send + Sync>,
    notify_data: Arc<dyn Fn() + Send + Sync>,
    /// 测试注入点（仅测试构建存在）：非 None 时替代真实 Summary 写库，
    /// 用于确定性注入持久化失败，不依赖文件系统权限等平台语义。
    #[cfg(test)]
    summary_persist_override: Option<SummaryPersistOverride>,
}

impl std::fmt::Debug for SyncService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncService")
            .field("file_sync", &self.file_sync)
            .field("database_sync", &self.database_sync)
            .finish()
    }
}

fn select_file_target(db: &Database, backend_name: &str, config_json: &str) -> Result<()> {
    let target = if backend_name == "webdav" {
        serde_json::from_str::<file::WebDavConfig>(config_json)?.target_fingerprint()?
    } else {
        String::new()
    };
    db.set_sync_meta("active_file_target", &target)?;
    Ok(())
}

impl SyncService {
    /// 创建新的同步协调器
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &AppConfig,
        backend_name: &str,
        backend_config_json: &str,
        on_demand: bool,
        sync_state: Arc<std::sync::Mutex<SyncStateInner>>,
        notify_ui: Arc<dyn Fn() + Send + Sync>,
        notify_data: Arc<dyn Fn() + Send + Sync>,
        notify_download_started: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(Self, mpsc::Receiver<()>)> {
        info!("存储管理: 正在初始化同步协调器...");
        let db = Arc::new(Database::new(config.get_database_path())?);
        let file_manager = LocalFileManager::new(config.attachment_path.clone())?;

        info!(
            "存储管理: 共享资源初始化完成 (数据库: {:?})",
            config.get_database_path()
        );

        if let Err(error) = select_file_target(&db, backend_name, backend_config_json) {
            db.set_sync_meta("active_file_target", "")?;
            error!("Invalid configured file target: {}", error_details(&error));
        }
        let backend = file::create_backend(backend_name, backend_config_json);

        let file_sync = FileSyncService::new(
            db.clone(),
            file_manager.clone(),
            backend,
            notify_ui.clone(),
            notify_download_started,
        );
        file_sync.set_on_demand(on_demand);

        let manager = Arc::new(database::MySqlManager::new(config.database.clone()));
        let database_sync = DatabaseSyncService::new(
            db.clone(),
            manager,
            sync_state.clone(),
            notify_ui.clone(),
            notify_data.clone(),
        );

        let (tx, rx) = mpsc::channel(32);

        let manager = Self {
            db: db.clone(),
            file_manager: file_manager.clone(),
            file_sync: Arc::new(file_sync),
            database_sync: Arc::new(database_sync),
            sync_trigger: tx,
            coordinator_lock: Arc::new(Mutex::new(())),
            queue: Arc::new(std::sync::Mutex::new(SyncQueue::default())),
            sync_state: sync_state.clone(),
            notify_ui: notify_ui.clone(),
            notify_data,
            #[cfg(test)]
            summary_persist_override: None,
        };

        info!("存储管理: 同步协调器初始化完成");
        Ok((manager, rx))
    }

    /// 排队应用同步相关配置。当前同步轮次继续使用旧配置；worker 取得统一
    /// 协调锁后才替换 backend/MySQL，仅执行用户确认的对应接入操作。
    pub fn queue_config_update(
        &self,
        config: &AppConfig,
        backend_name: &str,
        backend_config_json: &str,
        on_demand: bool,
        database_setup: Option<(DatabaseSyncTarget, DatabaseSetupDirection)>,
        webdav_setup: Option<WebDavSetupDirection>,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        let candidate = SyncConfigCandidate {
            config: config.clone(),
            backend_name: backend_name.to_string(),
            backend_config_json: backend_config_json.to_string(),
            on_demand,
            database_setup,
            webdav_setup,
        };
        self.enqueue(SyncRequest::Configure(Box::new(candidate)))
    }

    fn enqueue(
        &self,
        operation: SyncRequest,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let start = {
            let mut queue = self.queue.lock().unwrap();
            if matches!(operation, SyncRequest::Configure(_)) {
                if queue.configuration_pending {
                    let _ = tx.send(Err(SyncError::Busy));
                    return rx;
                }
                if let SyncRequest::Configure(candidate) = &operation {
                    queue.database_configuration_pending = candidate.database_setup.is_some();
                    queue.file_configuration_pending = candidate.webdav_setup.is_some();
                }
                queue.configuration_pending = true;
                queue.generation = queue.generation.saturating_add(1);
            }
            let pending = match operation {
                SyncRequest::Database | SyncRequest::DatabaseSetup(..) => {
                    Some(&mut queue.database_pending)
                }
                SyncRequest::Attachments | SyncRequest::WebDavSetup(..) => {
                    Some(&mut queue.files_pending)
                }
                SyncRequest::Configure(_) | SyncRequest::DatabaseConflict { .. } => None,
            };
            if let Some(pending) = pending {
                if *pending {
                    let _ = tx.send(Err(SyncError::Busy));
                    return rx;
                }
                *pending = true;
            }
            if let Ok(mut state) = self.sync_state.lock() {
                match &operation {
                    SyncRequest::Database | SyncRequest::DatabaseSetup(..) => {
                        state.database_queued = true
                    }
                    SyncRequest::Attachments | SyncRequest::WebDavSetup(..) => {
                        state.file_queued = true
                    }
                    SyncRequest::Configure(_) | SyncRequest::DatabaseConflict { .. } => {}
                }
            }
            let generation = queue.generation;
            queue.requests.push_back(QueuedRequest {
                operation,
                generation,
                completion: tx,
            });
            if queue.worker_running {
                false
            } else {
                queue.worker_running = true;
                true
            }
        };
        (self.notify_ui)();
        if start {
            let service = self.clone();
            RUNTIME.spawn(async move {
                service.run_request_worker().await;
            });
        }
        rx
    }

    pub fn configuration_pending(&self) -> bool {
        self.queue.lock().unwrap().configuration_pending
    }

    pub fn configuration_pending_for(&self, files: bool) -> bool {
        let queue = self.queue.lock().unwrap();
        if files {
            queue.file_configuration_pending
        } else {
            queue.database_configuration_pending
        }
    }

    pub fn configuration_generation(&self) -> u64 {
        self.queue.lock().unwrap().generation
    }

    pub fn cancel_waiting(&self, files: bool) {
        let mut queue = self.queue.lock().unwrap();
        let mut retained = std::collections::VecDeque::new();
        while let Some(request) = queue.requests.pop_front() {
            let cancel = matches!(
                (&request.operation, files),
                (
                    SyncRequest::Database | SyncRequest::DatabaseSetup(..),
                    false
                ) | (
                    SyncRequest::Attachments | SyncRequest::WebDavSetup(..),
                    true
                )
            );
            if cancel {
                let _ = request.completion.send(Err(SyncError::Cancelled));
            } else {
                retained.push_back(request);
            }
        }
        queue.requests = retained;
        let queued = queue.requests.iter().any(|request| {
            matches!(
                (&request.operation, files),
                (
                    SyncRequest::Database | SyncRequest::DatabaseSetup(..),
                    false
                ) | (
                    SyncRequest::Attachments | SyncRequest::WebDavSetup(..),
                    true
                )
            )
        });
        if let Ok(mut state) = self.sync_state.lock() {
            if files {
                if state.file_queued {
                    queue.files_pending = queued;
                    state.file_queued = queued;
                }
            } else if state.database_queued {
                queue.database_pending = queued;
                state.database_queued = queued;
            }
        }
        drop(queue);
        (self.notify_ui)();
    }

    fn enqueue_automatic(&self, files: bool) {
        {
            let mut queue = self.queue.lock().unwrap();
            let pending = if files {
                queue.files_pending
            } else {
                queue.database_pending
            };
            if pending {
                let state = self.sync_state.lock().unwrap();
                let queued = if files {
                    state.file_queued
                } else {
                    state.database_queued
                };
                if !queued {
                    if files {
                        queue.files_again = true;
                    } else {
                        queue.database_again = true;
                    }
                }
                return;
            }
        }
        drop(self.enqueue(if files {
            SyncRequest::Attachments
        } else {
            SyncRequest::Database
        }));
    }

    pub fn request_database_sync(&self) {
        self.queue.lock().unwrap().database_paused = false;
        drop(self.enqueue(SyncRequest::Database));
    }
    pub fn request_attachment_sync(&self) {
        self.queue.lock().unwrap().files_paused = false;
        drop(self.enqueue(SyncRequest::Attachments));
    }

    async fn run_request_worker(self) {
        loop {
            {
                let mut queue = self.queue.lock().unwrap();
                if queue.requests.is_empty() {
                    queue.worker_running = false;
                    return;
                }
            }
            let guard = self.coordinator_lock.lock().await;
            let request = {
                let mut queue = self.queue.lock().unwrap();
                match queue.requests.pop_front() {
                    Some(request) => request,
                    None => {
                        drop(guard);
                        continue;
                    }
                }
            };
            let database = matches!(
                request.operation,
                SyncRequest::Database | SyncRequest::DatabaseSetup(..)
            );
            let files = matches!(
                request.operation,
                SyncRequest::Attachments | SyncRequest::WebDavSetup(..)
            );
            if let Ok(mut state) = self.sync_state.lock() {
                if database {
                    state.database_queued = false;
                }
                if files {
                    state.file_queued = false;
                }
            }
            let configuring = matches!(request.operation, SyncRequest::Configure(_));
            let stale =
                !configuring && request.generation != self.queue.lock().unwrap().active_generation;
            let result = if stale {
                Err(anyhow::anyhow!(SyncError::TargetChanged))
            } else {
                match request.operation {
                    SyncRequest::Database => self.run_database_round(&guard).await,
                    SyncRequest::Attachments => self.run_attachment_round(&guard).await,
                    SyncRequest::DatabaseSetup(target, direction) => {
                        let result = self.database_sync.confirm_setup(&target, direction).await;
                        self.queue.lock().unwrap().database_paused = result.is_err();
                        result
                    }
                    SyncRequest::WebDavSetup(direction) => {
                        if let Ok(mut state) = self.sync_state.lock() {
                            state.file_sync_status = FileSyncStatus::Syncing;
                        }
                        (self.notify_ui)();
                        let result = async {
                            self.db.set_webdav_setup_pending(true)?;
                            self.file_sync.confirm_webdav_setup(direction).await
                        }
                        .await;
                        self.queue.lock().unwrap().files_paused = result.is_err();
                        if result.is_ok() {
                            self.run_attachment_round(&guard).await
                        } else {
                            if let Err(error) = &result {
                                self.persist_file_setup_failure(error);
                            }
                            if let Ok(mut state) = self.sync_state.lock() {
                                state.file_sync_status = FileSyncStatus::InitializationRequired;
                            }
                            result
                        }
                    }
                    SyncRequest::DatabaseConflict {
                        expected,
                        use_remote,
                    } => {
                        if use_remote {
                            self.database_sync.choose_remote(&expected)
                        } else {
                            self.database_sync.keep_local_or_merged(&expected)
                        }
                    }
                    SyncRequest::Configure(candidate) => {
                        async {
                            self.queue.lock().unwrap().active_generation = request.generation;
                            select_file_target(
                                &self.db,
                                &candidate.backend_name,
                                &candidate.backend_config_json,
                            )?;
                            self.file_sync
                                .swap_backend(file::create_backend(
                                    &candidate.backend_name,
                                    &candidate.backend_config_json,
                                ))
                                .await;
                            self.file_sync.set_on_demand(candidate.on_demand);
                            self.database_sync.update_config(&candidate.config);
                            let mut error = None;
                            if let Some((target, direction)) = candidate.database_setup
                                && let Err(failure) =
                                    self.database_sync.confirm_setup(&target, direction).await
                            {
                                error = Some(failure);
                            }
                            if let Some(direction) = candidate.webdav_setup {
                                if let Ok(mut state) = self.sync_state.lock() {
                                    state.file_sync_status = FileSyncStatus::Syncing;
                                }
                                (self.notify_ui)();
                                if let Err(failure) =
                                    self.file_sync.confirm_webdav_setup(direction).await
                                {
                                    self.persist_file_setup_failure(&failure);
                                    if let Ok(mut state) = self.sync_state.lock() {
                                        state.file_sync_status =
                                            FileSyncStatus::InitializationRequired;
                                    }
                                    if error.is_none() {
                                        error = Some(failure);
                                    }
                                } else {
                                    self.queue.lock().unwrap().files_paused = false;
                                    if let Ok(mut state) = self.sync_state.lock() {
                                        state.file_sync_status = FileSyncStatus::Idle;
                                    }
                                    if let Err(failure) = self.run_attachment_round(&guard).await
                                        && error.is_none()
                                    {
                                        error = Some(failure);
                                    }
                                }
                            }
                            error.map_or(Ok(()), Err)
                        }
                        .await
                    }
                }
            };
            drop(guard);
            {
                let mut queue = self.queue.lock().unwrap();
                if configuring {
                    queue.configuration_pending = false;
                    queue.database_configuration_pending = false;
                    queue.file_configuration_pending = false;
                }
                if database {
                    queue.database_pending = false;
                }
                if files {
                    queue.files_pending = false;
                }
            }
            let (database_again, files_again) = {
                let mut queue = self.queue.lock().unwrap();
                (
                    database && std::mem::take(&mut queue.database_again),
                    files && std::mem::take(&mut queue.files_again),
                )
            };
            if database_again {
                self.enqueue_automatic(false);
            }
            if files_again {
                self.enqueue_automatic(true);
            }
            if let Err(error) = &result {
                error!("Sync operation failed: {}", error_details(error));
            }
            let _ = request
                .completion
                .send(result.map_err(|error| SyncError::from_error(&error)));
            if let Ok(mut state) = self.sync_state.lock() {
                state.refresh_cached_flags();
            }
            (self.notify_data)();
            (self.notify_ui)();
        }
    }

    pub fn request_sync(&self) {
        debug!("存储管理: 接收到手动同步请求");
        let tx = self.sync_trigger.clone();
        RUNTIME.spawn(async move {
            let _ = tx.send(()).await;
        });
    }

    /// OPS-001: 同步协调锁是否被占用（危险维护操作前置检查）。
    pub fn is_sync_running(&self) -> bool {
        self.queue.lock().unwrap().worker_running || self.coordinator_lock.try_lock().is_err()
    }

    pub fn start_auto_sync_loop(self: Arc<Self>, mut receiver: mpsc::Receiver<()>) {
        let manager = self.clone();
        RUNTIME.spawn(async move {
            info!("自动同步控制循环已启动");
            sleep(Duration::from_secs(5)).await;
            // 自动同步：锁冲突只需日志可观测，不弹 UI 通知，避免反复打扰
            manager.request_automatic_sync();
            let mut heartbeat = interval(Duration::from_secs(600));
            // 吃了 interval 首次立即返回的 tick，避免与上面的初始同步同时触发双发
            heartbeat.tick().await;
            loop {
                tokio::select! {
                    Some(()) = receiver.recv() => {

                        info!("检测到本地变更，准备同步 (15秒防抖)...");
                        sleep(Duration::from_secs(15)).await;
                        while receiver.try_recv().is_ok() {}
                        manager.request_automatic_database_sync();
                    }
                    _ = heartbeat.tick() => {
                        info!("执行周期性同步心跳...");
                        manager.request_automatic_sync();
                    }
                }
            }
        });
    }

    fn request_automatic_sync(&self) {
        self.request_automatic_database_sync();
        self.request_automatic_attachment_sync();
    }

    fn request_automatic_database_sync(&self) {
        if !self.queue.lock().unwrap().database_paused
            && self.database_sync.remote_database_enabled()
        {
            match self.database_sync.needs_setup() {
                Ok(false) => self.enqueue_automatic(false),
                Ok(true) => {}
                Err(_) => {
                    // 恢复入口记录完整错误并设置可见失败状态，不静默当成待配置。
                    let _ = self
                        .database_sync
                        .restore_status_from_persistent_conflicts();
                }
            }
        }
    }

    fn request_automatic_attachment_sync(&self) {
        if !self.queue.lock().unwrap().files_paused {
            match self.file_sync.setup_pending() {
                Ok(false) => self.enqueue_automatic(true),
                Ok(true) => {}
                Err(_) => {
                    let _ = self.restore_file_status_from_persistent_conflicts();
                    (self.notify_ui)();
                }
            }
        }
    }

    async fn run_database_round(&self, _guard: &MutexGuard<'_, ()>) -> Result<()> {
        if !self.database_sync.remote_database_enabled() {
            return Ok(());
        }
        let log = SyncRunLog::new();
        let result = self.database_sync.run_with_context(&log.run_id).await?;
        if result.failures > 0
            || result
                .upload
                .as_ref()
                .is_some_and(|upload| upload.failures > 0)
        {
            anyhow::bail!(SyncError::OperationFailed);
        }
        Ok(())
    }

    async fn run_attachment_round(&self, _guard: &MutexGuard<'_, ()>) -> Result<()> {
        let run_log = SyncRunLog::new();
        // 取得协调锁后重新读取本地附件记录。
        // preflight/list/plan/transfer 在文件引擎内部无法准确拆分，统一使用 file 阶段。
        run_log.event("file", "start", "");
        if let Ok(mut st) = self.sync_state.lock() {
            st.file_sync_status = FileSyncStatus::Syncing;
        }
        (self.notify_ui)();
        let status = match self.file_sync.sync_file_round(&run_log.run_id).await {
            Ok(summary) => {
                if let FilePreflight::Error(error) = &summary.preflight {
                    run_log.event(
                        "preflight",
                        "failed",
                        &format!(
                            "operation=preflight {}",
                            error_details(&anyhow::anyhow!(error.clone()))
                        ),
                    );
                }
                let event = if summary.failed > 0
                    || matches!(&summary.preflight, FilePreflight::Error(_))
                {
                    "failed"
                } else {
                    "complete"
                };
                run_log.event(
                    "file",
                    event,
                    &format!(
                        "uploaded={} downloaded={} deleted={} skipped={} waiting={} pending={} conflicts={} unknown={} unrecoverable={} failed={}",
                        summary.uploaded,
                        summary.downloaded,
                        summary.deleted,
                        summary.skipped,
                        summary.waiting,
                        summary.pending_download,
                        summary.conflicts,
                        summary.unknown_divergence,
                        summary.unrecoverable_missing,
                        summary.failed
                    ),
                );
                self.finalize_round_status(&run_log, &summary).await
            }
            Err(error) => {
                run_log.event(
                    "file",
                    "failed",
                    &format!("operation=attachment_round {}", error_details(&error)),
                );
                let round = FileRoundSummary {
                    failure: Some(super::error::failure("file", &error)),
                    preflight: FilePreflight::Error(String::new()),
                    uploaded: 0,
                    downloaded: 0,
                    deleted: 0,
                    skipped: 0,
                    waiting: 0,
                    failed: 1,
                    conflicts: 0,
                    unknown_divergence: 0,
                    pending_download: 0,
                    unrecoverable_missing: 0,
                    problems: Vec::new(),
                };
                self.finalize_round_status(&run_log, &round).await
            }
        };

        run_log.event(
            "overall",
            overall_outcome(&status),
            &format!("file_state={}", status.state_name()),
        );
        match status {
            FileSyncStatus::Error(_)
            | FileSyncStatus::PartialFailure
            | FileSyncStatus::NeedsAttention => Err(anyhow::anyhow!(SyncError::FileSyncIncomplete)),
            FileSyncStatus::InitializationRequired | FileSyncStatus::NeedsRecheck => {
                Err(anyhow::anyhow!(SyncError::SetupRequired))
            }
            _ => Ok(()),
        }
    }

    /// 由文件轮次结果收敛终态：持久化成功保留轮次终态；持久化失败降级为
    /// `SummaryPersistFailed`，绝不报告 Complete。
    /// 无论持久化成败，都写入内存终态并通知 UI。
    async fn finalize_round_status(
        &self,
        run_log: &SyncRunLog,
        round: &FileRoundSummary,
    ) -> FileSyncStatus {
        let (mut status, mut reason) = Self::file_status_from_round(round);
        // STATE-002: 终态叠加持久化文件冲突真源
        let persistent_file_conflicts = match self.count_persistent_file_conflicts(round) {
            Ok(count) => count,
            Err(error) => {
                error!("File sync state read failed: {}", error_details(&error));
                let status = FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed);
                if let Ok(mut state) = self.sync_state.lock() {
                    state.file_sync_status = status.clone();
                    state.refresh_cached_flags();
                }
                (self.notify_data)();
                (self.notify_ui)();
                return status;
            }
        };
        status = apply_persistent_file_conflict_overlay(status, persistent_file_conflicts);
        if persistent_file_conflicts > 0 && status == FileSyncStatus::NeedsAttention {
            reason = Some("needs_attention".to_string());
        }
        let status = match self.persist_file_sync_summary(
            &run_log.run_id,
            round,
            &status,
            reason.as_deref(),
        ) {
            Ok(()) => {
                run_log.event("summary_persist", "complete", "");
                status
            }
            Err(error) => {
                run_log.event(
                    "summary_persist",
                    "failed",
                    &format!("operation=summary_persist {}", error_details(&error)),
                );
                FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed)
            }
        };
        // 写文件终态（不覆盖数据库状态；数据库状态由 database_sync 服务维护）
        if let Ok(mut st) = self.sync_state.lock() {
            st.file_sync_status = status.clone();
            st.composite.file_conflict_count = persistent_file_conflicts;
            st.composite.unrecoverable_count = round.unrecoverable_missing;
            st.refresh_cached_flags();
        }
        (self.notify_data)();
        (self.notify_ui)();
        status
    }

    fn count_persistent_file_conflicts(&self, round: &FileRoundSummary) -> Result<usize> {
        match &round.preflight {
            FilePreflight::Ready {
                target_fingerprint, ..
            } => Ok(self.db.list_file_conflicts(target_fingerprint)?.len()),
            _ => Ok(self.db.count_attachment_file_conflicts()?),
        }
    }

    /// STATE-002: 启动时从持久化文件冲突恢复 NeedsAttention。
    pub fn restore_file_status_from_persistent_conflicts(&self) -> Result<FileSyncStatus> {
        let restored = (|| -> Result<FileSyncStatus> {
            super::landing::restore_known_pending(&self.db)?;
            let persistent = self.db.count_attachment_file_conflicts()?;
            let (base, missing) = if self.file_sync.setup_pending()? {
                (FileSyncStatus::InitializationRequired, 0)
            } else {
                match self.file_sync_summary()? {
                    Some(view) => {
                        let status = if view.state == FileSyncStatus::Syncing
                            || (view.state == FileSyncStatus::NeedsAttention
                                && persistent == 0
                                && view.unrecoverable_missing == 0
                                && view.failures == 0)
                        {
                            FileSyncStatus::NeedsRecheck
                        } else {
                            view.state
                        };
                        (status, view.unrecoverable_missing)
                    }
                    None => (FileSyncStatus::Idle, 0),
                }
            };
            // 只在全部读取成功后更新计数；缺失数代表当前目标最近一轮检查结果。
            if let Ok(mut state) = self.sync_state.lock() {
                state.composite.file_conflict_count = persistent;
                state.composite.unrecoverable_count = missing;
            }
            Ok(apply_persistent_file_conflict_overlay(base, persistent))
        })();
        let status = match &restored {
            Ok(status) => status.clone(),
            Err(error) => {
                error!(
                    "File sync state restoration failed: {}",
                    error_details(error)
                );
                FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed)
            }
        };
        if let Ok(mut state) = self.sync_state.lock() {
            state.file_sync_status = status;
            state.refresh_cached_flags();
        }
        restored
    }

    /// 由文件轮次结果推导类型化文件状态，返回 (状态, 脱敏原因)。
    ///
    /// STATE-001: Complete 仅当所有异常/等待计数为 0。
    /// 冲突/未知分歧/无法恢复 → NeedsAttention（可与失败并存）；
    /// 失败 → PartialFailure/Error；仅等待 → Waiting。
    fn file_status_from_round(summary: &FileRoundSummary) -> (FileSyncStatus, Option<String>) {
        match &summary.preflight {
            FilePreflight::Ready { .. } => {
                let attention =
                    summary.conflicts + summary.unknown_divergence + summary.unrecoverable_missing;
                let progress = summary.uploaded
                    + summary.downloaded
                    + summary.deleted
                    + summary.skipped
                    + summary.waiting
                    + summary.pending_download;
                if attention > 0 {
                    // 冲突/未知/无法恢复优先呈现给用户，失败计数保留在摘要中
                    (
                        FileSyncStatus::NeedsAttention,
                        Some("needs_attention".to_string()),
                    )
                } else if summary.failed > 0 {
                    if progress > 0 {
                        (
                            FileSyncStatus::PartialFailure,
                            Some("partial_failure".to_string()),
                        )
                    } else {
                        (
                            FileSyncStatus::Error(FileSyncErrorKind::TransferFailed),
                            Some("transfer_failed".to_string()),
                        )
                    }
                } else if summary.waiting > 0 || summary.pending_download > 0 {
                    (FileSyncStatus::Waiting, Some("waiting".to_string()))
                } else {
                    (FileSyncStatus::Complete, None)
                }
            }
            other => (FileSyncStatus::from_preflight(other), None),
        }
    }

    fn persist_file_setup_failure(&self, error: &anyhow::Error) {
        let run_log = SyncRunLog::new();
        let round = FileRoundSummary {
            failure: Some(super::error::failure("setup", error)),
            preflight: FilePreflight::Error(String::new()),
            uploaded: 0,
            downloaded: 0,
            deleted: 0,
            skipped: 0,
            waiting: 0,
            failed: 1,
            conflicts: 0,
            unknown_divergence: 0,
            pending_download: 0,
            unrecoverable_missing: 0,
            problems: Vec::new(),
        };
        run_log.event("setup", "failed", &error_details(error));
        if let Err(error) = self.persist_file_sync_summary(
            &run_log.run_id,
            &round,
            &FileSyncStatus::InitializationRequired,
            Some("setup_required"),
        ) {
            error!(
                "File setup failure summary could not be saved: {}",
                error_details(&error)
            );
        }
    }

    /// 持久化完整文件同步结果。
    ///
    /// 失败以 `Result` 上抛给 `finalize_round_status`，由其降级终态并记录
    /// `summary_persist` 事件；本函数只做原语写入，不吞错误、不打日志。
    /// 日志字段禁止携带数据库错误正文/路径/SQLite 内容。
    fn persist_file_sync_summary(
        &self,
        run_id: &str,
        round: &FileRoundSummary,
        status: &FileSyncStatus,
        reason: Option<&str>,
    ) -> Result<()> {
        let target_fingerprint = match &round.preflight {
            FilePreflight::Ready {
                target_fingerprint, ..
            } => Some(target_fingerprint.clone()),
            _ => self
                .db
                .get_sync_meta("active_file_target")?
                .filter(|target| !target.is_empty()),
        };
        let summary = FileSyncSummary {
            failure: round.failure.clone().or_else(|| {
                (round.failed > 0).then(|| models::sync::SyncFailure {
                    stage: "transfer".into(),
                    category: "unknown".into(),
                })
            }),
            problems: round.problems.clone(),
            uploaded: round.uploaded,
            downloaded: round.downloaded,
            deleted: round.deleted,
            skipped: round.skipped,
            waiting: round.waiting,
            pending_download: round.pending_download,
            unrecoverable_missing: round.unrecoverable_missing,
            conflicts: round.conflicts,
            unknown_divergence: round.unknown_divergence,
            failures: round
                .failed
                .max(usize::from(matches!(status, FileSyncStatus::Error(_)))),
            state: status.state_name().to_string(),
            reason: reason.map(|s| s.to_string()),
            run_id: run_id.to_string(),
            target_fingerprint,
            updated_at: chrono::Utc::now().timestamp(),
        };
        #[cfg(test)]
        if let Some(override_write) = &self.summary_persist_override {
            return override_write(&summary);
        }
        self.db
            .set_file_sync_summary(&summary)
            .map_err(anyhow::Error::from)
    }

    /// 只读接口：最近一次文件同步摘要（UI 不得直接访问 database）。
    ///
    /// 无记录返回 `Ok(None)`；记录损坏（状态类别无法识别）返回 `Err`，
    /// 调用方必须呈现不可用状态，不得降级为 Complete。
    pub fn attachment_recovery_directories(
        &self,
        attachment_id: &str,
    ) -> Result<Vec<std::path::PathBuf>> {
        super::landing::retained_directories(&self.db, attachment_id)
    }

    pub fn file_sync_summary(&self) -> Result<Option<FileSyncSummaryView>> {
        let Some(mut summary) = self.db.get_file_sync_summary()? else {
            return Ok(None);
        };
        // Validate even an inactive legacy result; corruption must remain observable.
        let view = FileSyncSummaryView::from_persisted(&summary)?;
        if let Some(target) = summary.target_fingerprint.as_ref()
            && uuid::Uuid::parse_str(target).is_ok()
        {
            summary.target_fingerprint = self.db.legacy_file_target(target)?;
            if summary.target_fingerprint.is_none() {
                return Ok(None);
            }
        }
        let active = self
            .db
            .get_sync_meta("active_file_target")?
            .filter(|target| !target.is_empty());
        if summary.target_fingerprint != active {
            return Ok(None);
        }
        Ok(Some(view))
    }

    pub async fn test_backend_config(&self, name: &str, config_json: &str) -> Result<()> {
        self.file_sync.test_backend_config(name, config_json).await
    }

    pub async fn test_mysql_config(&self, config: models::DatabaseConfig) -> Result<()> {
        self.database_sync.test_mysql_config(config).await
    }

    pub fn database_sync_target(&self) -> Result<DatabaseSyncTarget> {
        self.database_sync.target()
    }

    pub fn confirm_database_setup(
        &self,
        target: DatabaseSyncTarget,
        direction: DatabaseSetupDirection,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.enqueue(SyncRequest::DatabaseSetup(target, direction))
    }

    pub fn confirm_attachment_setup(
        &self,
        generation: u64,
        direction: WebDavSetupDirection,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        if self.configuration_generation() != generation {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let _ = tx.send(Err(SyncError::TargetChanged));
            return rx;
        }
        self.enqueue(SyncRequest::WebDavSetup(direction))
    }

    pub fn list_database_sync_conflicts(
        &self,
    ) -> Result<Vec<models::sync::SyncConflictConfirmation>> {
        self.database_sync.list_conflicts()
    }

    /// UI-002: 列出当前目标及尚未归属的恢复冲突。
    pub fn list_all_file_conflicts(
        &self,
    ) -> Result<Vec<models::file_sync::AttachmentFileConflict>> {
        self.db.list_all_file_conflicts().map_err(Into::into)
    }

    pub async fn resolve_file_conflict_keep_local(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        let _guard = self.coordinator_lock.lock().await;

        self.file_sync
            .resolve_conflict_keep_local(attachment_id, target_fingerprint, reason)
            .await?;
        let _ = self.restore_file_status_from_persistent_conflicts();
        (self.notify_data)();
        (self.notify_ui)();
        Ok(())
    }

    pub async fn resolve_file_conflict_take_remote(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<()> {
        let _guard = self.coordinator_lock.lock().await;

        self.file_sync
            .resolve_conflict_take_remote(attachment_id, target_fingerprint, reason)
            .await?;
        let _ = self.restore_file_status_from_persistent_conflicts();
        (self.notify_data)();
        (self.notify_ui)();
        Ok(())
    }

    pub async fn recheck_file_conflict(
        &self,
        attachment_id: &str,
        target_fingerprint: &str,
        reason: &str,
    ) -> Result<bool> {
        let _guard = self.coordinator_lock.lock().await;

        let resolved = self
            .file_sync
            .recheck_conflict(attachment_id, target_fingerprint, reason)
            .await?;
        let _ = self.restore_file_status_from_persistent_conflicts();
        (self.notify_data)();
        (self.notify_ui)();
        Ok(resolved)
    }

    /// STATE-002: 启动/恢复时从持久化数据库冲突重算数据库同步状态。
    pub fn restore_status_from_persistent_conflicts(&self) -> Result<DatabaseSyncStatus> {
        self.database_sync
            .restore_status_from_persistent_conflicts()
    }

    pub fn choose_remote_database_conflict(
        &self,
        expected: models::sync::SyncConflictConfirmation,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.enqueue(SyncRequest::DatabaseConflict {
            expected,
            use_remote: true,
        })
    }

    pub fn keep_local_database_conflict(
        &self,
        expected: models::sync::SyncConflictConfirmation,
    ) -> tokio::sync::oneshot::Receiver<Result<(), SyncError>> {
        self.enqueue(SyncRequest::DatabaseConflict {
            expected,
            use_remote: false,
        })
    }

    pub fn database_sync_summary(&self) -> Result<Option<DatabaseSyncSummary>> {
        self.database_sync.last_summary()
    }

    /// 开发维护入口：调用方完成用户确认后，在协调锁内原子清空本地数据。
    pub fn clear_local_database(&self) -> Result<()> {
        if self.is_sync_running() {
            anyhow::bail!(SyncError::Busy);
        }
        let _guard = self
            .coordinator_lock
            .try_lock()
            .map_err(|_| anyhow::anyhow!(SyncError::Busy))?;
        self.db.clear_local_data()?;
        {
            let mut queue = self.queue.lock().unwrap();
            queue.database_paused = true;
            queue.files_paused = true;
        }
        if let Ok(mut state) = self.sync_state.lock() {
            *state = SyncStateInner::new();
            state.database_sync_status = if self.database_sync.remote_database_enabled() {
                DatabaseSyncStatus::NeedsSetup
            } else {
                DatabaseSyncStatus::Idle
            };
            state.file_sync_status = FileSyncStatus::NeedsRecheck;
            state.refresh_composite(0, 0, 0);
        }
        (self.notify_data)();
        (self.notify_ui)();
        Ok(())
    }

    pub async fn clear_remote_database(&self) -> Result<()> {
        if self.is_sync_running() {
            anyhow::bail!(SyncError::Busy);
        }
        let _guard = self.coordinator_lock.lock().await;
        self.queue.lock().unwrap().database_paused = true;
        self.db.begin_database_setup()?;
        self.database_sync.clear_remote_data().await?;
        self.db.reset_database_sync_state_after_remote_clear()?;
        if let Ok(mut state) = self.sync_state.lock() {
            state.database_sync_status = DatabaseSyncStatus::NeedsSetup;
        }
        (self.notify_ui)();
        Ok(())
    }

    pub fn clear_local_files(&self) -> Result<()> {
        if self.is_sync_running() {
            anyhow::bail!(SyncError::Busy);
        }
        let _guard = self
            .coordinator_lock
            .try_lock()
            .map_err(|_| anyhow::anyhow!(SyncError::Busy))?;
        self.queue.lock().unwrap().files_paused = true;
        self.file_manager.trash_all()?;
        (self.notify_data)();
        (self.notify_ui)();
        Ok(())
    }

    pub async fn clear_remote_files(&self) -> Result<()> {
        if self.is_sync_running() {
            anyhow::bail!(SyncError::Busy);
        }
        let _guard = self.coordinator_lock.lock().await;
        self.queue.lock().unwrap().files_paused = true;
        self.file_sync.clear_remote_files().await?;
        if let Ok(mut state) = self.sync_state.lock() {
            state.file_sync_status = FileSyncStatus::Idle;
            state.composite.file_conflict_count = 0;
            state.composite.unrecoverable_count = 0;
            state.refresh_cached_flags();
        }
        (self.notify_data)();
        (self.notify_ui)();
        Ok(())
    }

    pub async fn prepare_attachment_for_open(
        &self,
        attachment_id: &str,
    ) -> Result<crate::sync::attachments::PreparedAttachment> {
        // Existing local bytes can be opened offline. Recovery must not race
        // a database replacement or use a target still awaiting confirmation.
        if self.db.get_attachment(attachment_id)?.is_some_and(|att| {
            !att.is_deleted
                && std::path::Path::new(&att.file_path).is_absolute()
                && std::path::Path::new(&att.file_path).is_file()
        }) {
            return self
                .file_sync
                .prepare_attachment_for_open(attachment_id)
                .await;
        }
        let _guard = self.coordinator_lock.lock().await;

        self.file_sync
            .prepare_attachment_for_open(attachment_id)
            .await
    }

    pub async fn get_attachment_sync_issue(
        &self,
        attachment_id: &str,
    ) -> Result<Option<crate::sync::attachments::AttachmentSyncIssue>> {
        self.file_sync
            .get_attachment_sync_issue(attachment_id)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SyncQueue, SyncRequest, SyncRunLog, SyncService, apply_persistent_file_conflict_overlay,
        overall_outcome,
    };
    use crate::database_sync::DatabaseSyncService;
    use crate::sync::SyncError;
    use crate::sync::attachments::{FilePreflight, FileRoundSummary, FileSyncService};
    use crate::sync::progress::{FileSyncErrorKind, FileSyncStatus, SyncStateInner};
    use database::Database;
    use file::LocalFileManager;
    use models::file_sync::FileSyncSummary;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[allow(clippy::too_many_arguments)]
    fn ready_round(
        failed: usize,
        uploaded: usize,
        downloaded: usize,
        deleted: usize,
        skipped: usize,
        waiting: usize,
        conflicts: usize,
        unknown_divergence: usize,
        pending_download: usize,
        unrecoverable_missing: usize,
    ) -> FileRoundSummary {
        FileRoundSummary {
            failure: None,
            problems: Vec::new(),
            preflight: FilePreflight::Ready {
                target_fingerprint: "flib-1".to_string(),
            },
            uploaded,
            downloaded,
            deleted,
            skipped,
            waiting,
            failed,
            conflicts,
            unknown_divergence,
            pending_download,
            unrecoverable_missing,
        }
    }

    #[test]
    fn file_status_from_round_maps_counts_to_typed_status() {
        // Ready + 无任何异常/等待 → Complete
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 1, 0, 0, 0, 0, 0, 0, 0, 0)).0,
            FileSyncStatus::Complete
        );

        // Ready + 有失败但也有成功传输 → PartialFailure
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(1, 2, 0, 0, 0, 0, 0, 0, 0, 0)).0,
            FileSyncStatus::PartialFailure
        );

        // Ready + 仅失败、无任何传输/跳过 → Error（非 Complete）
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(1, 0, 0, 0, 0, 0, 0, 0, 0, 0)).0,
            FileSyncStatus::Error(crate::sync::progress::FileSyncErrorKind::TransferFailed)
        );

        // STATE-001: failed=0 但有冲突 → NeedsAttention，绝不 Complete
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 1, 0, 0, 0, 0, 1, 0, 0, 0)).0,
            FileSyncStatus::NeedsAttention
        );
        // unknown_divergence
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 0, 0, 0, 1, 0, 0, 1, 0, 0)).0,
            FileSyncStatus::NeedsAttention
        );
        // unrecoverable_missing
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 0, 0, 0, 0, 0, 0, 0, 0, 1)).0,
            FileSyncStatus::NeedsAttention
        );
        // 冲突与失败并存 → NeedsAttention（冲突不被失败吞掉）
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(2, 1, 0, 0, 0, 0, 3, 0, 0, 0)).0,
            FileSyncStatus::NeedsAttention
        );
        // 存在待处理附件 → Waiting
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 0, 0, 0, 0, 2, 0, 0, 0, 0)).0,
            FileSyncStatus::Waiting
        );
        // 仅按需下载 pending → Waiting
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 0, 0, 0, 0, 0, 0, 0, 1, 0)).0,
            FileSyncStatus::Waiting
        );
        // skipped-only 无异常 → Complete
        assert_eq!(
            SyncService::file_status_from_round(&ready_round(0, 0, 0, 0, 5, 0, 0, 0, 0, 0)).0,
            FileSyncStatus::Complete
        );

        // STATE-002: 本轮 Complete 但存在持久化文件冲突 → NeedsAttention
        assert_eq!(
            apply_persistent_file_conflict_overlay(FileSyncStatus::Complete, 2),
            FileSyncStatus::NeedsAttention
        );
        assert_eq!(
            apply_persistent_file_conflict_overlay(FileSyncStatus::Waiting, 1),
            FileSyncStatus::NeedsAttention
        );
        assert_eq!(
            apply_persistent_file_conflict_overlay(FileSyncStatus::Complete, 0),
            FileSyncStatus::Complete
        );
        assert_eq!(
            apply_persistent_file_conflict_overlay(FileSyncStatus::NeedsRecheck, 5),
            FileSyncStatus::NeedsRecheck
        );

        // preflight 非 Ready → 直接映射目标确认/禁用状态，不覆盖为 Complete
        let disabled = FileRoundSummary {
            failure: None,
            problems: Vec::new(),
            preflight: FilePreflight::BackendDisabled,
            uploaded: 0,
            downloaded: 0,
            deleted: 0,
            skipped: 0,
            waiting: 0,
            failed: 0,
            conflicts: 0,
            unknown_divergence: 0,
            pending_download: 0,
            unrecoverable_missing: 0,
        };
        assert_eq!(
            SyncService::file_status_from_round(&disabled).0,
            FileSyncStatus::Disabled
        );
    }

    #[test]
    fn state_002_file_restore_from_persistent_conflicts() {
        let dir =
            std::env::temp_dir().join(format!("lumen-state002-file-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(Database::new(":memory:").unwrap());
        let att_id = "00000000-0000-0000-0000-000000000001";
        db.set_sync_meta("active_file_target", "flib-1").unwrap();
        db.upsert_file_conflict(&models::file_sync::AttachmentFileConflict {
            attachment_id: att_id.into(),
            target_fingerprint: "flib-1".into(),
            object_key: format!("objects/v1/{att_id}"),
            remote_version: "v1".into(),
            local_sha256: "h".into(),
            reason: "file_conflict".into(),
            created_at: 1,
        })
        .unwrap();
        let file_manager = LocalFileManager::new(&dir).unwrap();
        let notify_ui: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let notify_data: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let notify_download_started: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let file_sync = FileSyncService::new(
            db.clone(),
            file_manager.clone(),
            Box::new(file::noop::NoopBackend),
            notify_ui.clone(),
            notify_download_started,
        );
        let sync_state = Arc::new(std::sync::Mutex::new(SyncStateInner::new()));
        let database_sync = DatabaseSyncService::new(
            db.clone(),
            Arc::new(database::MySqlManager::new(models::DatabaseConfig {
                use_remote: false,
                host: "unconfigured.invalid".into(),
                port: 3306,
                database: "lumen".into(),
                username: "".into(),
                password: "".into(),
                use_ssl: false,
            })),
            Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
            Arc::new(|| {}),
            Arc::new(|| {}),
        );
        let (sync_trigger, _rx) = tokio::sync::mpsc::channel(1);
        let service = SyncService {
            db: db.clone(),
            file_manager,
            file_sync: Arc::new(file_sync),
            database_sync: Arc::new(database_sync),
            sync_trigger,
            coordinator_lock: Arc::new(tokio::sync::Mutex::new(())),
            queue: Arc::new(std::sync::Mutex::new(SyncQueue::default())),
            sync_state: sync_state.clone(),
            notify_ui,
            notify_data,
            #[cfg(test)]
            summary_persist_override: None,
        };
        let restored = service
            .restore_file_status_from_persistent_conflicts()
            .unwrap();
        assert_eq!(restored, FileSyncStatus::NeedsAttention);
        assert_eq!(
            sync_state.lock().unwrap().file_sync_status,
            FileSyncStatus::NeedsAttention
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_log_uses_a_short_id_shared_by_all_events() {
        let log = SyncRunLog::new();
        assert_eq!(log.run_id.len(), 8);
        assert!(log.run_id.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(log.run_id, log.run_id.clone());
    }

    // ---------- 测试构造辅助 ----------

    struct TestNotifyCounter(Arc<AtomicUsize>);

    impl TestNotifyCounter {
        fn new() -> (Self, Arc<dyn Fn() + Send + Sync>) {
            let counter = Arc::new(AtomicUsize::new(0));
            let callback = {
                let counter = counter.clone();
                Arc::new(move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                }) as Arc<dyn Fn() + Send + Sync>
            };
            (Self(counter), callback)
        }

        fn count(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-engine-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 直接构造协调器（测试模块可访问私有字段）；noop 后端保证不触网。
    fn test_sync_service(
        db: Arc<Database>,
        attachments_dir: &Path,
        notify: Arc<dyn Fn() + Send + Sync>,
    ) -> SyncService {
        db.set_sync_meta("active_file_target", "flib-1").unwrap();
        let file_manager = LocalFileManager::new(attachments_dir).unwrap();
        let backend = file::create_backend("noop", "");
        let notify_download_started: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let file_sync = FileSyncService::new(
            db.clone(),
            file_manager.clone(),
            backend,
            notify.clone(),
            notify_download_started,
        );
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        SyncService {
            db: db.clone(),
            file_manager,
            file_sync: Arc::new(file_sync),
            database_sync: Arc::new(DatabaseSyncService::new(
                db.clone(),
                Arc::new(database::MySqlManager::new(models::DatabaseConfig {
                    use_remote: false,
                    host: "unconfigured.invalid".into(),
                    port: 3306,
                    database: "lumen".into(),
                    username: "".into(),
                    password: "".into(),
                    use_ssl: false,
                })),
                Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
                Arc::new(|| {}),
                Arc::new(|| {}),
            )),
            sync_trigger: tx,
            coordinator_lock: Arc::new(tokio::sync::Mutex::new(())),
            queue: Arc::new(std::sync::Mutex::new(SyncQueue::default())),
            sync_state: Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
            notify_ui: notify.clone(),
            notify_data: notify,
            summary_persist_override: None,
        }
    }

    #[tokio::test]
    async fn config_update_returns_busy_through_its_receiver() {
        let dir = unique_temp_dir("config-busy");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_sync_service(db, &dir, Arc::new(|| {}));
        service.queue.lock().unwrap().configuration_pending = true;
        let config = crate::config::default_app_config();
        let result = service
            .queue_config_update(&config, "noop", "", false, None, None)
            .await
            .unwrap();
        assert_eq!(result, Err(SyncError::Busy));
        assert!(service.configuration_pending());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn database_change_does_not_enqueue_attachment_round() {
        let dir = unique_temp_dir("database-only-trigger");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        db.set_webdav_setup_pending(false).unwrap();
        service.queue.lock().unwrap().worker_running = true;
        service.request_automatic_database_sync();
        assert!(service.queue.lock().unwrap().requests.is_empty());
        service.request_automatic_sync();
        assert!(matches!(
            service
                .queue
                .lock()
                .unwrap()
                .requests
                .front()
                .map(|request| &request.operation),
            Some(SyncRequest::Attachments)
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn missing_badge_survives_restart_and_clears_after_next_round() {
        let dir = unique_temp_dir("missing-badge");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        let round = ready_round(0, 0, 0, 0, 0, 0, 0, 0, 0, 3);
        service
            .finalize_round_status(&SyncRunLog::new(), &round)
            .await;
        let restarted = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        assert_eq!(
            restarted
                .restore_file_status_from_persistent_conflicts()
                .unwrap(),
            FileSyncStatus::NeedsAttention
        );
        assert_eq!(
            restarted
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            3
        );
        let id = uuid::Uuid::new_v4().to_string();
        db.upsert_file_conflict(&models::file_sync::AttachmentFileConflict {
            attachment_id: id.clone(),
            target_fingerprint: "flib-1".into(),
            object_key: format!("objects/v1/{id}"),
            remote_version: "v1".into(),
            local_sha256: "hash".into(),
            reason: "file_conflict".into(),
            created_at: 1,
        })
        .unwrap();
        {
            let mut state = restarted.sync_state.lock().unwrap();
            state.composite.database_conflict_count = 2;
        }
        restarted
            .restore_file_status_from_persistent_conflicts()
            .unwrap();
        {
            let state = restarted.sync_state.lock().unwrap();
            assert_eq!(
                state.composite.database_conflict_count
                    + state.composite.file_conflict_count
                    + state.composite.unrecoverable_count,
                6
            );
        }
        restarted
            .finalize_round_status(
                &SyncRunLog::new(),
                &ready_round(0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            )
            .await;
        assert_eq!(
            restarted
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            0
        );
    }

    #[tokio::test]
    async fn missing_badge_restore_respects_target_pending_and_read_errors() {
        let dir = unique_temp_dir("missing-target");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        service
            .sync_state
            .lock()
            .unwrap()
            .composite
            .unrecoverable_count = 9;
        service
            .restore_file_status_from_persistent_conflicts()
            .unwrap();
        assert_eq!(
            service
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            0
        );
        service
            .finalize_round_status(
                &SyncRunLog::new(),
                &ready_round(0, 0, 0, 0, 0, 0, 0, 0, 0, 3),
            )
            .await;
        db.set_sync_meta("active_file_target", "other-target")
            .unwrap();
        service
            .restore_file_status_from_persistent_conflicts()
            .unwrap();
        assert_eq!(
            service
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            0
        );
        db.set_sync_meta("active_file_target", "flib-1").unwrap();
        service
            .file_sync
            .swap_backend(file::create_backend(
                "webdav",
                &serde_json::to_string(&file::types::WebDavConfig {
                    enabled: true,
                    endpoint: "https://unconfigured.invalid".into(),
                    username: String::new(),
                    password: String::new(),
                    remote_path: "Lumen".into(),
                })
                .unwrap(),
            ))
            .await;
        db.set_webdav_setup_pending(true).unwrap();
        assert_eq!(
            service
                .restore_file_status_from_persistent_conflicts()
                .unwrap(),
            FileSyncStatus::InitializationRequired
        );
        assert_eq!(
            service
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            0
        );
        db.set_webdav_setup_pending(false).unwrap();
        service
            .restore_file_status_from_persistent_conflicts()
            .unwrap();
        assert_eq!(
            service
                .sync_state
                .lock()
                .unwrap()
                .composite
                .unrecoverable_count,
            3
        );
        db.set_sync_meta("file_sync_last_summary", "{broken")
            .unwrap();
        assert!(
            service
                .restore_file_status_from_persistent_conflicts()
                .is_err()
        );
        let state = service.sync_state.lock().unwrap();
        assert_eq!(state.composite.unrecoverable_count, 3);
        assert_eq!(
            state.file_sync_status,
            FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed)
        );
    }

    #[tokio::test]
    async fn state_read_failure_preserves_previous_summary_and_known_counts() {
        let dir = unique_temp_dir("state-read-fail");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        let db = Arc::new(Database::new(&path).unwrap());
        let (counter, notify) = TestNotifyCounter::new();
        let service = test_sync_service(db.clone(), &dir, notify);
        let round = ready_round(0, 1, 0, 0, 0, 0, 0, 0, 0, 0);
        service
            .finalize_round_status(&SyncRunLog::new(), &round)
            .await;
        let previous = db.get_file_sync_summary().unwrap().unwrap();
        {
            let mut state = service.sync_state.lock().unwrap();
            state.composite.file_conflict_count = 3;
            state.composite.database_conflict_count = 2;
        }
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE file_sync_conflicts")
            .unwrap();
        assert_eq!(
            service
                .finalize_round_status(&SyncRunLog::new(), &round)
                .await,
            FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed)
        );
        let saved = db.get_file_sync_summary().unwrap().unwrap();
        assert_eq!(saved.run_id, previous.run_id);
        assert_eq!(saved.updated_at, previous.updated_at);
        assert!(
            service
                .restore_file_status_from_persistent_conflicts()
                .is_err()
        );
        let state = service.sync_state.lock().unwrap();
        assert_eq!(state.composite.file_conflict_count, 3);
        assert_eq!(state.composite.database_conflict_count, 2);
        assert_eq!(
            state.composite.last_error_category,
            Some("state_read_failed")
        );
        assert!(counter.count() > 0);
    }

    #[test]
    fn restoration_distinguishes_missing_and_corrupt_file_history() {
        let dir = unique_temp_dir("file-restore");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        assert_eq!(
            service
                .restore_file_status_from_persistent_conflicts()
                .unwrap(),
            FileSyncStatus::Idle
        );
        db.set_sync_meta("file_sync_last_summary", "{invalid")
            .unwrap();
        assert!(
            service
                .restore_file_status_from_persistent_conflicts()
                .is_err()
        );
        assert_eq!(
            service.sync_state.lock().unwrap().file_sync_status,
            FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed)
        );
    }

    #[tokio::test]
    async fn failed_file_round_persists_reason_and_restores_failure() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let dir = unique_temp_dir("failure-diagnostic");
        let service = test_sync_service(db.clone(), &dir, Arc::new(|| {}));
        let round = FileRoundSummary {
            failure: Some(super::super::error::failure(
                "download",
                &anyhow::anyhow!("HTTP 401 token=secret"),
            )),
            ..ready_round(1, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        };
        let log = SyncRunLog::new();
        assert_eq!(
            service.finalize_round_status(&log, &round).await,
            FileSyncStatus::Error(FileSyncErrorKind::TransferFailed)
        );
        let view = service.file_sync_summary().unwrap().unwrap();
        assert_eq!(view.run_id, log.run_id);
        assert_eq!(view.failure.unwrap().category, "authentication");
        assert_eq!(
            service
                .restore_file_status_from_persistent_conflicts()
                .unwrap(),
            FileSyncStatus::Error(FileSyncErrorKind::TransferFailed)
        );
        // 旧摘要没有新字段，仍能正常读取。
        let mut old = serde_json::to_value(db.get_file_sync_summary().unwrap().unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("failure");
        let old: FileSyncSummary = serde_json::from_value(old).unwrap();
        assert!(old.failure.is_none());
    }

    #[tokio::test]
    async fn failed_attachment_request_does_not_return_success() {
        let dir = unique_temp_dir("request-failure");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        let db = Arc::new(Database::new(&path).unwrap());
        let service = test_sync_service(db, &dir, Arc::new(|| {}));
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE file_sync_conflicts")
            .unwrap();
        let guard = service.coordinator_lock.lock().await;
        let error = service.run_attachment_round(&guard).await.unwrap_err();
        assert_eq!(SyncError::from_error(&error), SyncError::FileSyncIncomplete);
        assert_eq!(
            service.sync_state.lock().unwrap().file_sync_status,
            FileSyncStatus::Error(FileSyncErrorKind::StateReadFailed)
        );
    }

    // ---------- A：Summary 持久化失败降级 ----------

    #[tokio::test]
    async fn summary_persist_success_keeps_round_terminal_status_and_notifies() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let dir = unique_temp_dir("persist-ok");
        let (counter, notify) = TestNotifyCounter::new();
        let service = test_sync_service(db.clone(), &dir, notify);
        let run_log = SyncRunLog::new();
        let round = ready_round(0, 1, 2, 0, 0, 0, 0, 0, 0, 0);

        let status = service.finalize_round_status(&run_log, &round).await;

        assert_eq!(status, FileSyncStatus::Complete);
        // 内存终态已写入且 UI 已收到通知（成功路径同样通知）
        let state = service.sync_state.lock().unwrap();
        assert_eq!(state.file_sync_status, FileSyncStatus::Complete);
        drop(state);
        assert!(counter.count() >= 1);
        // 持久化记录可被只读接口读回
        let view = service.file_sync_summary().unwrap().unwrap();
        assert_eq!(view.state, FileSyncStatus::Complete);
        assert_eq!(view.uploaded, 1);
        assert_eq!(view.downloaded, 2);
        assert_eq!(view.failures, 0);
    }

    #[tokio::test]
    async fn summary_persist_failure_forces_summary_persist_failed_and_notifies() {
        let dir = unique_temp_dir("persist-fail");
        let db = Arc::new(Database::new(":memory:").unwrap());
        let (counter, notify) = TestNotifyCounter::new();
        let mut service = test_sync_service(db.clone(), &dir, notify);
        // 确定性注入持久化失败（测试专用 override，不依赖平台文件权限）
        service.summary_persist_override = Some(Arc::new(|_summary| {
            Err(anyhow::anyhow!("simulated summary persist failure"))
        }));
        let run_log = SyncRunLog::new();
        let round = ready_round(0, 3, 0, 0, 0, 0, 0, 0, 0, 0);

        let status = service.finalize_round_status(&run_log, &round).await;

        // 文件轮次本身零失败（本应 Complete），持久化失败必须降级为 SummaryPersistFailed
        assert_eq!(
            status,
            FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed)
        );
        // 内存终态写入 + UI 通知（不得静默）
        let state = service.sync_state.lock().unwrap();
        assert_eq!(
            state.file_sync_status,
            FileSyncStatus::Error(FileSyncErrorKind::SummaryPersistFailed)
        );
        drop(state);
        assert!(counter.count() >= 1);
    }

    // ---------- B：锁冲突可观测 ----------

    // ---------- C：只读摘要接口 ----------

    #[tokio::test]
    async fn file_sync_summary_returns_none_when_missing_and_err_when_corrupt() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let dir = unique_temp_dir("summary-view");
        let (_counter, notify) = TestNotifyCounter::new();
        let service = test_sync_service(db.clone(), &dir, notify);

        // 无记录：Ok(None)，不得伪造成功
        assert!(service.file_sync_summary().unwrap().is_none());

        // 损坏记录：Err，不得降级为 Complete
        let corrupt = FileSyncSummary {
            failure: None,
            problems: Vec::new(),
            uploaded: 0,
            downloaded: 0,
            deleted: 0,
            skipped: 0,
            waiting: 0,
            pending_download: 0,
            unrecoverable_missing: 0,
            conflicts: 0,
            unknown_divergence: 0,
            failures: 0,
            state: "bogus-state".to_string(),
            reason: None,
            run_id: "run-corrupt".to_string(),
            target_fingerprint: None,
            updated_at: 0,
        };
        db.set_file_sync_summary(&corrupt).unwrap();
        let result = service.file_sync_summary();
        assert!(result.is_err(), "损坏记录必须报错，不得静默降级");
        let message = result.unwrap_err().to_string();
        assert!(message.contains("状态类别"), "错误需说明状态类别无法识别");
    }

    // ---------- D：日志阶段与 run_id ----------

    #[test]
    fn failed_run_logs_full_redacted_cause_before_generic_ui_mapping() {
        let (log, recorder) = SyncRunLog::with_recorder();
        let error = anyhow::anyhow!("HTTP 502 upstream unavailable password=hidden-secret")
            .context("file operation=list_objects backend=webdav");
        log.event("file", "failed", &super::error_details(&error));
        let entries = recorder.lock().unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].contains(&format!("run={}", log.run_id)));
        for detail in [
            "stage=file",
            "event=failed",
            "operation=list_objects",
            "HTTP 502",
            "error_category=unknown",
        ] {
            assert!(entries[0].contains(detail), "{}", entries[0]);
        }
        assert!(!entries[0].contains("hidden-secret"));
        assert_eq!(
            SyncError::from_error(&anyhow::anyhow!(SyncError::FileSyncIncomplete)),
            SyncError::FileSyncIncomplete
        );
    }

    #[test]
    fn run_log_events_share_run_id_across_attachment_stages() {
        let (log, recorder) = SyncRunLog::with_recorder();
        log.event("file", "complete", "uploaded=1 failed=0");
        log.event("summary_persist", "failed", "error_category=read_only");
        log.event("overall", "failed", "file_state=error");

        let entries = recorder.lock().unwrap().clone();
        assert_eq!(entries.len(), 3);
        let stages: Vec<&str> = entries
            .iter()
            .filter_map(|line| {
                let start = line.find("stage=")? + "stage=".len();
                let rest = &line[start..];
                Some(rest.split(']').next().unwrap())
            })
            .collect();
        assert_eq!(stages, vec!["file", "summary_persist", "overall"]);
        // 同一 run_id 贯穿全部阶段
        for line in &entries {
            assert!(line.contains(&format!("[run={}]", log.run_id)));
        }
        // 脱敏：事件行不得携带 ID/路径/密钥类字段
        for line in &entries {
            for banned in [
                "attachment_id=",
                "object_key=",
                "sha256=",
                "etag=",
                "token=",
                "password=",
                "target_fingerprint=",
                "database_library_id=",
                "/",
            ] {
                assert!(!line.contains(banned), "日志行泄漏敏感内容: {line}");
            }
        }
    }

    #[test]
    fn overall_outcome_matches_typed_status() {
        assert_eq!(overall_outcome(&FileSyncStatus::Complete), "complete");
        assert_eq!(
            overall_outcome(&FileSyncStatus::PartialFailure),
            "partial_failure"
        );
        assert_eq!(
            overall_outcome(&FileSyncStatus::NeedsAttention),
            "needs_attention"
        );
        assert_eq!(overall_outcome(&FileSyncStatus::Waiting), "waiting");
        assert_eq!(
            overall_outcome(&FileSyncStatus::Error(FileSyncErrorKind::TransferFailed)),
            "failed"
        );
        assert_eq!(
            overall_outcome(&FileSyncStatus::Error(
                FileSyncErrorKind::SummaryPersistFailed
            )),
            "failed"
        );
        // 阻断/禁用状态必须单列，不得记为 complete
        assert_eq!(overall_outcome(&FileSyncStatus::Disabled), "disabled");
        assert_eq!(
            overall_outcome(&FileSyncStatus::NeedsRecheck),
            "needs_recheck"
        );
        assert_eq!(
            overall_outcome(&FileSyncStatus::InitializationRequired),
            "initialization_required"
        );
        assert_eq!(
            overall_outcome(&FileSyncStatus::NeedsRecheck),
            "needs_recheck"
        );
        // 终态不应出现的 Idle/Syncing 也不得记为 complete
        assert_eq!(
            overall_outcome(&FileSyncStatus::Idle),
            "unexpected_terminal_state"
        );
        assert_eq!(
            overall_outcome(&FileSyncStatus::Syncing),
            "unexpected_terminal_state"
        );
    }
}
