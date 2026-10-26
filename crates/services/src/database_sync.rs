//! 数据库同步：用户选择首次覆盖方向，之后按记录版本增量同步。

#[cfg(test)]
mod acceptance;
mod conflict;
mod validation;

use crate::sync::SyncError;
use crate::sync::diagnostics::{error_details, error_message};
use crate::sync::error::failure;
use crate::sync::progress::{DatabaseSyncStatus, SyncStateInner};
use anyhow::Result;
use conflict::{UploadOne, apply_upload_outcome, decide_download};
use database::{Database, LocalDirtyRecord, MySqlManager};
use log::warn;
use models::sync::{DatabaseSyncSummary, RemoteRecord, SyncEntityType};
use sha2::{Digest, Sha256};
use std::{future::Future, sync::Arc, time::Instant};
use tokio::time::{Duration, interval};

fn clear_upload_local_fields(record: &mut RemoteRecord) {
    if record.entity_type == SyncEntityType::Attachment {
        record.payload["file_path"] = serde_json::Value::String(String::new());
        record.payload["etag"] = serde_json::Value::Null;
        record.payload["hash"] = serde_json::Value::Null;
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SyncLogContext {
    run_id: String,
    started_at: Instant,
}

impl SyncLogContext {
    pub(crate) fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            started_at: Instant::now(),
        }
    }

    fn event(&self, stage: &str, event: &str, fields: &str) {
        let elapsed_ms = self.started_at.elapsed().as_millis();
        if fields.is_empty() {
            log::log!(
                if event == "failed" {
                    log::Level::Error
                } else {
                    log::Level::Info
                },
                "[Sync][run={}][stage={stage}] event={event} elapsed_ms={elapsed_ms}",
                self.run_id
            );
        } else {
            log::log!(
                if event == "failed" {
                    log::Level::Error
                } else {
                    log::Level::Info
                },
                "[Sync][run={}][stage={stage}] event={event} elapsed_ms={elapsed_ms} {fields}",
                self.run_id
            );
        }
    }

    fn slow(&self, stage: &str, fields: &str) {
        let elapsed_ms = self.started_at.elapsed().as_millis();
        warn!(
            "[Sync][run={}][stage={stage}] event=slow elapsed_ms={elapsed_ms} {fields}",
            self.run_id
        );
    }
}

fn should_log_upload_progress(completed: usize, elapsed: Duration) -> bool {
    completed > 0 && (completed % 50 == 0 || elapsed >= Duration::from_secs(10))
}

async fn observe_stage<T, F, Fut>(
    context: &SyncLogContext,
    stage: &str,
    fields: impl Fn() -> String,
    future: F,
) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    context.event(stage, "start", &fields());
    let started = Instant::now();
    let mut future = std::pin::pin!(future());
    let mut ticker = interval(Duration::from_secs(30));
    ticker.tick().await;
    loop {
        tokio::select! {
            result = &mut future => {
                match &result {
                    Ok(_) => context.event(stage, "complete", &fields()),
                    Err(error) => {
                        let details = error_details(error);
                        context.event(
                            stage,
                            "failed",
                            &format!("{} operation={stage} {details}", fields()),
                        );
                    }
                }
                return result;
            }
            _ = ticker.tick() => {
                if started.elapsed() >= Duration::from_secs(30) {
                    context.slow(stage, &fields());
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DownloadResult {
    Applied {
        records: usize,
        conflicts: usize,
        version_regressions: usize,
    },
    SetupRequired,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UploadResult {
    pub failure: Option<models::sync::SyncFailure>,
    pub uploaded: usize,
    pub superseded: usize,
    pub conflicts: usize,
    pub failures: usize,
    pub complete: bool,
}

#[derive(Default)]
struct UploadProgress {
    total: usize,
    completed: usize,
    uploaded: usize,
    conflicts: usize,
    superseded: usize,
    failures: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseSetupDirection {
    UseLocal,
    UseRemote,
}

/// Bound to the displayed target so a stale dialog cannot overwrite another server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabaseSyncTarget {
    pub fingerprint: String,
    pub label: String,
}

impl DatabaseSyncTarget {
    pub fn for_config(config: &models::DatabaseConfig) -> Self {
        Self {
            fingerprint: remote_fingerprint(config),
            label: format!("{}:{}/{}", config.host, config.port, config.database),
        }
    }
}

fn remote_fingerprint(config: &models::DatabaseConfig) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!(
        "{}\0{}\0{}",
        config.host.trim().to_lowercase(),
        config.port,
        config.database
    ));
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) struct DatabaseSyncService {
    db: Arc<Database>,
    mysql: Arc<MySqlManager>,
    sync_state: Arc<std::sync::Mutex<SyncStateInner>>,
    notify_ui: Arc<dyn Fn() + Send + Sync>,
    notify_data: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DatabaseSyncRunResult {
    pub run_id: String,
    pub failure: Option<models::sync::SyncFailure>,
    pub download: Option<DownloadResult>,
    pub upload: Option<UploadResult>,
    pub setup_required: bool,
    pub failures: usize,
    pub remote_missing: bool,
}

impl std::fmt::Debug for DatabaseSyncService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabaseSyncService")
            .field("db", &self.db)
            .field("mysql", &self.mysql.get_config().use_remote)
            .finish()
    }
}

impl DatabaseSyncService {
    pub(crate) fn new(
        db: Arc<Database>,
        mysql: Arc<MySqlManager>,
        sync_state: Arc<std::sync::Mutex<SyncStateInner>>,
        notify_ui: Arc<dyn Fn() + Send + Sync>,
        notify_data: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            db,
            mysql,
            sync_state,
            notify_ui,
            notify_data,
        }
    }

    fn notify_data_and_ui(&self) {
        (self.notify_data)();
        (self.notify_ui)();
    }

    fn set_status(&self, status: DatabaseSyncStatus) {
        if let Ok(mut state) = self.sync_state.lock() {
            let changed = state.database_sync_status != status;
            state.database_sync_status = status;
            state.refresh_cached_flags();
            drop(state);
            if changed {
                (self.notify_ui)();
            }
        }
    }

    pub(crate) fn update_config(&self, config: &models::config::AppConfig) {
        if self.mysql.update_config(config.database.clone()) {
            let mysql = self.mysql.clone();
            crate::runtime::RUNTIME.spawn(async move {
                if let Err(error) = mysql.disconnect_retired_pools().await {
                    log::error!(
                        "MySQL: failed to disconnect retired pools: {}",
                        error_details(&error)
                    );
                }
            });
        }
    }

    pub(crate) async fn test_mysql_config(&self, config: models::DatabaseConfig) -> Result<()> {
        MySqlManager::new(config).test_connection().await
    }

    pub(crate) async fn clear_remote_data(&self) -> Result<()> {
        let mysql = &self.mysql;
        mysql.clear_all_data().await
    }

    /// 远端数据库是否启用。
    pub(crate) fn remote_database_enabled(&self) -> bool {
        self.mysql.get_config().use_remote
    }

    pub(crate) async fn run_with_context(&self, run_id: &str) -> Result<DatabaseSyncRunResult> {
        let context = SyncLogContext::new(run_id);
        let mysql = &self.mysql;
        if !mysql.get_config().use_remote {
            self.save_summary(DatabaseSyncSummary {
                run_id: run_id.to_owned(),
                complete: true,
                setup_error: Some("Disabled".into()),
                updated_at: chrono::Utc::now().timestamp(),
                ..Default::default()
            })?;
            self.set_status(DatabaseSyncStatus::Idle);
            return Ok(DatabaseSyncRunResult::default());
        }
        self.set_status(DatabaseSyncStatus::Syncing);
        let mut result = DatabaseSyncRunResult {
            run_id: run_id.to_owned(),
            ..Default::default()
        };
        let needs_setup = match self.needs_setup() {
            Ok(pending) => pending,
            Err(error) => {
                log::error!(
                    "Database sync setup state read failed: {}",
                    error_details(&error)
                );
                self.set_status(DatabaseSyncStatus::Error(error.to_string()));
                return Err(error);
            }
        };
        if needs_setup {
            result.setup_required = true;
        } else {
            match self.download_from_remote(&context).await {
                Ok(value) => result.download = Some(value),
                Err(error) => {
                    context.event(
                        "remote_download",
                        "failed",
                        &format!("operation=download_round {}", error_details(&error)),
                    );
                    result.failure = Some(failure("download", &error));
                    result.remote_missing =
                        SyncError::from_error(&error) == SyncError::RemoteRecordMissing;
                    result.failures += 1;
                }
            }
            if result.failures == 0 {
                match self.upload_to_remote(&context).await {
                    Ok(value) => {
                        result.failures += value.failures;
                        result.upload = Some(value);
                    }
                    Err(error) => {
                        context.event(
                            "remote_upload",
                            "failed",
                            &format!("operation=upload_round {}", error_details(&error)),
                        );
                        result.failure = Some(failure("upload", &error));
                        result.failures += 1;
                    }
                }
            }
        }
        // 先校验并保存摘要，读取失败不能发布成功状态。
        let persistent = match self.persist_round_summary(&result) {
            Ok(count) => count,
            Err(error) => {
                log::error!(
                    "Database sync finalization failed: {}",
                    error_details(&error)
                );
                self.set_status(DatabaseSyncStatus::Error(error.to_string()));
                return Err(error);
            }
        };
        self.set_status(apply_persistent_db_conflict_overlay(
            status_for_run(&result),
            persistent,
        ));
        Ok(result)
    }

    /// STATE-002: 应用启动/恢复时从持久化冲突重算数据库同步状态。
    pub(crate) fn restore_status_from_persistent_conflicts(&self) -> Result<DatabaseSyncStatus> {
        let restored = (|| -> Result<DatabaseSyncStatus> {
            if self.remote_database_enabled() && self.needs_setup()? {
                return Ok(DatabaseSyncStatus::NeedsSetup);
            }
            let persistent = self.db.list_sync_conflicts()?.len();
            let base = match self.last_summary()? {
                Some(summary) if !summary.complete && summary.failures > 0 => {
                    DatabaseSyncStatus::PartialFailure
                }
                Some(summary) if summary.version_regressions > 0 => {
                    DatabaseSyncStatus::RemoteVersionRegression
                }
                Some(summary) if summary.superseded > 0 => DatabaseSyncStatus::PendingLocalChanges,
                _ => DatabaseSyncStatus::Idle,
            };
            if let Ok(mut state) = self.sync_state.lock() {
                state.composite.database_conflict_count = persistent;
            }
            Ok(apply_persistent_db_conflict_overlay(base, persistent))
        })();
        match &restored {
            Ok(status) => self.set_status(status.clone()),
            Err(error) => {
                log::error!(
                    "Database sync state restoration failed: {}",
                    error_details(error)
                );
                self.set_status(DatabaseSyncStatus::Error(error.to_string()));
            }
        }
        restored
    }

    pub(crate) fn target(&self) -> Result<DatabaseSyncTarget> {
        Ok(DatabaseSyncTarget::for_config(&self.mysql.get_config()))
    }

    pub(crate) fn needs_setup(&self) -> Result<bool> {
        let local = self.db.get_local_sync_state()?;
        Ok(local.setup_pending
            || local.target.as_deref() != Some(self.target()?.fingerprint.as_str()))
    }

    /// Only entered from a direction button in the confirmation dialog.
    /// A failure leaves the persistent pending flag set; no automatic reset retry.
    pub(crate) async fn confirm_setup(
        &self,
        target: &DatabaseSyncTarget,
        direction: DatabaseSetupDirection,
    ) -> Result<()> {
        if &self.target()? != target {
            anyhow::bail!(SyncError::TargetChanged);
        }
        let mysql = &self.mysql;
        if !mysql.get_config().use_remote {
            anyhow::bail!(SyncError::BackendUnavailable);
        }
        let context = SyncLogContext::new(format!("setup-{}", uuid::Uuid::new_v4().simple()));
        let direction_name = match direction {
            DatabaseSetupDirection::UseLocal => "use_local",
            DatabaseSetupDirection::UseRemote => "use_remote",
        };
        context.event(
            "database_setup",
            "start",
            &format!("direction={direction_name}"),
        );
        let revision = self.db.begin_database_setup()?;
        self.set_status(DatabaseSyncStatus::Syncing);
        let mut phase = "read_local_snapshot";
        let result = async {
            match direction {
                DatabaseSetupDirection::UseLocal => {
                    context.event(phase, "start", "");
                    let mut records = self.db.read_sync_snapshot()?;
                    validation::validate_snapshot(&records)?;
                    for record in &mut records {
                        clear_upload_local_fields(record);
                    }
                    context.event(phase, "complete", &format!("rows={}", records.len()));
                    phase = "ensure_remote_database";
                    context.event(phase, "start", "");
                    mysql.ensure_database().await?;
                    phase = "ensure_remote_tables";
                    context.event(phase, "start", "");
                    mysql.ensure_remote_tables().await?;
                    phase = "replace_remote_snapshot";
                    context.event(phase, "start", "");
                    mysql.replace_sync_snapshot(&records).await?;
                    phase = "confirm_local_snapshot";
                    context.event(phase, "start", "");
                    self.db
                        .confirm_remote_replacement(&records, &target.fingerprint)?;
                }
                DatabaseSetupDirection::UseRemote => {
                    phase = "read_remote_snapshot";
                    context.event(phase, "start", "");
                    let batch = mysql.read_sync_snapshot(Some(&context.run_id)).await?;
                    validation::validate_snapshot(&batch)?;
                    context.event(phase, "complete", &format!("rows={}", batch.len()));
                    phase = "replace_local_snapshot";
                    context.event(phase, "start", "");
                    self.db
                        .replace_from_remote(&batch, &target.fingerprint, revision)?;
                }
            }
            anyhow::Ok(())
        }
        .await;
        match &result {
            Ok(()) => context.event(
                "database_setup",
                "complete",
                &format!("direction={direction_name}"),
            ),
            Err(error) => context.event(
                "database_setup",
                "failed",
                &format!("operation={phase} {}", error_details(error)),
            ),
        }
        let summary = DatabaseSyncSummary {
            run_id: context.run_id.clone(),
            failure: result.as_ref().err().map(|error| failure("setup", error)),
            failures: usize::from(result.is_err()),
            complete: result.is_ok(),
            setup_error: result.is_err().then(|| "NeedsSetup".into()),
            updated_at: chrono::Utc::now().timestamp(),
            ..Default::default()
        };
        if let Err(save_error) = self.save_summary(summary) {
            log::error!(
                "Database setup summary could not be saved: {}",
                error_details(&save_error)
            );
            if result.is_ok() {
                self.set_status(DatabaseSyncStatus::Error(save_error.to_string()));
                return Err(save_error);
            }
        }
        self.set_status(if result.is_ok() {
            DatabaseSyncStatus::Idle
        } else {
            DatabaseSyncStatus::NeedsSetup
        });
        if result.is_ok() {
            self.notify_data_and_ui();
        }
        result
    }

    /// 冲突记录暂不上传；数据库查询只提供事实，不筛选业务候选。
    fn upload_candidates(&self) -> Result<Vec<LocalDirtyRecord>> {
        let blocked: std::collections::HashSet<_> = self
            .db
            .list_sync_conflicts()?
            .into_iter()
            .map(|c| (c.entity_type, c.entity_id))
            .collect();
        let mut records = self.db.collect_dirty_records()?;
        records.retain(|record| {
            !blocked.contains(&(
                record.entity.as_str().to_string(),
                database::canonical_key(&record.key),
            ))
        });
        for record in &mut records {
            if let database::mysql::SyncEntityPayload::Attachment(attachment) = &mut record.payload
            {
                attachment.file_path.clear();
                attachment.etag = None;
                attachment.hash = None;
            }
        }
        Ok(records)
    }

    async fn upload_to_remote(&self, context: &SyncLogContext) -> Result<UploadResult> {
        if self.needs_setup()? {
            anyhow::bail!(SyncError::SetupRequired);
        }
        let records = observe_stage(context, "collect_dirty_records", String::new, || async {
            self.upload_candidates()
        })
        .await?;
        let progress = Arc::new(std::sync::Mutex::new(UploadProgress {
            total: records.len(),
            ..Default::default()
        }));
        let progress_for_log = progress.clone();
        observe_stage(
            context,
            "remote_upload",
            move || {
                let progress = progress_for_log.lock().unwrap();
                format!(
                    "total={} completed={} uploaded={} conflicts={} failures={}",
                    progress.total,
                    progress.completed,
                    progress.uploaded,
                    progress.conflicts,
                    progress.failures
                )
            },
            || async {
                self.upload_dirty_records(&self.mysql, records, context, progress)
                    .await
            },
        )
        .await
    }

    async fn upload_dirty_records(
        &self,
        mysql: &MySqlManager,
        records: Vec<LocalDirtyRecord>,
        context: &SyncLogContext,
        progress: Arc<std::sync::Mutex<UploadProgress>>,
    ) -> Result<UploadResult> {
        let mut result = UploadResult {
            complete: true,
            ..Default::default()
        };
        let mut last_progress = Instant::now();
        for record in records {
            let entity_type = record.entity.as_str();
            let entity_key = error_message(models::sync::canonical_key(&record.key));
            match self.upload_one(mysql, record, context).await {
                Ok(UploadOne::Uploaded) => result.uploaded += 1,
                Ok(UploadOne::Superseded) => {
                    result.superseded += 1;
                    result.complete = false;
                }
                Ok(UploadOne::Conflict) => result.conflicts += 1,
                Err(error) => {
                    context.event(
                        "remote_upload",
                        "failed",
                        &format!(
                            "operation=upload_one entity_type={entity_type} entity_key={entity_key} {}",
                            error_details(&error)
                        ),
                    );
                    result
                        .failure
                        .get_or_insert_with(|| failure("upload", &error));
                    result.failures += 1;
                    result.complete = false;
                }
            }
            let mut current = progress.lock().unwrap();
            current.completed += 1;
            current.uploaded = result.uploaded;
            current.conflicts = result.conflicts;
            current.superseded = result.superseded;
            current.failures = result.failures;
            let should_log = should_log_upload_progress(current.completed, last_progress.elapsed());
            let completed = current.completed;
            drop(current);
            if should_log {
                context.event(
                    "remote_upload",
                    "progress",
                    &format!(
                        "total={} completed={} uploaded={} conflicts={} failures={}",
                        progress.lock().unwrap().total,
                        completed,
                        result.uploaded,
                        result.conflicts,
                        result.failures
                    ),
                );
                last_progress = Instant::now();
            }
        }
        Ok(result)
    }

    async fn upload_one(
        &self,
        mysql: &MySqlManager,
        record: LocalDirtyRecord,
        context: &SyncLogContext,
    ) -> Result<UploadOne> {
        let outcome = mysql
            .write_versioned_entity(
                &record.payload,
                record.expected_remote_version,
                Some(context.run_id.as_str()),
            )
            .await?;
        apply_upload_outcome(&self.db, record, outcome)
    }

    async fn download_from_remote(&self, context: &SyncLogContext) -> Result<DownloadResult> {
        use std::collections::{HashMap, HashSet};
        if self.needs_setup()? {
            return Ok(DownloadResult::SetupRequired);
        }
        context.event("remote_download", "start", "mode=record_versions");
        // A complete remote inventory is required before considering a record absent.
        let remote = observe_stage(context, "remote_index_fetch", String::new, || async {
            self.mysql.read_sync_index(Some(&context.run_id)).await
        })
        .await?;
        for entry in &remote {
            let valid = match &entry.key {
                models::sync::SyncEntityKey::Id(id) => uuid::Uuid::parse_str(id).is_ok(),
                models::sync::SyncEntityKey::Relation { left, right } => {
                    uuid::Uuid::parse_str(left).is_ok() && uuid::Uuid::parse_str(right).is_ok()
                }
            };
            if !valid {
                anyhow::bail!(SyncError::RemoteChanged);
            }
        }
        let local = self.db.read_local_sync_index()?;
        let remote_keys: HashSet<_> = remote
            .iter()
            .map(|entry| (entry.entity_type, entry.key.clone()))
            .collect();
        if remote_keys.len() != remote.len() {
            anyhow::bail!(SyncError::RemoteChanged);
        }
        let local: HashMap<_, _> = local
            .into_iter()
            .map(|entry| ((entry.entity_type, entry.key), entry.synced_version))
            .collect();
        let missing = local
            .iter()
            .filter(|(key, state)| **state > 0 && !remote_keys.contains(key))
            .count();
        if missing > 0 {
            context.event(
                "remote_download",
                "failed",
                &format!(
                    "operation=record_reconcile reason=remote_records_missing count={missing}"
                ),
            );
            anyhow::bail!(SyncError::RemoteRecordMissing);
        }
        let candidates: Vec<_> = remote
            .into_iter()
            .filter(|entry| {
                local
                    .get(&(entry.entity_type, entry.key.clone()))
                    .is_none_or(|state| *state != entry.version)
            })
            .collect();
        context.event(
            "remote_download",
            "progress",
            &format!(
                "remote_records={} changed_records={}",
                remote_keys.len(),
                candidates.len()
            ),
        );
        let records = observe_stage(
            context,
            "remote_records_fetch",
            || format!("records={}", candidates.len()),
            || async {
                self.mysql
                    .read_sync_records(&candidates, Some(&context.run_id))
                    .await
            },
        )
        .await?;
        // Fetches may observe a newer version than the inventory. Never require exact equality.
        let requested: HashMap<_, _> = candidates
            .iter()
            .map(|entry| ((entry.entity_type, entry.key.clone()), entry.version))
            .collect();
        let mut received = HashSet::new();
        for record in &records {
            let key = (
                record.entity_type,
                record.key().ok_or(SyncError::RemoteChanged)?,
            );
            if !received.insert(key.clone())
                || requested
                    .get(&key)
                    .is_none_or(|version| record.version < *version)
            {
                anyhow::bail!(SyncError::RemoteChanged);
            }
        }
        if received.len() != requested.len() {
            anyhow::bail!(SyncError::RemoteRecordMissing);
        }
        let result = observe_stage(
            context,
            "sqlite_apply_remote_batch",
            || format!("records={}", records.len()),
            || async { self.apply_download(&records) },
        )
        .await
        .inspect_err(|error| {
            let details = error_details(error);
            context.event(
                "remote_download",
                "failed",
                &format!("operation=sqlite_apply_remote_batch {details}"),
            );
        })?;
        let (applied, conflicts) = match &result {
            DownloadResult::Applied {
                records, conflicts, ..
            } => (*records, *conflicts),
            _ => (0, 0),
        };
        context.event(
            "remote_download",
            "complete",
            &format!(
                "mode=record_versions records={} applied={applied} conflicts={conflicts}",
                records.len()
            ),
        );
        Ok(result)
    }

    pub(crate) fn list_conflicts(&self) -> Result<Vec<models::sync::SyncConflictConfirmation>> {
        Ok(self.db.list_sync_conflict_confirmations()?)
    }

    pub(crate) fn last_summary(&self) -> Result<Option<DatabaseSyncSummary>> {
        self.db.get_database_sync_summary().map_err(Into::into)
    }

    /// Accept the remote record and atomically clear the persisted conflict.
    pub(crate) fn choose_remote(
        &self,
        expected: &models::sync::SyncConflictConfirmation,
    ) -> Result<()> {
        if !self.db.resolve_sync_conflict_remote(expected)? {
            anyhow::bail!(SyncError::ConflictChanged);
        }
        self.update_conflict_status()?;
        self.notify_data_and_ui();
        Ok(())
    }

    /// Keep the local/manual result, acknowledge the remote version, and
    /// atomically clear the persisted conflict.
    pub(crate) fn keep_local_or_merged(
        &self,
        expected: &models::sync::SyncConflictConfirmation,
    ) -> Result<()> {
        if !self.db.resolve_sync_conflict_local(expected)? {
            anyhow::bail!(SyncError::ConflictChanged);
        }
        self.update_conflict_status()?;
        self.notify_data_and_ui();
        Ok(())
    }

    fn update_conflict_status(&self) -> Result<()> {
        let persistent = self.db.list_sync_conflicts()?.len();
        if let Ok(mut state) = self.sync_state.lock() {
            state.composite.database_conflict_count = persistent;
        }
        self.set_status(apply_persistent_db_conflict_overlay(
            DatabaseSyncStatus::Idle,
            persistent,
        ));
        Ok(())
    }

    fn apply_download(&self, records: &[RemoteRecord]) -> Result<DownloadResult> {
        validation::validate_rows(records)?;
        let outcome = self
            .db
            .apply_remote_download_atomically(records, decide_download)?;
        if outcome.version_regressions > 0 {
            warn!(
                "database sync download skipped remote version regressions: {}",
                outcome.version_regressions
            );
        }
        if outcome.applied > 0 {
            (self.notify_data)();
        }
        Ok(DownloadResult::Applied {
            records: outcome.applied,
            conflicts: outcome.conflicts,
            version_regressions: outcome.version_regressions,
        })
    }

    /// SUMMARY-001 + STATE-002: 聚合整轮结果并一次性持久化数据库同步摘要。
    /// 持久化冲突存在时摘要不得 complete，冲突计数不低于真源总数。
    pub(crate) fn persist_round_summary(&self, result: &DatabaseSyncRunResult) -> Result<usize> {
        let mut summary = Self::summarize_round(result);
        let persistent_db = self.db.list_sync_conflicts()?.len();
        if persistent_db > summary.conflicts {
            summary.conflicts = persistent_db;
        }
        if persistent_db > 0 {
            summary.complete = false;
        }
        self.save_summary(summary)?;
        if let Ok(mut state) = self.sync_state.lock() {
            state.composite.database_conflict_count = persistent_db;
        }
        Ok(persistent_db)
    }

    fn summarize_round(result: &DatabaseSyncRunResult) -> DatabaseSyncSummary {
        let (downloaded, download_conflicts, version_regressions, download_setup) =
            match result.download.as_ref() {
                Some(DownloadResult::Applied {
                    records,
                    conflicts,
                    version_regressions,
                }) => (*records, *conflicts, *version_regressions, None),
                Some(other) => (0, 0, 0, Some(format!("download:{other:?}"))),
                None => (0, 0, 0, None),
            };
        let upload = result.upload.clone().unwrap_or_default();
        let setup_error =
            download_setup.or_else(|| result.setup_required.then(|| "NeedsSetup".to_string()));
        let mut failures = result.failures.max(upload.failures);
        if setup_error.is_some() && failures == 0 {
            failures = 1;
        }
        let complete = failures == 0
            && upload.conflicts == 0
            && upload.superseded == 0
            && download_conflicts == 0
            && version_regressions == 0
            && setup_error.is_none();
        DatabaseSyncSummary {
            run_id: result.run_id.clone(),
            failure: result.failure.clone().or(upload.failure),
            uploaded: upload.uploaded,
            superseded: upload.superseded,
            downloaded,
            conflicts: download_conflicts + upload.conflicts,
            failures,
            remote_missing: result.remote_missing,
            version_regressions,
            complete,
            updated_at: chrono::Utc::now().timestamp(),
            setup_error,
        }
    }

    fn save_summary(&self, summary: DatabaseSyncSummary) -> Result<()> {
        self.db.set_database_sync_summary(&summary)?;
        Ok(())
    }
}

fn apply_persistent_db_conflict_overlay(
    status: DatabaseSyncStatus,
    persistent_conflicts: usize,
) -> DatabaseSyncStatus {
    if persistent_conflicts == 0 {
        return status;
    }
    match status {
        DatabaseSyncStatus::NeedsSetup | DatabaseSyncStatus::Error(_) => status,
        // 冲突真源优先于 Idle/Pending/Regression，不得被安静轮次吞掉
        _ => DatabaseSyncStatus::Conflict,
    }
}

fn status_for_run(result: &DatabaseSyncRunResult) -> DatabaseSyncStatus {
    if result.setup_required || matches!(result.download, Some(DownloadResult::SetupRequired)) {
        return DatabaseSyncStatus::NeedsSetup;
    }

    if result.failures > 0 {
        DatabaseSyncStatus::PartialFailure
    } else if result.upload.as_ref().is_some_and(|u| u.conflicts > 0)
        || result.download.as_ref().is_some_and(
            |d| matches!(d, DownloadResult::Applied { conflicts, .. } if *conflicts > 0),
        )
    {
        DatabaseSyncStatus::Conflict
    } else if result.download.as_ref().is_some_and(
        |d| matches!(d, DownloadResult::Applied { version_regressions, .. } if *version_regressions > 0),
    ) {
        DatabaseSyncStatus::RemoteVersionRegression
    } else if result.upload.as_ref().is_some_and(|u| u.superseded > 0) {
        DatabaseSyncStatus::PendingLocalChanges
    } else {
        DatabaseSyncStatus::Idle
    }
}

#[cfg(test)]
fn summarize_upload_attempts(attempts: &[Option<UploadOne>]) -> UploadResult {
    let mut result = UploadResult {
        complete: true,
        ..Default::default()
    };
    for attempt in attempts {
        match attempt {
            Some(UploadOne::Uploaded) => result.uploaded += 1,
            Some(UploadOne::Superseded) => {
                result.superseded += 1;
                result.complete = false;
            }
            Some(UploadOne::Conflict) => result.conflicts += 1,
            None => {
                result.failures += 1;
                result.complete = false;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use database::RemoteRecord;
    use database::{Database, SyncEntityKey, SyncEntityType, VersionedWriteResult};
    use models::Attachment;
    use models::sync::SyncConflict;

    #[test]
    fn upload_progress_has_a_nonduplicating_fifty_record_boundary() {
        assert!(!should_log_upload_progress(49, Duration::from_secs(0)));
        assert!(should_log_upload_progress(50, Duration::from_secs(0)));
        assert!(should_log_upload_progress(1, Duration::from_secs(10)));
    }

    fn record(id: &str, version: i64) -> RemoteRecord {
        RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version,
            payload: serde_json::json!({"id":id,"name":"remote","color":null,"is_deleted":false,"version":version,"created_at":0,"updated_at":0}),
        }
    }

    #[test]
    fn upload_applied_confirms_dirty_and_preserves_business_fields() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        let before = db
            .get_all_tags_with_counts()
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.id == tag.id)
            .unwrap()
            .0;
        let record = LocalDirtyRecord {
            entity: SyncEntityType::Tag,
            key: SyncEntityKey::Id(tag.id.clone()),
            local_generation: i64::from(before.version),
            expected_remote_version: 0,
            payload: database::SyncEntityPayload::Tag(before.clone()),
        };
        assert!(matches!(
            apply_upload_outcome(&db, record, VersionedWriteResult::Applied { version: 7 })
                .unwrap(),
            UploadOne::Uploaded
        ));
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((7, false))
        );
        let after = db
            .get_all_tags_with_counts()
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.id == tag.id)
            .unwrap()
            .0;
        assert_eq!(after.name, before.name);
        assert_eq!(after.color, before.color);
    }

    #[test]
    fn upload_conflict_preserves_dirty_and_saves_complete_remote_payload() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        let local = db
            .get_all_tags_with_counts()
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.id == tag.id)
            .unwrap()
            .0;
        let dirty = LocalDirtyRecord {
            entity: SyncEntityType::Tag,
            key: SyncEntityKey::Id(tag.id.clone()),
            local_generation: i64::from(local.version),
            expected_remote_version: 1,
            payload: database::SyncEntityPayload::Tag(local),
        };
        let remote = super::tests::record("remote-id", 9);
        assert!(matches!(
            apply_upload_outcome(
                &db,
                dirty,
                VersionedWriteResult::VersionConflict {
                    current_version: Some(9),
                    remote_record: Some(remote.clone())
                }
            )
            .unwrap(),
            UploadOne::Conflict
        ));
        assert!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap()
                .unwrap()
                .1
        );
        let conflict = db.list_sync_conflicts().unwrap().pop().unwrap();
        assert_eq!(conflict.remote_version, 9);
        assert_eq!(conflict.remote_record, remote.payload.to_string());
    }

    #[test]
    fn deleted_dirty_upload_conflict_keeps_tombstone_and_persists_conflict() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        db.delete_tag(&tag.id).unwrap();
        let local = models::Tag {
            is_deleted: true,
            is_dirty: true,
            ..tag.clone()
        };
        let outcome = apply_upload_outcome(
            &db,
            LocalDirtyRecord {
                entity: SyncEntityType::Tag,
                key: SyncEntityKey::Id(tag.id.clone()),
                local_generation: i64::from(tag.version + 1),
                expected_remote_version: 1,
                payload: database::SyncEntityPayload::Tag(local),
            },
            VersionedWriteResult::VersionConflict {
                current_version: Some(7),
                remote_record: Some(record("remote", 7)),
            },
        )
        .unwrap();
        assert!(matches!(outcome, UploadOne::Conflict));
        let service = test_service(Arc::new(db));
        let db = &service.db;
        assert!(!service
            .upload_candidates()
            .unwrap()
            .iter()
            .any(|record| matches!(&record.payload, database::SyncEntityPayload::Tag(value) if value.id == tag.id)));
        assert_eq!(db.list_sync_conflicts().unwrap().len(), 1);
        assert!(
            db.resolve_sync_conflict_local(
                &db.list_sync_conflict_confirmations()
                    .unwrap()
                    .into_iter()
                    .find(|entry| entry.conflict.entity_id == tag.id)
                    .unwrap()
            )
            .unwrap()
        );
        assert!(service
            .upload_candidates()
            .unwrap()
            .iter()
            .any(|record| matches!(&record.payload, database::SyncEntityPayload::Tag(value) if value.id == tag.id)));
    }

    #[test]
    fn upload_failure_summary_continues_to_later_applied_record() {
        let result = summarize_upload_attempts(&[None, Some(UploadOne::Uploaded)]);
        assert_eq!(
            result,
            UploadResult {
                failure: None,
                uploaded: 1,
                superseded: 0,
                conflicts: 0,
                failures: 1,
                complete: false
            }
        );
    }

    #[test]
    fn dirty_attachment_is_database_record_without_file_access() {
        let db = Database::new(":memory:").unwrap();
        let attachment = Attachment {
            id: "a".into(),
            literature_id: "l".into(),
            file_path: "/does/not/exist.pdf".into(),
            file_name: "x.pdf".into(),
            file_size: 0,
            mime_type: None,
            etag: None,
            hash: None,
            is_main: true,
            is_dirty: true,
            is_deleted: false,
            version: 1,
            created_at: 0,
            updated_at: 0,
        };
        db.insert_attachment(&attachment).unwrap();
        let records = db.collect_dirty_records().unwrap();
        assert!(
            records
                .iter()
                .any(|r| matches!(r.payload, database::SyncEntityPayload::Attachment(_)))
        );
    }

    #[test]
    fn remote_delete_clean_record_is_applied_as_clean_tombstone() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let tag = db.create_tag("local", None).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(tag.id.clone()),
            1,
            0,
            1,
        )
        .unwrap();
        let mut remote = record(&tag.id, 8);
        remote.payload["is_deleted"] = serde_json::json!(true);
        let service = test_service(db.clone());
        assert_eq!(
            service.apply_download(&[remote]).unwrap(),
            DownloadResult::Applied {
                records: 1,
                conflicts: 0,
                version_regressions: 0,
            }
        );
        assert_eq!(
            db.get_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some(8)
        );
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((8, false))
        );
    }

    #[test]
    fn remote_delete_dirty_record_is_saved_as_delete_conflict() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let tag = db.create_tag("local", None).unwrap();
        db.update_tag_name(&tag.id, "edited").unwrap();
        let mut remote = record(&tag.id, 8);
        remote.payload["is_deleted"] = serde_json::json!(true);
        let service = test_service(db.clone());
        assert_eq!(
            service.apply_download(&[remote]).unwrap(),
            DownloadResult::Applied {
                records: 0,
                conflicts: 1,
                version_regressions: 0,
            }
        );
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id.clone()))
                .unwrap(),
            Some((0, true))
        );
        let conflict = db.list_sync_conflicts().unwrap().pop().unwrap();
        assert!(conflict.remote_record.contains("\"is_deleted\":true"));
    }

    #[test]
    fn service_persists_partial_upload_and_conflict_summary() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_service(db.clone());
        service
            .persist_round_summary(&DatabaseSyncRunResult {
                failure: None,
                run_id: String::new(),
                upload: Some(UploadResult {
                    failure: None,
                    uploaded: 2,
                    superseded: 0,
                    conflicts: 1,
                    failures: 1,
                    complete: false,
                }),
                failures: 1,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            db.get_database_sync_summary().unwrap(),
            Some(DatabaseSyncSummary {
                failure: None,
                run_id: String::new(),
                uploaded: 2,
                superseded: 0,
                conflicts: 1,
                failures: 1,
                remote_missing: false,
                version_regressions: 0,
                complete: false,
                updated_at: db.get_database_sync_summary().unwrap().unwrap().updated_at,
                setup_error: None,
                downloaded: 0
            })
        );
    }

    #[test]
    fn summary_serde_defaults_pending_count_for_legacy_json() {
        let old = r#"{"uploaded":1,"downloaded":2,"conflicts":0,"failures":0,"complete":true,"updated_at":1,"setup_error":null}"#;
        let summary: DatabaseSyncSummary = serde_json::from_str(old).unwrap();
        assert_eq!(summary.superseded, 0);
        let mut summary = summary;
        summary.superseded = 3;
        let encoded = serde_json::to_string(&summary).unwrap();
        assert!(encoded.contains("\"superseded\":3"));
        assert!(encoded.contains("\"version_regressions\":0"));
        let old = r#"{"uploaded":1,"downloaded":2,"conflicts":0,"failures":0,"complete":true,"updated_at":1,"setup_error":null}"#;
        let legacy: DatabaseSyncSummary = serde_json::from_str(old).unwrap();
        assert_eq!(legacy.version_regressions, 0);
    }

    #[test]
    fn summary_001_round_aggregate_keeps_download_and_upload_counts() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_service(db.clone());
        let result = DatabaseSyncRunResult {
            failure: None,
            run_id: String::new(),
            remote_missing: false,
            download: Some(DownloadResult::Applied {
                records: 4,
                conflicts: 2,
                version_regressions: 1,
            }),
            upload: Some(UploadResult {
                failure: None,
                uploaded: 3,
                superseded: 1,
                conflicts: 1,
                failures: 0,
                complete: false,
            }),
            setup_required: false,
            failures: 0,
        };
        service.persist_round_summary(&result).unwrap();
        let summary = db.get_database_sync_summary().unwrap().unwrap();
        assert_eq!(summary.downloaded, 4);
        assert_eq!(summary.uploaded, 3);
        assert_eq!(summary.conflicts, 3, "download+upload conflicts 均须保留");
        assert_eq!(summary.superseded, 1);
        assert_eq!(summary.version_regressions, 1);
        assert!(!summary.complete);
        assert!(summary.setup_error.is_none());
    }

    #[test]
    fn state_002_persistent_conflicts_force_conflict_status_and_incomplete_summary() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let service = test_service(db.clone());

        // 先写入一条持久化冲突（真源）
        let tag = db.create_tag("conflicted", None).unwrap();
        db.save_sync_conflict(&SyncConflict {
            entity_type: "tags".to_string(),
            entity_id: tag.id.clone(),
            local_record: "{}".into(),
            remote_record: "{}".into(),
            remote_version: 2,
            detected_at: 1,
        })
        .unwrap();

        // 安静轮次：无新冲突，status_for_run 本应 Idle
        let quiet = DatabaseSyncRunResult {
            failure: None,
            run_id: String::new(),
            remote_missing: false,
            setup_required: false,
            download: Some(DownloadResult::Applied {
                records: 1,
                conflicts: 0,
                version_regressions: 0,
            }),
            upload: Some(UploadResult {
                failure: None,
                complete: true,
                ..Default::default()
            }),
            failures: 0,
        };
        assert_eq!(status_for_run(&quiet), DatabaseSyncStatus::Idle);
        let overlaid = apply_persistent_db_conflict_overlay(
            status_for_run(&quiet),
            db.list_sync_conflicts().unwrap().len(),
        );
        assert_eq!(overlaid, DatabaseSyncStatus::Conflict);

        service.persist_round_summary(&quiet).unwrap();
        let summary = db.get_database_sync_summary().unwrap().unwrap();
        assert!(!summary.complete, "持久化冲突存在时摘要不得 complete");
        assert!(summary.conflicts >= 1);

        // 恢复入口也必须报 Conflict
        let restored = service.restore_status_from_persistent_conflicts().unwrap();
        assert_eq!(restored, DatabaseSyncStatus::Conflict);
    }

    #[test]
    fn state_002_setup_error_still_wins_over_persistent_conflicts() {
        let status = apply_persistent_db_conflict_overlay(DatabaseSyncStatus::NeedsSetup, 3);
        assert_eq!(status, DatabaseSyncStatus::NeedsSetup);
    }

    #[test]
    fn state_002_setup_block_is_not_complete() {
        let summary = DatabaseSyncService::summarize_round(&DatabaseSyncRunResult {
            failure: None,
            run_id: String::new(),
            download: Some(DownloadResult::SetupRequired),
            ..Default::default()
        });
        assert!(!summary.complete);
        assert_eq!(summary.failures, 1);
        assert!(
            summary
                .setup_error
                .as_deref()
                .is_some_and(|e| e.contains("SetupRequired"))
        );
    }

    #[test]
    fn remote_new_record_is_applied() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let service = test_service(db.clone());
        let batch = vec![record(&uuid::Uuid::new_v4().to_string(), 1)];
        assert_eq!(
            service.apply_download(&batch).unwrap(),
            DownloadResult::Applied {
                records: 1,
                conflicts: 0,
                version_regressions: 0,
            }
        );
    }

    #[test]
    fn dirty_local_record_is_preserved_and_conflict_is_saved() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let local = db.create_tag("local", None).unwrap();
        db.set_synced_version(
            database::SyncEntityType::Tag,
            &database::SyncEntityKey::Id(local.id.clone()),
            1,
        )
        .unwrap();
        let service = test_service(db.clone());
        let batch = vec![record(&local.id, 3)];
        assert_eq!(
            service.apply_download(&batch).unwrap(),
            DownloadResult::Applied {
                records: 0,
                conflicts: 1,
                version_regressions: 0,
            }
        );
        assert_eq!(db.list_sync_conflicts().unwrap().len(), 1);
        assert_eq!(
            db.get_all_tags_with_counts()
                .unwrap()
                .iter()
                .find(|(tag, _)| tag.id == local.id)
                .map(|(tag, _)| tag.name.as_str())
                .unwrap(),
            "local"
        );
        let conflict = db.list_sync_conflicts().unwrap().pop().unwrap();
        let local_payload: serde_json::Value =
            serde_json::from_str(&conflict.local_record).unwrap();
        assert_eq!(local_payload["name"], "local");
        assert_eq!(local_payload["is_dirty"], true);
        let remote_payload: serde_json::Value =
            serde_json::from_str(&conflict.remote_record).unwrap();
        assert_eq!(remote_payload["name"], "remote");
    }

    #[test]
    fn clean_remote_version_regression_is_not_applied_as_download() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let local = db.create_tag("local", None).unwrap();
        db.confirm_uploaded_snapshot(
            SyncEntityType::Tag,
            &SyncEntityKey::Id(local.id.clone()),
            1,
            0,
            10,
        )
        .unwrap();
        let service = test_service(db.clone());
        let batch = vec![record(&local.id, 4)];
        assert_eq!(
            service.apply_download(&batch).unwrap(),
            DownloadResult::Applied {
                records: 0,
                conflicts: 0,
                version_regressions: 1,
            }
        );
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(local.id.clone()))
                .unwrap(),
            Some((10, false))
        );
        assert!(db.list_sync_conflicts().unwrap().is_empty());
        assert_eq!(
            db.get_all_tags_with_counts()
                .unwrap()
                .iter()
                .find(|(tag, _)| tag.id == local.id)
                .map(|(tag, _)| tag.name.as_str())
                .unwrap(),
            "local"
        );
        assert_eq!(
            status_for_run(&DatabaseSyncRunResult {
                failure: None,
                run_id: String::new(),
                download: Some(DownloadResult::Applied {
                    records: 0,
                    conflicts: 0,
                    version_regressions: 1,
                }),
                ..Default::default()
            }),
            DatabaseSyncStatus::RemoteVersionRegression
        );
    }

    #[test]
    fn dirty_remote_version_regression_is_counted_not_conflicted() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let local = db.create_tag("local", None).unwrap();
        db.set_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(local.id.clone()), 9)
            .unwrap();
        let service = test_service(db.clone());
        let batch = vec![record(&local.id, 2)];
        assert_eq!(
            service.apply_download(&batch).unwrap(),
            DownloadResult::Applied {
                records: 0,
                conflicts: 0,
                version_regressions: 1,
            }
        );
        assert!(db.list_sync_conflicts().unwrap().is_empty());
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(local.id.clone()))
                .unwrap(),
            Some((9, true))
        );
    }

    #[test]
    fn dirty_local_record_is_preserved_when_remote_did_not_advance() {
        let db = Arc::new(Database::new(":memory:").unwrap());

        let local = db.create_tag("local", None).unwrap();
        db.set_synced_version(
            database::SyncEntityType::Tag,
            &database::SyncEntityKey::Id(local.id.clone()),
            3,
        )
        .unwrap();
        let service = test_service(db.clone());
        let batch = vec![record(&local.id, 3)];
        assert_eq!(
            service.apply_download(&batch).unwrap(),
            DownloadResult::Applied {
                records: 0,
                conflicts: 0,
                version_regressions: 0,
            }
        );
        assert!(db.list_sync_conflicts().unwrap().is_empty());
    }

    #[test]
    fn run_status_helper_prioritizes_setup_and_partial_failure() {
        assert_eq!(
            status_for_run(&DatabaseSyncRunResult {
                failure: None,
                run_id: String::new(),
                setup_required: true,
                failures: 1,
                ..Default::default()
            }),
            DatabaseSyncStatus::NeedsSetup
        );
        assert_eq!(
            status_for_run(&DatabaseSyncRunResult {
                failure: None,
                run_id: String::new(),
                failures: 1,
                ..Default::default()
            }),
            DatabaseSyncStatus::PartialFailure
        );
        assert_eq!(
            status_for_run(&DatabaseSyncRunResult::default()),
            DatabaseSyncStatus::Idle
        );
        assert_eq!(
            status_for_run(&DatabaseSyncRunResult {
                failure: None,
                run_id: String::new(),
                download: Some(DownloadResult::Applied {
                    records: 0,
                    conflicts: 0,
                    version_regressions: 2
                }),
                ..Default::default()
            }),
            DatabaseSyncStatus::RemoteVersionRegression
        );
    }

    #[test]
    fn notification_helper_sends_data_and_ui_without_sync_request() {
        let data_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let ui_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let data = {
            let count = data_count.clone();
            Arc::new(move || {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }) as Arc<dyn Fn() + Send + Sync>
        };
        let ui = {
            let count = ui_count.clone();
            Arc::new(move || {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }) as Arc<dyn Fn() + Send + Sync>
        };
        let mut service = test_service(Arc::new(Database::new(":memory:").unwrap()));
        service.notify_data = data;
        service.notify_ui = ui;
        service.notify_data_and_ui();
        assert_eq!(data_count.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(ui_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
    #[test]
    fn restoration_distinguishes_missing_and_corrupt_database_history() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_service(db.clone());
        assert_eq!(
            service.restore_status_from_persistent_conflicts().unwrap(),
            DatabaseSyncStatus::Idle
        );
        db.set_sync_meta("database_sync_last_summary", "{invalid")
            .unwrap();
        assert!(service.restore_status_from_persistent_conflicts().is_err());
        assert!(matches!(
            service.sync_state.lock().unwrap().database_sync_status,
            DatabaseSyncStatus::Error(_)
        ));
    }

    #[test]
    fn unreadable_database_conflicts_preserve_summary_and_other_flow_flags() {
        let path = std::env::temp_dir().join(format!("lumen-s12-{}.db", uuid::Uuid::new_v4()));
        let db = Arc::new(Database::new(&path).unwrap());
        let service = test_service(db.clone());
        let previous = DatabaseSyncSummary {
            failure: None,
            run_id: String::new(),
            uploaded: 7,
            ..Default::default()
        };
        db.set_database_sync_summary(&previous).unwrap();
        {
            let mut state = service.sync_state.lock().unwrap();
            state.composite.database_conflict_count = 2;
            state.composite.file_conflict_count = 3;
            state.composite.unrecoverable_count = 4;
        }
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE sync_conflicts")
            .unwrap();
        assert!(
            service
                .persist_round_summary(&DatabaseSyncRunResult::default())
                .is_err()
        );
        assert_eq!(db.get_database_sync_summary().unwrap().unwrap().uploaded, 7);
        assert!(service.restore_status_from_persistent_conflicts().is_err());
        let state = service.sync_state.lock().unwrap();
        assert!(matches!(
            state.database_sync_status,
            DatabaseSyncStatus::Error(_)
        ));
        assert_eq!(state.composite.database_conflict_count, 2);
        assert_eq!(state.composite.file_conflict_count, 3);
        assert_eq!(state.composite.unrecoverable_count, 4);
    }

    #[test]
    fn file_conflicts_do_not_mark_database_round_incomplete() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        db.set_sync_meta("active_file_target", "target").unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        db.upsert_file_conflict(&models::file_sync::AttachmentFileConflict {
            attachment_id: id.clone(),
            target_fingerprint: "target".into(),
            object_key: format!("objects/v1/{id}"),
            remote_version: "v1".into(),
            local_sha256: "hash".into(),
            reason: "file_conflict".into(),
            created_at: 1,
        })
        .unwrap();
        let service = test_service(db.clone());
        service
            .persist_round_summary(&DatabaseSyncRunResult::default())
            .unwrap();
        assert!(db.get_database_sync_summary().unwrap().unwrap().complete);
        assert_eq!(
            service.restore_status_from_persistent_conflicts().unwrap(),
            DatabaseSyncStatus::Idle
        );
        assert_eq!(db.count_attachment_file_conflicts().unwrap(), 1);
    }

    #[test]
    fn failed_database_round_keeps_diagnostics_after_restoration() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let service = test_service(db.clone());
        service
            .persist_round_summary(&DatabaseSyncRunResult {
                run_id: "run-database-failure".into(),
                failure: Some(failure(
                    "download",
                    &anyhow::anyhow!("connection refused password=secret"),
                )),
                failures: 1,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            service.restore_status_from_persistent_conflicts().unwrap(),
            DatabaseSyncStatus::PartialFailure
        );
        let summary = db.get_database_sync_summary().unwrap().unwrap();
        assert_eq!(summary.run_id, "run-database-failure");
        assert_eq!(summary.failure.unwrap().category, "connection");
        assert!(!summary.complete);
    }

    fn test_service(db: Arc<Database>) -> DatabaseSyncService {
        let mut config = setup_config();
        config.use_remote = false;
        DatabaseSyncService::new(
            db,
            Arc::new(MySqlManager::new(config)),
            Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
            Arc::new(|| {}),
            Arc::new(|| {}),
        )
    }

    fn setup_config() -> models::DatabaseConfig {
        models::DatabaseConfig {
            use_remote: true,
            host: "unconfigured.invalid".into(),
            port: 3306,
            database: "lumen".into(),
            username: "user".into(),
            password: "".into(),
            use_ssl: false,
        }
    }

    #[tokio::test]
    async fn first_run_waits_for_choice_without_connecting_or_changing_business_data() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let tag = db.create_tag("local", None).unwrap();
        let service = DatabaseSyncService::new(
            db.clone(),
            Arc::new(MySqlManager::new(setup_config())),
            Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
            Arc::new(|| {}),
            Arc::new(|| {}),
        );
        let result = service.run_with_context("test").await.unwrap();
        assert!(result.setup_required);
        assert!(result.download.is_none() && result.upload.is_none());
        assert_eq!(db.get_all_tags_with_counts().unwrap()[0].0.id, tag.id);
        assert_eq!(db.get_local_sync_state().unwrap().target, None);
    }

    #[test]
    fn changing_credentials_does_not_change_the_database_target() {
        let config = setup_config();
        let mut updated = config.clone();
        updated.username = "another-user".into();
        updated.password = "new-password".into();
        updated.use_ssl = true;
        assert_eq!(remote_fingerprint(&config), remote_fingerprint(&updated));
        updated.database = "another-library".into();
        assert_ne!(remote_fingerprint(&config), remote_fingerprint(&updated));
    }

    #[tokio::test]
    async fn stale_confirmation_is_rejected_before_marking_setup_or_touching_network() {
        let db = Arc::new(Database::new(":memory:").unwrap());
        let mysql = Arc::new(MySqlManager::new(setup_config()));
        let service = DatabaseSyncService::new(
            db.clone(),
            mysql.clone(),
            Arc::new(std::sync::Mutex::new(SyncStateInner::new())),
            Arc::new(|| {}),
            Arc::new(|| {}),
        );
        let target = service.target().unwrap();
        let mut changed = setup_config();
        changed.database = "another-target".into();
        mysql.update_config(changed);
        assert!(
            service
                .confirm_setup(&target, DatabaseSetupDirection::UseLocal)
                .await
                .is_err()
        );
        assert!(!db.get_local_sync_state().unwrap().setup_pending);
    }

    #[test]
    fn persisted_conflicts_exclude_single_and_composite_dirty_records_until_resolved() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("local", None).unwrap();
        let mut lit = models::create_literature("lit", "test", models::LiteratureType::Article);
        let mut author = models::create_author("B", "A");
        author.id = "auth".into();
        lit.authors.push(author);
        db.insert_literature(&lit).unwrap();
        let service = test_service(Arc::new(db));
        let db = &service.db;
        db.save_sync_conflict(&models::sync::SyncConflict {
            entity_type: "tags".into(),
            entity_id: tag.id.clone(),
            local_record: "{}".into(),
            remote_record: "{}".into(),
            remote_version: 2,
            detected_at: 1,
        })
        .unwrap();
        db.save_sync_conflict(&models::sync::SyncConflict {
            entity_type: "literature_authors".into(),
            entity_id: database::canonical_key(&SyncEntityKey::Relation {
                left: "lit".into(),
                right: "auth".into(),
            }),
            local_record: "{}".into(),
            remote_record: "{}".into(),
            remote_version: 2,
            detected_at: 1,
        })
        .unwrap();
        let records = service.upload_candidates().unwrap();
        assert!(!records.iter().any(|r| r.entity == SyncEntityType::Tag));
        assert!(
            !records
                .iter()
                .any(|r| r.entity == SyncEntityType::LiteratureAuthor)
        );
        db.delete_sync_conflict("tags", &tag.id).unwrap();
        db.delete_sync_conflict(
            "literature_authors",
            &database::canonical_key(&SyncEntityKey::Relation {
                left: "lit".into(),
                right: "auth".into(),
            }),
        )
        .unwrap();
        let records = service.upload_candidates().unwrap();
        assert!(records.iter().any(|r| r.entity == SyncEntityType::Tag));
        assert!(
            records
                .iter()
                .any(|r| r.entity == SyncEntityType::LiteratureAuthor)
        );
    }

    #[test]
    fn cloud_replacement_keeps_known_local_paths_and_discards_foreign_absolute_paths() {
        let service = test_service(Arc::new(Database::new(":memory:").unwrap()));
        let db = &service.db;
        let same_id = uuid::Uuid::new_v4().to_string();
        let foreign_id = uuid::Uuid::new_v4().to_string();
        let literature_id = uuid::Uuid::new_v4().to_string();
        let attachment = models::constructors::create_attachment(
            same_id.clone(),
            literature_id,
            "/local/paper.pdf".into(),
            "paper.pdf".into(),
            3,
        );
        db.insert_attachment(&attachment).unwrap();
        let records = db.read_sync_snapshot().unwrap();
        let mut known = records
            .into_iter()
            .find(|r| r.entity_type == SyncEntityType::Attachment)
            .unwrap();
        known.payload["file_path"] = serde_json::Value::String("/another-device/paper.pdf".into());
        let mut foreign = known.clone();
        foreign.payload["id"] = serde_json::Value::String(foreign_id.clone());
        let revision = db.begin_database_setup().unwrap();
        let batch = vec![known, foreign];
        db.replace_from_remote(&batch, "target", revision).unwrap();
        assert_eq!(
            db.get_attachment(&same_id).unwrap().unwrap().file_path,
            "/local/paper.pdf"
        );
        assert_eq!(
            db.get_attachment(&foreign_id).unwrap().unwrap().file_path,
            ""
        );
    }
}
